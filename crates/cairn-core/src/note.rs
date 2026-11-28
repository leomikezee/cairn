//! The notes of a vault and the wikilinks between them.
//!
//! A note is a Markdown file in `notes/` or `journal/`. A note can start
//! with YAML front matter, and a note links to other notes with
//! `[[wikilinks]]`. `specs/note-format.md` specifies the format.
//!
//! The `pulldown-cmark` crate parses the Markdown, so a wikilink in a code
//! block is not a link. The `serde_yaml_ng` crate parses the front matter.

use pulldown_cmark::{
    Event, HeadingLevel, LinkType, MetadataBlockKind, Options, Parser, Tag, TagEnd,
};
use std::collections::HashMap;

use serde_yaml_ng::{Mapping, Value};

use crate::date::Date;
use crate::error::{Error, Result};
use crate::storage::{join, walk, Storage, SEPARATOR};

/// The directory that contains the notes.
pub const NOTES_DIR: &str = "notes";
/// The directory that contains one note for each day.
pub const JOURNAL_DIR: &str = "journal";
/// The end of the file name of a note.
pub const NOTE_EXTENSION: &str = ".md";
/// The line that starts and ends the front matter.
const FENCE: &str = "---";
/// The character before the heading in a wikilink, as in `[[note#heading]]`.
const HEADING_MARK: char = '#';
/// The character that some people write before a tag.
const TAG_MARK: char = '#';
/// The character between the words of a slug.
const SLUG_SEPARATOR: char = '-';

/// The largest number of characters in a slug.
const MAX_SLUG_LENGTH: usize = 60;
/// The digits at the start of a file name are an id if there are this many
/// or more.
const MIN_ID_DIGITS: usize = 8;

/// The names of the front matter fields.
const FIELD_ID: &str = "id";
const FIELD_TITLE: &str = "title";
const FIELD_TYPE: &str = "type";
const FIELD_TAGS: &str = "tags";
const FIELD_ALIASES: &str = "aliases";

/// The directories that contain notes, relative to the vault root.
pub const NOTE_DIRS: [&str; 2] = [NOTES_DIR, JOURNAL_DIR];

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
    /// `|` or `#`.
    pub links: Vec<String>,
    /// The full text of the file. [`NoteIndex::search`] uses it.
    pub text: String,
}

impl Note {
    /// Builds a note from its path and its text. This function never fails.
    /// If the front matter is not valid YAML, this function builds the note
    /// as a note without front matter.
    pub fn parse(path: &str, text: &str) -> Note {
        let stem = file_stem(path);
        let mut front_matter = None;
        let mut heading = None;
        let mut links: Vec<String> = Vec::new();

        let mut options = Options::empty();
        options.insert(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
        options.insert(Options::ENABLE_WIKILINKS);

        // These flags record which block the current text events are in.
        let mut in_front_matter = false;
        let mut in_first_heading = false;
        let mut buffer = String::new();

        for (position, event) in Parser::new_ext(text, options).enumerate() {
            match event {
                // Front matter is only the block at the start of the file.
                // The parser also reports `---` blocks later in the text,
                // and those are part of the body.
                Event::Start(Tag::MetadataBlock(MetadataBlockKind::YamlStyle)) if position == 0 => {
                    in_front_matter = true;
                    buffer.clear();
                }
                Event::End(TagEnd::MetadataBlock(_)) => {
                    if in_front_matter {
                        in_front_matter = false;
                        front_matter = serde_yaml_ng::from_str::<Value>(&buffer).ok();
                    }
                }
                Event::Start(Tag::Heading {
                    level: HeadingLevel::H1,
                    ..
                }) if heading.is_none() => {
                    in_first_heading = true;
                    buffer.clear();
                }
                Event::End(TagEnd::Heading(_)) => {
                    if in_first_heading {
                        in_first_heading = false;
                        heading = Some(buffer.trim().to_string());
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
                    if !target.is_empty() && !links.iter().any(|link| link == target) {
                        links.push(target.to_string());
                    }
                }
                Event::Text(part) | Event::Code(part) if in_front_matter || in_first_heading => {
                    buffer.push_str(&part);
                }
                _ => {}
            }
        }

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
        }
    }

    /// Returns the file name without the directories and without `.md`.
    pub fn stem(&self) -> &str {
        file_stem(&self.path)
    }
}

/// Returns a top-level field of the front matter. Returns `None` if the
/// note has no front matter or the front matter has no such field.
fn field<'a>(front_matter: &'a Option<Value>, name: &str) -> Option<&'a Value> {
    front_matter.as_ref()?.get(name)
}

fn file_stem(path: &str) -> &str {
    let name = path.rsplit(SEPARATOR).next().unwrap_or(path);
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
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Returns the tags from a front matter value. The value is a YAML list, or
/// one string with commas or spaces between the tags. Removes a `#` at the
/// start of a tag.
fn tag_list(value: &Value) -> Vec<String> {
    let raw: Vec<String> = match value {
        Value::Sequence(items) => items.iter().filter_map(scalar).collect(),
        Value::String(text) => text
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    };
    let mut tags: Vec<String> = Vec::new();
    for tag in raw {
        let tag = tag.trim().trim_start_matches(TAG_MARK).to_string();
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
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

/// The values that a person supplies for a new note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewNote<'a> {
    pub title: &'a str,
    /// The `type` field, such as `fleeting`.
    pub kind: Option<&'a str>,
    pub tags: &'a [&'a str],
}

/// Returns the id for a note with this creation time, in the form
/// `YYYYMMDDHHMM`. Returns `None` if the hour or the minute is out of range.
pub fn note_id(date: Date, hour: u32, minute: u32) -> Option<String> {
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(format!(
        "{:04}{:02}{:02}{:02}{:02}",
        date.year(),
        date.month(),
        date.day(),
        hour,
        minute
    ))
}

/// Builds the slug of a file name from a title. Changes the title to
/// lowercase and keeps the letters and the digits. Replaces each run of
/// other characters with one hyphen. Keeps at most 60 characters. The
/// result can be empty.
pub fn slug(title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with(SLUG_SEPARATOR) {
            slug.push(SLUG_SEPARATOR);
        }
        if slug.chars().count() >= MAX_SLUG_LENGTH {
            break;
        }
    }
    slug.trim_end_matches(SLUG_SEPARATOR).to_string()
}

/// Returns the file name of a note with this id and this title:
/// `<id>-<slug>.md`, or `<id>.md` if the slug is empty.
pub fn file_name(id: &str, title: &str) -> String {
    let slug = slug(title);
    if slug.is_empty() {
        format!("{id}{NOTE_EXTENSION}")
    } else {
        format!("{id}{SLUG_SEPARATOR}{slug}{NOTE_EXTENSION}")
    }
}

fn is_note_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

/// Tables that find a note by a wikilink target without a scan of every
/// note. [`NoteIndex`] builds the tables one time, when it gets its notes.
/// With a scan for each wikilink, the time of `backlinks` and
/// `broken_links` would grow with the square of the number of notes.
///
/// Each value is the position of a note in the index. When two notes have
/// the same name, the table keeps the first one in index order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Lookup {
    ids: HashMap<String, usize>,
    /// File names without the directories and without `.md`.
    stems: HashMap<String, usize>,
    /// Titles in lowercase.
    titles: HashMap<String, usize>,
    /// Aliases in lowercase.
    aliases: HashMap<String, usize>,
}

impl Lookup {
    fn new(notes: &[Note]) -> Lookup {
        let mut lookup = Lookup::default();
        for (index, note) in notes.iter().enumerate() {
            lookup.add(index, note);
        }
        lookup
    }

    /// Adds the names of the note at the position `index`.
    fn add(&mut self, index: usize, note: &Note) {
        self.ids.entry(note.id.clone()).or_insert(index);
        self.stems.entry(note.stem().to_string()).or_insert(index);
        self.titles
            .entry(note.title.to_lowercase())
            .or_insert(index);
        for alias in &note.aliases {
            self.aliases.entry(alias.to_lowercase()).or_insert(index);
        }
    }

    /// Returns the position of the note for a wikilink target.
    ///
    /// The whole target is a name first, because a title can contain a
    /// `#`. If no note has that name, the name is the longest text before a
    /// `#` that names a note. The rest is a heading that Cairn ignores.
    fn resolve(&self, target: &str) -> Option<usize> {
        let target = target.trim();
        self.find(target).or_else(|| {
            target
                .rmatch_indices(HEADING_MARK)
                .find_map(|(end, _)| self.find(target[..end].trim()))
        })
    }

    /// Returns the position of the note with a name. Compares the name with
    /// the ids, then the file names without `.md`, then the titles, and
    /// then the aliases.
    fn find(&self, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        let exact = self.ids.get(name).or_else(|| self.stems.get(name));
        let index = match exact {
            Some(index) => Some(index),
            None => {
                let lower = name.to_lowercase();
                self.titles.get(&lower).or_else(|| self.aliases.get(&lower))
            }
        };
        index.copied()
    }
}

/// All the notes of a vault, in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteIndex {
    notes: Vec<Note>,
    /// The names of the notes. Every function that changes `notes` keeps
    /// the tables current.
    lookup: Lookup,
}

impl NoteIndex {
    /// Reads every `.md` file in the note directories and their
    /// subdirectories.
    pub fn load<S: Storage + ?Sized>(storage: &S) -> Result<NoteIndex> {
        let mut notes = Vec::new();
        for dir in NOTE_DIRS {
            for path in walk(storage, dir)? {
                if !path.ends_with(NOTE_EXTENSION) {
                    continue;
                }
                // A sync tool can delete a file after `walk` returns its
                // path. Skip a file that no longer exists.
                if let Some(text) = storage.read(&path)? {
                    notes.push(Note::parse(&path, &text));
                }
            }
        }
        Ok(NoteIndex::from_notes(notes))
    }

    pub fn from_notes(notes: Vec<Note>) -> NoteIndex {
        let lookup = Lookup::new(&notes);
        NoteIndex { notes, lookup }
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Returns an id that no note has, for a note with this creation time.
    /// If a note already has the id of this minute, returns the id of the
    /// next free minute of the same day. Two notes that a person creates in the
    /// same minute therefore get different ids.
    pub fn free_id(&self, date: Date, hour: u32, minute: u32) -> Result<String> {
        if hour > 23 || minute > 59 {
            return Err(Error::Invalid(format!(
                "{hour}:{minute} is not a time of day"
            )));
        }
        for minute_of_day in (hour * 60 + minute)..(24 * 60) {
            let candidate = note_id(date, minute_of_day / 60, minute_of_day % 60);
            if let Some(id) = candidate {
                if !self.notes.iter().any(|note| note.id == id) {
                    return Ok(id);
                }
            }
        }
        Err(Error::Invalid(format!("no free note id left on {date}")))
    }

    /// Creates the note `notes/<id>-<slug>.md` with front matter, writes the
    /// file, and adds the note to the index. If a note has the id or the
    /// file exists, returns an error and writes nothing.
    pub fn create<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        id: &str,
        new: &NewNote<'_>,
    ) -> Result<Note> {
        let title = new.title.trim();
        if title.is_empty() || title.contains('\n') || title.contains('\r') {
            return Err(Error::Invalid("a note title is one line of text".into()));
        }
        if !is_note_id(id) {
            return Err(Error::Invalid(format!("{id:?} is not a valid note id")));
        }
        if self.notes.iter().any(|note| note.id == id) {
            return Err(Error::NoteIdTaken(id.to_string()));
        }
        let path = join(NOTES_DIR, &file_name(id, title));
        if storage.exists(&path)? {
            return Err(Error::FileExists(path));
        }

        // `serde_yaml_ng` quotes the values, so any title gives valid YAML.
        let mut fields = Mapping::new();
        fields.insert(Value::from(FIELD_ID), Value::from(id));
        fields.insert(Value::from(FIELD_TITLE), Value::from(title));
        if let Some(kind) = new.kind.map(str::trim).filter(|kind| !kind.is_empty()) {
            fields.insert(Value::from(FIELD_TYPE), Value::from(kind));
        }
        let tags: Vec<Value> = new
            .tags
            .iter()
            .map(|tag| tag.trim().trim_start_matches(TAG_MARK))
            .filter(|tag| !tag.is_empty())
            .map(Value::from)
            .collect();
        if !tags.is_empty() {
            fields.insert(Value::from(FIELD_TAGS), Value::Sequence(tags));
        }
        let yaml = serde_yaml_ng::to_string(&Value::Mapping(fields))
            .map_err(|error| Error::Invalid(format!("cannot write front matter: {error}")))?;
        let text = format!("{FENCE}\n{}\n{FENCE}\n\n", yaml.trim_end());

        storage.write(&path, &text)?;
        let note = Note::parse(&path, &text);
        self.lookup.add(self.notes.len(), &note);
        self.notes.push(note.clone());
        Ok(note)
    }

    /// Returns the note that a wikilink or a note tag refers to. Compares
    /// `target` with the ids, then with the file names without `.md`, then
    /// with the titles, and then with the aliases. Case does not matter for
    /// titles and aliases. Returns `None` if no note matches.
    pub fn resolve(&self, target: &str) -> Option<&Note> {
        self.lookup.resolve(target).map(|index| &self.notes[index])
    }

    /// Returns the notes that link to `note`, in index order.
    pub fn backlinks(&self, note: &Note) -> Vec<&Note> {
        self.notes
            .iter()
            .filter(|other| other.path != note.path)
            .filter(|other| {
                other.links.iter().any(|link| {
                    self.resolve(link)
                        .is_some_and(|target| target.path == note.path)
                })
            })
            .collect()
    }

    /// Returns each wikilink target that matches no note. Each item is the
    /// path of the note that contains the wikilink, and then the target.
    pub fn broken_links(&self) -> Vec<(&str, &str)> {
        let mut broken = Vec::new();
        for note in &self.notes {
            for link in &note.links {
                if self.resolve(link).is_none() {
                    broken.push((note.path.as_str(), link.as_str()));
                }
            }
        }
        broken
    }

    /// Returns the notes that have the tag. Case does not matter.
    pub fn tagged(&self, tag: &str) -> Vec<&Note> {
        let wanted = tag.trim_start_matches(TAG_MARK).to_lowercase();
        self.notes
            .iter()
            .filter(|note| note.tags.iter().any(|tag| tag.to_lowercase() == wanted))
            .collect()
    }

    /// Returns the notes that contain every word of the query in the title
    /// or in the text. Case does not matter. An empty query matches no
    /// note.
    pub fn search(&self, query: &str) -> Vec<&Note> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        self.notes
            .iter()
            .filter(|note| {
                let title = note.title.to_lowercase();
                let text = note.text.to_lowercase();
                words
                    .iter()
                    .all(|word| title.contains(word.as_str()) || text.contains(word.as_str()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;

    const SYNC: &str = "---\nid: 202611271030\ntitle: Sync design\ntype: permanent\ntags: [sync, design]\n---\n\n# A heading that is not the title\n\nMerging is [[202611271100|three-way]] and ordered.\nSee also [[Order matters#why]] and [[202611271100]] again.\n\n```\n[[not-a-link]]\n```\n";
    const MERGE: &str = "# Three-way merge\n\nNeeds a base copy. Back to [[sync design]].\nAnd a [[missing note]].\n";
    const ORDER: &str =
        "---\ntags:\n  - gtd\n  - \"#Design\"\n---\nOrder of tasks is meaningful.\n";

    fn index() -> NoteIndex {
        let storage = MemoryStorage::with_files(&[
            ("notes/202611271030-sync-design.md", SYNC),
            ("notes/202611271100-three-way-merge.md", MERGE),
            ("notes/topics/Order matters.md", ORDER),
            ("notes/picture.png", "not a note"),
            ("journal/2026-11-27.md", "Worked on [[202611271030]].\n"),
            ("todo.txt", "Not a note [[202611271030]]\n"),
        ]);
        NoteIndex::load(&storage).unwrap()
    }

    fn paths(notes: &[&Note]) -> Vec<String> {
        notes.iter().map(|note| note.path.clone()).collect()
    }

    #[test]
    fn loads_markdown_files_from_the_note_directories() {
        let index = index();
        let all: Vec<&Note> = index.notes().iter().collect();
        assert_eq!(
            paths(&all),
            vec![
                "notes/202611271030-sync-design.md",
                "notes/202611271100-three-way-merge.md",
                "notes/topics/Order matters.md",
                "journal/2026-11-27.md",
            ]
        );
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
    }

    #[test]
    fn collects_wikilinks_once_and_ignores_code() {
        let note = Note::parse("notes/202611271030-sync-design.md", SYNC);
        // A link keeps its heading. `NoteIndex::resolve` decides what the
        // `#` means.
        assert_eq!(note.links, vec!["202611271100", "Order matters#why"]);
    }

    #[test]
    fn a_title_with_a_number_sign_resolves_before_a_heading() {
        let index = NoteIndex::from_notes(vec![
            Note::parse("notes/a.md", "---\ntitle: \"Part #1\"\n---\n"),
            Note::parse(
                "notes/b.md",
                "# Part\n\nSee [[Part #1]] and [[Part#intro]].\n",
            ),
        ]);
        // The whole text is a title, so the `#` is not a heading here.
        assert_eq!(index.resolve("Part #1").unwrap().path, "notes/a.md");
        // The longest name wins, so the last `#` starts the heading.
        assert_eq!(index.resolve("part #1#summary").unwrap().path, "notes/a.md");
        // No note has the whole text as a name, so the text before the `#`
        // is the name.
        assert_eq!(index.resolve("Part#intro").unwrap().path, "notes/b.md");
        assert_eq!(index.resolve(" Part # intro ").unwrap().path, "notes/b.md");
        assert!(index.resolve("#intro").is_none());

        let a = index.resolve("Part #1").unwrap();
        assert_eq!(paths(&index.backlinks(a)), vec!["notes/b.md"]);
        assert!(index.broken_links().is_empty());
    }

    #[test]
    fn resolves_by_id_file_name_and_title() {
        let index = index();
        let by_id = index.resolve("202611271030").unwrap();
        assert_eq!(by_id.title, "Sync design");
        let by_stem = index.resolve("202611271100-three-way-merge").unwrap();
        assert_eq!(by_stem.title, "Three-way merge");
        let by_title = index.resolve("sync DESIGN").unwrap();
        assert_eq!(by_title.id, "202611271030");
        let with_heading = index.resolve("Order matters#why").unwrap();
        assert_eq!(with_heading.path, "notes/topics/Order matters.md");
        assert!(index.resolve("nothing").is_none());
        assert!(index.resolve("").is_none());
    }

    #[test]
    fn finds_backlinks_and_broken_links() {
        let index = index();
        let sync = index.resolve("202611271030").unwrap();
        assert_eq!(
            paths(&index.backlinks(sync)),
            vec![
                "notes/202611271100-three-way-merge.md",
                "journal/2026-11-27.md",
            ]
        );
        assert_eq!(
            index.broken_links(),
            vec![("notes/202611271100-three-way-merge.md", "missing note")]
        );
    }

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn resolves_a_note_by_an_alias() {
        let note = Note::parse(
            "notes/202611271030-a-great-idea.md",
            "---\ntitle: A great idea\naliases:\n- My Idea\n- other name\n---\n",
        );
        assert_eq!(note.aliases, vec!["My Idea", "other name"]);
        let single = Note::parse("notes/x.md", "---\naliases: One Name\n---\n");
        assert_eq!(single.aliases, vec!["One Name"]);

        let index = NoteIndex::from_notes(vec![note]);
        assert_eq!(index.resolve("my idea").unwrap().title, "A great idea");
        assert!(index.resolve("idea").is_none());
    }

    #[test]
    fn only_the_block_at_the_start_is_front_matter() {
        let text = "---\ntitle: Real\n---\n\nBody.\n\n---\ntitle: Not front matter\n---\n";
        assert_eq!(Note::parse("notes/x.md", text).title, "Real");

        let late = "Body first.\n\n---\ntitle: Not front matter\n---\n";
        assert_eq!(Note::parse("notes/x.md", late).title, "x");
    }

    #[test]
    fn makes_ids_from_the_creation_time() {
        assert_eq!(
            note_id(d("2026-11-27"), 9, 5).as_deref(),
            Some("202611270905")
        );
        assert_eq!(note_id(d("2026-11-27"), 24, 0), None);
        assert_eq!(note_id(d("2026-11-27"), 0, 60), None);
    }

    #[test]
    fn makes_file_name_slugs_from_titles() {
        assert_eq!(slug("Sync design"), "sync-design");
        assert_eq!(slug("  What's the *point*?  "), "what-s-the-point");
        assert_eq!(slug("Größe & Maß"), "größe-maß");
        assert_eq!(slug("???"), "");
        assert_eq!(slug(&"word ".repeat(40)).chars().count(), 59);
    }

    #[test]
    fn creates_a_note_that_reads_back_the_same() {
        let mut storage = MemoryStorage::new();
        let mut index = NoteIndex::default();
        let title = "Sync: the \"hard\" part #1";
        let created = index
            .create(
                &mut storage,
                "202611271030",
                &NewNote {
                    title,
                    kind: Some("permanent"),
                    tags: &["sync", "#design", " "],
                },
            )
            .unwrap();

        assert_eq!(created.path, "notes/202611271030-sync-the-hard-part-1.md");
        assert_eq!(created.id, "202611271030");
        assert_eq!(created.title, title);
        assert_eq!(created.kind.as_deref(), Some("permanent"));
        assert_eq!(created.tags, vec!["sync", "design"]);

        // A new load of the storage finds the same note.
        let text = storage.read(&created.path).unwrap().unwrap();
        assert!(text.starts_with("---\n"), "{text:?}");
        assert!(text.ends_with("\n---\n\n"), "{text:?}");
        let reloaded = NoteIndex::load(&storage).unwrap();
        assert_eq!(reloaded.notes(), std::slice::from_ref(&created));
        // The index that created the note finds it at once, by its id and
        // by its file name. It is equal to an index that read the note from
        // the storage.
        for name in ["202611271030", "202611271030-sync-the-hard-part-1"] {
            assert_eq!(index.resolve(name), Some(&created), "{name}");
        }
        assert_eq!(index, reloaded);
        assert_eq!(index.notes(), &[created]);
    }

    #[test]
    fn refuses_to_create_over_an_existing_note() {
        let mut storage = MemoryStorage::with_files(&[("notes/7-taken.md", "mine\n")]);
        let mut index = NoteIndex::load(&storage).unwrap();
        let new = NewNote {
            title: "Taken",
            kind: None,
            tags: &[],
        };
        let before = storage.clone();

        // The file `notes/7-taken.md` exists. Its id is "7-taken", not "7".
        assert!(index.create(&mut storage, "7", &new).is_err());
        index.create(&mut storage, "8", &new).unwrap();
        assert!(index.create(&mut storage, "8", &new).is_err());
        assert!(index.create(&mut storage, "bad id", &new).is_err());
        assert!(index.create(&mut storage, "../9", &new).is_err());
        let untitled = NewNote { title: "  ", ..new };
        assert!(index.create(&mut storage, "9", &untitled).is_err());

        assert_eq!(
            storage.read("notes/7-taken.md").unwrap(),
            before.read("notes/7-taken.md").unwrap()
        );
        assert_eq!(index.notes().len(), 2);
    }

    #[test]
    fn finds_a_free_id_when_the_minute_is_taken() {
        let mut storage = MemoryStorage::new();
        let mut index = NoteIndex::default();
        let new = NewNote {
            title: "First",
            kind: None,
            tags: &[],
        };
        let day = d("2026-11-27");
        assert_eq!(index.free_id(day, 10, 59).unwrap(), "202611271059");
        index.create(&mut storage, "202611271059", &new).unwrap();
        assert_eq!(index.free_id(day, 10, 59).unwrap(), "202611271100");
        assert_eq!(index.free_id(day, 10, 58).unwrap(), "202611271058");
        assert!(index.free_id(day, 25, 0).is_err());

        // No minute of the same day comes after 23:59.
        index.create(&mut storage, "202611272359", &new).unwrap();
        assert!(index.free_id(day, 23, 59).is_err());
    }

    #[test]
    fn finds_notes_by_tag_and_by_text() {
        let index = index();
        assert_eq!(
            paths(&index.tagged("#design")),
            vec![
                "notes/202611271030-sync-design.md",
                "notes/topics/Order matters.md",
            ]
        );
        assert_eq!(
            paths(&index.search("BASE merge")),
            vec!["notes/202611271100-three-way-merge.md"]
        );
        assert!(index.search("   ").is_empty());
        assert!(index.search("zebra").is_empty());
    }
}
