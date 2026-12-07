//! One note of a vault.
//!
//! A note is a Markdown file in `notes/` or `journal/`. A note can start
//! with YAML front matter, and a note links to other notes with
//! `[[wikilinks]]`. `specs/note-format.md` specifies the format.
//!
//! The `pulldown-cmark` crate parses the Markdown, so a wikilink in a code
//! block is not a link. The same parser says where the front matter is, so
//! every part of Cairn agrees on it. The `serde_yaml_ng` crate parses the
//! front matter.
//!
//! [`crate::note_index`] has all the notes of a vault and the links between
//! them, and [`crate::template`] has the new notes and the templates. This
//! module exports their public items, so a caller finds everything about
//! notes in `cairn_core::note`.

use std::ops::Range;

use pulldown_cmark::{
    Event, HeadingLevel, LinkType, MetadataBlockKind, Options, Parser, Tag, TagEnd,
};
use serde_yaml_ng::Value;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::storage::{HIDDEN_PREFIX, SEPARATOR, Storage, strip_dir, unchanged};

pub use crate::note_index::{Link, NoteIndex, Related};
pub use crate::template::{
    NewNote, Template, TemplateFile, create_folder, create_template, edit_template, file_name,
    list_templates, note_id, read_template, remove_template, save_template, slug, template_files,
};

/// The directory that contains the notes.
pub const NOTES_DIR: &str = "notes";
/// The directory that contains one note for each day.
pub const JOURNAL_DIR: &str = "journal";
/// The folder name for note templates below `notes/`.
pub const TEMPLATES_SUBDIR: &str = "templates";
/// The directory that contains Markdown note templates, relative to the
/// vault root. It is [`NOTES_DIR`] and [`TEMPLATES_SUBDIR`] joined. Rust
/// cannot join two constants into a third one without a macro crate, so
/// the test `the_templates_dir_is_below_the_notes_dir` checks the text.
pub const TEMPLATES_DIR: &str = "notes/templates";
/// The end of the file name of a note.
pub const NOTE_EXTENSION: &str = ".md";
/// The line that starts and ends the front matter.
pub(crate) const FENCE: &str = "---";
/// The character before the heading in a wikilink, as in `[[note#heading]]`,
/// and at the start of a heading line.
pub(crate) const HEADING_MARK: char = '#';
/// The characters that the text of a wikilink cannot contain. The
/// Markdown parser accepts them, so `[["a"], ["b"]]`, a list of lists, would
/// be a link to `"a"], ["b"`.
const NOT_IN_LINK: [char; 2] = ['[', ']'];
/// The start and the end of a wikilink in the text of a note.
const WIKILINK_OPEN: &str = "[[";
const WIKILINK_CLOSE: &str = "]]";
/// The character before the text that a wikilink shows, as in
/// `[[note|shown text]]`.
const SHOWN_MARK: char = '|';
/// The character that some people write before a tag.
const TAG_MARK: char = '#';
/// The character between the tags of a `tags` field that is one text.
const TAG_LIST_SEPARATOR: char = ',';
/// The digits at the start of a file name are an id if there are this many
/// or more.
const MIN_ID_DIGITS: usize = 8;

/// The names of the front matter fields.
pub(crate) const FIELD_ID: &str = "id";
pub(crate) const FIELD_TITLE: &str = "title";
pub(crate) const FIELD_TYPE: &str = "type";
pub(crate) const FIELD_TAGS: &str = "tags";
const FIELD_ALIASES: &str = "aliases";

/// The directories that contain notes, relative to the vault root.
pub const NOTE_DIRS: [&str; 2] = [NOTES_DIR, JOURNAL_DIR];
/// The directories of a new vault, relative to the vault root: the
/// directories of the notes and the directory of the templates. With the
/// files of the todo lists, they make a vault. `vault::create_vault`
/// creates them.
pub const VAULT_DIRS: [&str; 3] = [NOTES_DIR, JOURNAL_DIR, TEMPLATES_DIR];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The vault path, such as `notes/202611271030-sync-design.md`.
    pub path: String,
    /// The id that other notes and tasks use to refer to this note.
    pub id: String,
    pub title: String,
    /// Other names of the note, from the `aliases` field. A wikilink can use
    /// an alias as its target.
    pub aliases: Vec<String>,
    /// The `type` field of the front matter: `fleeting`, `literature`,
    /// `permanent`, or any other word.
    pub kind: Option<String>,
    pub tags: Vec<String>,
    /// The targets of the wikilinks in the note, in order and without
    /// duplicates. A target is the text in the brackets before the first
    /// `|`. A target keeps a `#` and the heading after it.
    pub links: Vec<String>,
    /// The full text of the file. [`NoteIndex::search`] uses it.
    pub text: String,
    /// The place in `text` where the front matter ends, from [`scan`]. It
    /// is 0 for a note without front matter.
    body_start: usize,
}

/// Returns the options of the Markdown parser for the text of a note.
fn parser_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
    options.insert(Options::ENABLE_WIKILINKS);
    options
}

/// What one pass of the Markdown parser finds in the text of a note.
pub(crate) struct Scan {
    /// The YAML of the front matter. It is `None` for a text that does not
    /// start with front matter. The YAML can be not valid.
    pub(crate) front_matter: Option<String>,
    /// The place in the text where the front matter ends, after its last
    /// line `---` or `...`. It is 0 for a text without front matter.
    pub(crate) body_start: usize,
    /// The text of the first heading of level 1.
    heading: Option<String>,
    /// The targets of the wikilinks, in order and without duplicates.
    links: Vec<String>,
}

/// Reads the text of a note with the Markdown parser. This function is the
/// one place that says where the front matter of a text is. The note index,
/// the text that a front end shows, and a new note from a template all use
/// it.
///
/// Front matter is only the block at the start of the text, from a first
/// line `---` to a line `---` or `...`. The parser also reports `---`
/// blocks later in the text, and those are part of the body.
pub(crate) fn scan(text: &str) -> Scan {
    let mut scan = Scan {
        front_matter: None,
        body_start: 0,
        heading: None,
        links: Vec::new(),
    };
    // These flags record which block the current text events are in.
    let mut in_front_matter = false;
    let mut in_first_heading = false;
    let mut buffer = String::new();

    let events = Parser::new_ext(text, parser_options()).into_offset_iter();
    for (position, (event, range)) in events.enumerate() {
        match event {
            Event::Start(Tag::MetadataBlock(MetadataBlockKind::YamlStyle)) if position == 0 => {
                in_front_matter = true;
                buffer.clear();
            }
            Event::End(TagEnd::MetadataBlock(_)) => {
                if in_front_matter {
                    in_front_matter = false;
                    scan.front_matter = Some(buffer.clone());
                    // The place of the block ends after its last line.
                    scan.body_start = range.end;
                }
            }
            Event::Start(Tag::Heading {
                level: HeadingLevel::H1,
                ..
            }) if scan.heading.is_none() => {
                in_first_heading = true;
                buffer.clear();
            }
            Event::End(TagEnd::Heading(_)) => {
                if in_first_heading {
                    in_first_heading = false;
                    scan.heading = Some(buffer.trim().to_string());
                }
            }
            Event::Start(Tag::Link {
                link_type: LinkType::WikiLink { .. },
                dest_url,
                ..
            }) => {
                // Keep the whole target. A `#` can be part of a title,
                // so only `NoteIndex::resolve` can tell a heading from
                // a name.
                let target = dest_url.trim();
                let valid = !target.is_empty() && !target.contains(NOT_IN_LINK);
                if valid && !scan.links.iter().any(|link| link == target) {
                    scan.links.push(target.to_string());
                }
            }
            Event::Text(part) | Event::Code(part) if in_front_matter || in_first_heading => {
                buffer.push_str(&part);
            }
            _ => {}
        }
    }
    scan
}

/// Returns the lines of a text from the place where its front matter ends,
/// without the blank lines at the start.
fn lines_from(text: &str, body_start: usize) -> impl Iterator<Item = &str> {
    let body = text.get(body_start..).unwrap_or_default();
    body.lines().skip_while(|line| line.trim().is_empty())
}

impl Note {
    /// Builds a note from its path and its text. This function never fails.
    /// If the front matter is not valid YAML, this function ignores all of
    /// its fields. The text of the note still starts after the front
    /// matter.
    pub fn parse(path: &str, text: &str) -> Note {
        let stem = file_stem(path);
        let Scan {
            front_matter,
            body_start,
            heading,
            links,
        } = scan(text);
        let front_matter: Option<Value> =
            front_matter.and_then(|yaml| serde_yaml_ng::from_str(&yaml).ok());

        let id = field(&front_matter, FIELD_ID)
            .and_then(scalar)
            .or_else(|| leading_id(stem).map(str::to_string))
            .unwrap_or_else(|| stem.to_string());
        let aliases = field(&front_matter, FIELD_ALIASES)
            .map(alias_list)
            .unwrap_or_default();
        let title = field(&front_matter, FIELD_TITLE)
            .and_then(scalar)
            .or(heading.filter(|heading| !heading.is_empty()))
            .unwrap_or_else(|| stem.to_string());
        let kind = field(&front_matter, FIELD_TYPE).and_then(scalar);
        let tags = field(&front_matter, FIELD_TAGS)
            .map(tag_list)
            .unwrap_or_default();

        Note {
            path: path.to_string(),
            id,
            title,
            aliases,
            kind,
            tags,
            links,
            text: text.to_string(),
            body_start,
        }
    }

    /// Returns the file name without the directories and without `.md`.
    pub fn stem(&self) -> &str {
        file_stem(&self.path)
    }

    /// Returns the day of a journal note, from its file name
    /// `YYYY-MM-DD.md` directly in the journal folder. Returns `None` for a
    /// note in another folder, including a subfolder of the journal folder,
    /// and for a journal note with another name.
    pub fn journal_date(&self) -> Option<Date> {
        let name = strip_dir(&self.path, JOURNAL_DIR)?;
        if name.contains(SEPARATOR) {
            return None;
        }
        Date::parse(self.stem())
    }

    /// Returns the text that a list shows beside the id of the note. For
    /// most notes, the text is the title.
    ///
    /// The journal note that Cairn creates has the date as its title, and
    /// the date is also its id. A list would show the date two times. For
    /// such a note, the text is the first line that a person wrote below
    /// the heading. The text is empty if the note has no such line yet.
    /// [`Note::label_or_title`] is never empty.
    pub fn label(&self) -> &str {
        let dated = self
            .journal_date()
            .is_some_and(|date| self.title == date.to_string());
        if !dated {
            return &self.title;
        }
        self.body_lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with(HEADING_MARK))
            .unwrap_or_default()
    }

    /// Returns the label of the note, or its title if the label is empty.
    /// A front end that shows a note without its id beside it uses this
    /// text, so that a new journal note still has a name.
    pub fn label_or_title(&self) -> &str {
        match self.label() {
            "" => &self.title,
            label => label,
        }
    }

    /// Returns the lines of the note after its front matter, without the
    /// blank lines at the start. A front end shows these lines as the text
    /// of the note.
    pub fn body_lines(&self) -> impl Iterator<Item = &str> {
        lines_from(&self.text, self.body_start)
    }

    /// Returns true if the note has the tag. Case does not matter, and a
    /// `#` before the tag does not matter.
    pub fn has_tag(&self, tag: &str) -> bool {
        let tag = tag.trim_start_matches(TAG_MARK).to_lowercase();
        self.tags.iter().any(|own| own.to_lowercase() == tag)
    }
}

/// One part of a line of the text of a note, from [`body_parts`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyPart<'a> {
    /// Text that is not a wikilink.
    Text(&'a str),
    /// A wikilink. `target` is what [`NoteIndex::resolve`] takes. `shown`
    /// is the text that the line shows in place of the link. That text is
    /// the text after the `|`, or the whole text in the brackets.
    Link { target: String, shown: &'a str },
}

/// Returns the wikilinks of `text` that [`Note::parse`] finds, each with
/// its place in the text, from `[[` to `]]`, and its target. The Markdown
/// parser decides what a wikilink is, so the brackets in a code span or in
/// a code block are not one.
fn wikilink_spans(text: &str) -> Vec<(Range<usize>, String)> {
    let mut spans = Vec::new();
    for (event, range) in Parser::new_ext(text, parser_options()).into_offset_iter() {
        let Event::Start(Tag::Link {
            link_type: LinkType::WikiLink { .. },
            dest_url,
            ..
        }) = event
        else {
            continue;
        };
        let target = dest_url.trim();
        if target.is_empty() || target.contains(NOT_IN_LINK) {
            continue;
        }
        // The place of the event ends in the link or at its end, so the
        // last `[[` before that end starts the link.
        let Some(open) = text
            .get(..range.end)
            .and_then(|head| head.rfind(WIKILINK_OPEN))
        else {
            continue;
        };
        let Some(close) = text[open..].find(WIKILINK_CLOSE) else {
            continue;
        };
        let end = open + close + WIKILINK_CLOSE.len();
        spans.push((open..end, target.to_string()));
    }
    spans
}

/// Returns the lines of the text of a note after its front matter, without
/// the blank lines at the start, as [`Note::body_lines`] does. Each line is
/// split into its parts, which are the wikilinks and the text between them.
/// The texts of the parts of a line, joined, are the line, except that a
/// link has only the text that it shows. A blank line has no part.
///
/// A front end shows a note with these parts, so that it finds the same
/// wikilinks as the note index. The text can be one that is not saved yet.
pub fn body_parts(text: &str) -> Vec<Vec<BodyPart<'_>>> {
    let spans = wikilink_spans(text);
    lines_from(text, scan(text).body_start)
        .map(|line| {
            // A line is a slice of `text`, so its place is the distance
            // between the two starts.
            let start = line.as_ptr() as usize - text.as_ptr() as usize;
            let end = start + line.len();
            let mut parts = Vec::new();
            let mut at = start;
            for (span, target) in &spans {
                // A link that is not whole in the line stays text.
                if span.start < at || span.end > end {
                    continue;
                }
                if span.start > at {
                    parts.push(BodyPart::Text(&text[at..span.start]));
                }
                let inner =
                    &text[span.start + WIKILINK_OPEN.len()..span.end - WIKILINK_CLOSE.len()];
                let shown = inner
                    .split_once(SHOWN_MARK)
                    .map_or(inner, |(_, shown)| shown);
                parts.push(BodyPart::Link {
                    target: target.clone(),
                    shown,
                });
                at = span.end;
            }
            if at < end {
                parts.push(BodyPart::Text(&text[at..end]));
            }
            parts
        })
        .collect()
}

/// Returns true if a vault path is the path of a note: a `.md` file in
/// `notes/` or `journal/` or below them, not hidden and not in
/// `notes/templates/`. The note index reads these files.
pub fn is_note_path(path: &str) -> bool {
    path.ends_with(NOTE_EXTENSION)
        && NOTE_DIRS.iter().any(|dir| strip_dir(path, dir).is_some())
        && strip_dir(path, TEMPLATES_DIR).is_none()
        && !path
            .split(SEPARATOR)
            .any(|part| part.starts_with(HIDDEN_PREFIX))
}

/// Checks that `path` is a note whose file still has the text `base`, which
/// a front end read before a person changed the note.
fn check_note<S: Storage + ?Sized>(storage: &S, path: &str, base: &str) -> Result<()> {
    if is_note_path(path) && unchanged(storage, path, base)? {
        Ok(())
    } else {
        Err(Error::NoNote(path.to_string()))
    }
}

/// Replaces the whole text of a note and returns the note. `base` is the
/// text of the file when the front end read it. Returns [`Error::NoNote`]
/// for a path that is not a note, and [`Error::Changed`] if another program
/// changed the file in the meantime. Both write nothing.
pub fn save_note<S: Storage + ?Sized>(
    storage: &mut S,
    path: &str,
    base: &str,
    text: &str,
) -> Result<Note> {
    check_note(storage, path, base)?;
    storage.write(path, text)?;
    Ok(Note::parse(path, text))
}

/// Removes the file of a note. `base` is the text of the file when the
/// front end read it, as in [`save_note`].
pub fn remove_note<S: Storage + ?Sized>(storage: &mut S, path: &str, base: &str) -> Result<()> {
    check_note(storage, path, base)?;
    storage.remove(path)
}

/// Returns a top-level field of the front matter. Returns `None` if the
/// note has no front matter or the front matter has no such field.
fn field<'a>(front_matter: &'a Option<Value>, name: &str) -> Option<&'a Value> {
    front_matter.as_ref()?.get(name)
}

fn file_stem(path: &str) -> &str {
    let name = crate::storage::file_name(path);
    name.strip_suffix(NOTE_EXTENSION).unwrap_or(name)
}

/// Returns the digits at the start of a file name, if there are 8 or more.
/// Zettelkasten file names usually start with the id, as in
/// `202611271030-sync-design.md`.
fn leading_id(stem: &str) -> Option<&str> {
    let end = stem
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(stem.len());
    if end >= MIN_ID_DIGITS {
        Some(&stem[..end])
    } else {
        None
    }
}

/// Returns a front matter value as text. YAML reads `id: 202611271030`
/// without quotes as a number, so this function accepts numbers too.
fn scalar(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    if text.is_empty() { None } else { Some(text) }
}

/// Returns a tag as a note keeps it: without whitespace around it and
/// without a `#` at its start. Returns `None` for a tag with no text.
pub(crate) fn clean_tag(tag: &str) -> Option<&str> {
    let tag = tag.trim().trim_start_matches(TAG_MARK);
    (!tag.is_empty()).then_some(tag)
}

/// Returns the tags from a front matter value. The value is a YAML list, or
/// one string with commas or spaces between the tags. Removes a `#` at the
/// start of a tag, and keeps each tag one time.
fn tag_list(value: &Value) -> Vec<String> {
    let raw: Vec<String> = match value {
        Value::Sequence(items) => items.iter().filter_map(scalar).collect(),
        Value::String(text) => text
            .split(|c: char| c == TAG_LIST_SEPARATOR || c.is_whitespace())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    };
    let mut tags: Vec<String> = Vec::new();
    for tag in raw.iter().map(String::as_str).filter_map(clean_tag) {
        if !tags.iter().any(|known| known == tag) {
            tags.push(tag.to_string());
        }
    }
    tags
}

/// Returns the aliases from a front matter value. The value is a YAML list,
/// or one string that is a single alias.
fn alias_list(value: &Value) -> Vec<String> {
    match value {
        Value::Sequence(items) => items.iter().filter_map(scalar).collect(),
        other => scalar(other).into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{MemoryStorage, join};

    const SYNC: &str = "---\nid: 202611271030\ntitle: Sync design\ntype: permanent\ntags: [sync, design]\n---\n\n# A heading that is not the title\n\nMerging is [[202611271100|three-way]] and ordered.\nSee also [[Order matters#why]] and [[202611271100]] again.\n\n```\n[[not-a-link]]\n```\n";
    const MERGE: &str = "# Three-way merge\n\nNeeds a base copy. Back to [[sync design]].\nAnd a [[missing note]].\n";
    const ORDER: &str =
        "---\ntags:\n  - gtd\n  - \"#Design\"\n---\nOrder of tasks is meaningful.\n";

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn reads_front_matter() {
        let note = Note::parse("notes/202611271030-sync-design.md", SYNC);
        assert_eq!(note.id, "202611271030");
        assert_eq!(note.title, "Sync design");
        assert_eq!(note.kind.as_deref(), Some("permanent"));
        assert_eq!(note.tags, vec!["sync", "design"]);
    }

    #[test]
    fn falls_back_to_the_heading_and_the_file_name() {
        let merge = Note::parse("notes/202611271100-three-way-merge.md", MERGE);
        assert_eq!(merge.id, "202611271100");
        assert_eq!(merge.title, "Three-way merge");
        assert_eq!(merge.kind, None);
        assert!(merge.tags.is_empty());

        let order = Note::parse("notes/topics/Order matters.md", ORDER);
        assert_eq!(order.id, "Order matters");
        assert_eq!(order.title, "Order matters");
        assert_eq!(order.tags, vec!["gtd", "Design"]);
    }

    #[test]
    fn broken_front_matter_does_not_lose_the_note() {
        let note = Note::parse("notes/x.md", "---\ntitle: [unclosed\n---\n# Real title\n");
        assert_eq!(note.title, "Real title");
        assert_eq!(note.id, "x");
        // Cairn ignores the fields of front matter that is not valid YAML.
        // The block is still front matter, so the text of the note starts
        // after it.
        let body: Vec<&str> = note.body_lines().collect();
        assert_eq!(body, vec!["# Real title"]);
    }

    #[test]
    fn collects_wikilinks_once_and_ignores_code() {
        let note = Note::parse("notes/202611271030-sync-design.md", SYNC);
        // A link keeps its heading. `NoteIndex::resolve` decides what the
        // `#` means.
        assert_eq!(note.links, vec!["202611271100", "Order matters#why"]);
    }

    #[test]
    fn a_list_of_lists_is_not_a_link() {
        let note = Note::parse(
            "notes/a.md",
            "# Rules\n\n\
             rules = [[\"t1 = t2 + t3\"], [\"t2 = t4 + t3\"], [\"t3 = 5\"], [\"t4 = 1\"]]\n\
             See [[grout]] and [[x] y]].\n",
        );
        // The text of a wikilink cannot contain a bracket. The real link on
        // the same lines is still a link.
        assert_eq!(note.links, vec!["grout"]);
    }

    #[test]
    fn the_body_of_a_note_is_lines_of_text_and_wikilinks() {
        fn link<'a>(target: &str, shown: &'a str) -> BodyPart<'a> {
            BodyPart::Link {
                target: target.to_string(),
                shown,
            }
        }
        let text = "---\ntitle: Tiles\n---\n\n# Tiles\n\n\
                    See [[Paint plan]] and [[202611271030|the design]].\n\
                    `[[code]]` is text, [[Part#intro]] is a link.\n";
        assert_eq!(
            body_parts(text),
            vec![
                vec![BodyPart::Text("# Tiles")],
                vec![],
                vec![
                    BodyPart::Text("See "),
                    link("Paint plan", "Paint plan"),
                    BodyPart::Text(" and "),
                    link("202611271030", "the design"),
                    BodyPart::Text("."),
                ],
                vec![
                    BodyPart::Text("`[[code]]` is text, "),
                    link("Part#intro", "Part#intro"),
                    BodyPart::Text(" is a link."),
                ],
            ]
        );
        // A text without front matter starts at its first line with text.
        assert_eq!(
            body_parts("\nNo link here.\n"),
            vec![vec![BodyPart::Text("No link here.")]]
        );
    }

    #[test]
    fn a_journal_note_has_its_day_and_a_note_has_its_body() {
        let journal = Note::parse("journal/2026-11-27.md", "Worked.\n");
        assert_eq!(journal.journal_date(), Some(d("2026-11-27")));
        // Only a file of the journal folder with a date as its name is the
        // note of a day.
        for path in [
            "journal/ideas.md",
            "journal/2026/2026-11-27.md",
            "notes/2026-11-27.md",
            "journalx/2026-11-27.md",
        ] {
            assert_eq!(Note::parse(path, "").journal_date(), None, "{path}");
        }

        let note = Note::parse(
            "notes/a.md",
            "---\ntitle: A\n---\n\n\nFirst line.\n\nSecond.\n",
        );
        let body: Vec<&str> = note.body_lines().collect();
        assert_eq!(body, vec!["First line.", "", "Second."]);
        let plain = Note::parse("notes/b.md", "\n# B\ntext\n");
        let body: Vec<&str> = plain.body_lines().collect();
        assert_eq!(body, vec!["# B", "text"]);

        // Front matter can end with `...`, as in YAML.
        let dots = Note::parse("notes/c.md", "---\ntitle: C\n...\nFirst line.\n");
        assert_eq!(dots.title, "C");
        let body: Vec<&str> = dots.body_lines().collect();
        assert_eq!(body, vec!["First line."]);
    }

    #[test]
    fn the_front_matter_of_a_text_is_found_one_way() {
        // The text after the front matter starts after its last line.
        let text = "---\ntitle: A\n---\nBody.\n";
        let found = scan(text);
        assert_eq!(
            found.front_matter.as_deref().map(str::trim),
            Some("title: A")
        );
        assert_eq!(text[found.body_start..].trim_start(), "Body.\n");

        // A text without front matter starts at its first character.
        let plain = scan("# Title\n\nBody.\n");
        assert_eq!(plain.front_matter, None);
        assert_eq!(plain.body_start, 0);

        // A `---` block later in the text is not front matter.
        let late = scan("Body first.\n\n---\ntitle: Not front matter\n---\n");
        assert_eq!(late.front_matter, None);
        assert_eq!(late.body_start, 0);

        // Front matter that is not valid YAML is still found, so a caller
        // can say that it is not valid.
        let broken = scan("---\ntitle: [unclosed\n---\nBody.\n");
        assert_eq!(
            broken.front_matter.as_deref().map(str::trim),
            Some("title: [unclosed")
        );
    }

    #[test]
    fn only_the_block_at_the_start_is_front_matter() {
        let text = "---\ntitle: Real\n---\n\nBody.\n\n---\ntitle: Not front matter\n---\n";
        assert_eq!(Note::parse("notes/x.md", text).title, "Real");

        let late = "Body first.\n\n---\ntitle: Not front matter\n---\n";
        assert_eq!(Note::parse("notes/x.md", late).title, "x");
    }

    #[test]
    fn the_label_of_a_note_is_its_title_or_its_first_line() {
        let label = |path: &str, text: &str| Note::parse(path, text).label().to_string();
        // A note shows its title.
        assert_eq!(label("notes/a.md", "# Tiles\n\nWhite or grey.\n"), "Tiles");
        assert_eq!(
            label("journal/2026-11-27.md", "# Trip to Kyoto\n\nPacked.\n"),
            "Trip to Kyoto"
        );
        // The journal note that Cairn creates has the date as its title.
        // The date is already its id, so the label is the first line of
        // the text below the heading.
        assert_eq!(
            label(
                "journal/2026-11-27.md",
                "# 2026-11-27\n\nWorked on the merge.\nMore.\n"
            ),
            "Worked on the merge."
        );
        // A journal note without a heading has the date as its title too.
        assert_eq!(
            label("journal/2026-11-27.md", "- called Bob\n"),
            "- called Bob"
        );
        // A new journal note has no text yet.
        assert_eq!(label("journal/2026-11-27.md", "# 2026-11-27\n"), "");
        // A note outside the journal keeps a date as its title.
        assert_eq!(label("notes/2026-11-27.md", "# 2026-11-27\n"), "2026-11-27");

        // Without the id beside it, a new journal note has its title.
        let new = Note::parse("journal/2026-11-27.md", "# 2026-11-27\n");
        assert_eq!(new.label_or_title(), "2026-11-27");
        let written = Note::parse("journal/2026-11-27.md", "# 2026-11-27\n\nWorked.\n");
        assert_eq!(written.label_or_title(), "Worked.");
    }

    #[test]
    fn a_note_is_a_markdown_file_of_the_note_folders() {
        for path in [
            "notes/a.md",
            "notes/projects/kitchen/tiles.md",
            "journal/2026-11-27.md",
        ] {
            assert!(is_note_path(path), "{path}");
        }
        for path in [
            "todo.txt",
            "notes/picture.png",
            "notes/templates/meeting.md",
            "notes/.hidden/a.md",
            "notes/.draft.md",
            "notes/../todo.md",
            "other/a.md",
            "notes-old/a.md",
            "notes.md",
        ] {
            assert!(!is_note_path(path), "{path}");
        }
    }

    #[test]
    fn a_save_and_a_delete_need_the_text_that_was_read() {
        let mut storage = MemoryStorage::with_files(&[
            ("notes/a.md", "# Alpha\n"),
            ("notes/templates/meeting.md", "# {{title}}\n"),
        ]);
        let before = storage.clone();
        // Another program changed the note after the front end read it.
        assert_eq!(
            save_note(&mut storage, "notes/a.md", "# Old\n", "# Beta\n"),
            Err(Error::Changed("notes/a.md".to_string()))
        );
        assert_eq!(
            remove_note(&mut storage, "notes/a.md", "# Old\n"),
            Err(Error::Changed("notes/a.md".to_string()))
        );
        // A path that is not a note, and a note that does not exist.
        for path in ["notes/templates/meeting.md", "todo.txt", "notes/b.md"] {
            assert_eq!(
                remove_note(&mut storage, path, "# {{title}}\n"),
                Err(Error::NoNote(path.to_string())),
                "{path}"
            );
        }
        assert_eq!(storage, before);

        let saved = save_note(&mut storage, "notes/a.md", "# Alpha\n", "# Beta\n").unwrap();
        assert_eq!(saved.title, "Beta");
        assert_eq!(
            storage.read("notes/a.md").unwrap().as_deref(),
            Some("# Beta\n")
        );
        remove_note(&mut storage, "notes/a.md", "# Beta\n").unwrap();
        assert_eq!(storage.read("notes/a.md").unwrap(), None);
    }

    #[test]
    fn the_templates_dir_is_below_the_notes_dir() {
        assert_eq!(TEMPLATES_DIR, join(NOTES_DIR, TEMPLATES_SUBDIR));
    }
}
