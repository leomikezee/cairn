//! The notes of a vault and the wikilinks between them.
//!
//! A note is a Markdown file in `notes/` or `journal/`. A note can start
//! with YAML front matter, and a note links to other notes with
//! `[[wikilinks]]`. `specs/note-format.md` specifies the format.
//!
//! The `pulldown-cmark` crate parses the Markdown, so a wikilink in a code
//! block is not a link. The `serde_yaml_ng` crate parses the front matter.

use handlebars::{Handlebars, handlebars_helper};
use pulldown_cmark::{
    Event, HeadingLevel, LinkType, MetadataBlockKind, Options, Parser, Tag, TagEnd,
};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::str::Lines;

use serde_yaml_ng::{Mapping, Value};

use crate::date::{Date, HOURS_IN_DAY, LocalTime, MINUTES_IN_HOUR};
use crate::error::{Error, Result};
use crate::query::has_every_word;
use crate::storage::{HIDDEN_PREFIX, SEPARATOR, Storage, join, walk};
use crate::task::Task;
use crate::vault::{Entry, ListKind, Vault};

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
/// The text of a new template.
const DEFAULT_TEMPLATE: &str = "---\nid: \"{{id}}\"\ntitle: {{yaml title}}\n---\n\n# {{title}}\n";
/// The name of the Handlebars helper that writes a text as one YAML value,
/// for front matter: `title: {{yaml title}}`. A title with a quote or a
/// backslash then still gives valid YAML.
const YAML_HELPER: &str = "yaml";

handlebars_helper!(yaml_value: |text: str| yaml_scalar(text));

/// Returns a text as one YAML scalar that reads back as the same text.
/// `serde_yaml_ng` adds the quotes that YAML needs.
fn yaml_scalar(text: &str) -> String {
    match serde_yaml_ng::to_string(&Value::String(text.to_string())) {
        Ok(yaml) => yaml.trim_end().to_string(),
        // Writing a text cannot fail. A double-quoted string of Rust is
        // also a YAML string for the rare text that this could miss.
        Err(_) => format!("{text:?}"),
    }
}
/// The end of the file name of a note.
pub const NOTE_EXTENSION: &str = ".md";
/// The line that starts and ends the front matter.
const FENCE: &str = "---";
/// The other line that can end the front matter, as in YAML.
const CLOSING_FENCE: &str = "...";
/// The character before the heading in a wikilink, as in `[[note#heading]]`.
const HEADING_MARK: char = '#';
/// The characters that the text of a wikilink cannot contain. The
/// Markdown parser accepts them, so `[["a"], ["b"]]`, a list of lists, would
/// be a link to `"a"], ["b"`.
const NOT_IN_LINK: [char; 2] = ['[', ']'];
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
                    let valid = !target.is_empty() && !target.contains(NOT_IN_LINK);
                    if valid && !links.iter().any(|link| link == target) {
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

    /// Returns the day of a journal note, from its file name
    /// `YYYY-MM-DD.md` directly in the journal folder. Returns `None` for a
    /// note in another folder, including a subfolder of the journal folder,
    /// and for a journal note with another name.
    pub fn journal_date(&self) -> Option<Date> {
        let in_journal = self
            .path
            .strip_prefix(JOURNAL_DIR)
            .and_then(|rest| rest.strip_prefix(SEPARATOR))
            .is_some_and(|name| !name.contains(SEPARATOR));
        if in_journal {
            Date::parse(self.stem())
        } else {
            None
        }
    }

    /// Returns the text that a list shows beside the id of the note. For
    /// most notes, the text is the title.
    ///
    /// The journal note that Cairn creates has the date as its title, and
    /// the date is also its id. A list would show the date two times. For
    /// such a note, the text is the first line that a person wrote below
    /// the heading. The text is empty if the note has no such line yet.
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

    /// Returns the lines of the note after its front matter, without the
    /// blank lines at the start. A front end shows these lines as the text
    /// of the note.
    pub fn body_lines(&self) -> impl Iterator<Item = &str> {
        let (_, rest) = split_front_matter(&self.text);
        rest.skip_while(|line| line.trim().is_empty())
    }

    /// Returns true if the note has the tag. Case does not matter.
    pub fn has_tag(&self, tag: &str) -> bool {
        let tag = tag.to_lowercase();
        self.tags.iter().any(|own| own.to_lowercase() == tag)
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
    if text.is_empty() { None } else { Some(text) }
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
    /// The folder of the note below `notes/`, such as `projects/kitchen`.
    /// An empty value is `notes/` itself.
    pub folder: &'a str,
}

/// Returns the id for a note with this creation time, in the form
/// `YYYYMMDDHHMM`.
pub fn note_id(at: LocalTime) -> String {
    let date = at.date();
    format!(
        "{:04}{:02}{:02}{:02}{:02}",
        date.year(),
        date.month(),
        date.day(),
        at.hour(),
        at.minute()
    )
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

/// Returns the names of all `.md` templates in `notes/templates/` and its
/// subdirectories, sorted by name. A name is the path below
/// `notes/templates/` without `.md`, such as `meeting` or `work/standup`.
/// Skips hidden files and folders.
pub fn list_templates<S: Storage + ?Sized>(storage: &S) -> Result<Vec<String>> {
    let prefix = format!("{TEMPLATES_DIR}{SEPARATOR}");
    let mut names = Vec::new();
    for path in walk(storage, TEMPLATES_DIR)? {
        if let Some(name) = path
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(NOTE_EXTENSION))
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
}

/// Reads an existing template from `notes/templates/` and returns its vault
/// path and contents.
pub fn read_template<S: Storage + ?Sized>(storage: &S, name: &str) -> Result<(String, String)> {
    let (clean, path) = template_path(name)?;
    let Some(text) = storage.read(&path)? else {
        return Err(Error::NoTemplate(clean));
    };
    Ok((path, text))
}

/// Creates a new Handlebars template file in `notes/templates/` with starter
/// content and returns its vault path. Returns an error if the name is
/// invalid or the template already exists.
pub fn create_template<S: Storage + ?Sized>(storage: &mut S, name: &str) -> Result<String> {
    let (_, path) = template_path(name)?;
    if storage.exists(&path)? {
        return Err(Error::FileExists(path));
    }
    storage.write(&path, DEFAULT_TEMPLATE)?;
    Ok(path)
}

/// Returns the vault path of a template to edit. Keeps a template that
/// exists, and creates a missing one with the starter text. The second
/// value is true if the call created the template.
pub fn edit_template<S: Storage + ?Sized>(storage: &mut S, name: &str) -> Result<(String, bool)> {
    match read_template(storage, name) {
        Ok((path, _)) => Ok((path, false)),
        Err(Error::NoTemplate(_)) => Ok((create_template(storage, name)?, true)),
        Err(error) => Err(error),
    }
}

/// Deletes an existing template from `notes/templates/` and returns its
/// vault path.
pub fn remove_template<S: Storage + ?Sized>(storage: &mut S, name: &str) -> Result<String> {
    let (clean, path) = template_path(name)?;
    if !storage.exists(&path)? {
        return Err(Error::NoTemplate(clean));
    }
    storage.remove(&path)?;
    Ok(path)
}

/// The fields of a new note after [`NoteIndex::prepare_new`] checked them.
struct Prepared<'a> {
    /// The title without whitespace at its ends.
    title: &'a str,
    /// The folder below `notes/`, without a separator at its ends.
    folder: &'a str,
    /// The vault path of the new file.
    path: String,
    /// The `type` field, or `None` for an empty one.
    kind: Option<&'a str>,
    /// The tags, without whitespace and without a leading `#`.
    tags: Vec<&'a str>,
}

/// The variables that Handlebars gives a template for a new note.
#[derive(Serialize)]
struct TemplateVars<'a> {
    id: &'a str,
    title: &'a str,
    slug: String,
    date: String,
    time: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    kind: Option<&'a str>,
    tags: Vec<&'a str>,
    folder: &'a str,
}

/// Returns true if `line` ends the front matter: `---`, or `...` as YAML
/// also allows. `pulldown-cmark` accepts the same two lines.
fn is_closing_fence(line: &str) -> bool {
    let line = line.trim_end();
    line == FENCE || line == CLOSING_FENCE
}

/// Splits the lines of `text` at its front matter. Returns the lines
/// between the `---` line at the start and the line that ends the front
/// matter, and the lines after that line.
///
/// The front matter is `None` if the text does not start with `---`, and
/// then the rest is every line. It is also `None` if no line ends the front
/// matter, and then the rest is empty.
fn split_front_matter(text: &str) -> (Option<Vec<&str>>, Lines<'_>) {
    let mut lines = text.lines();
    if text
        .lines()
        .next()
        .is_none_or(|first| first.trim_end() != FENCE)
    {
        return (None, lines);
    }
    lines.next();
    let mut yaml = Vec::new();
    for line in lines.by_ref() {
        if is_closing_fence(line) {
            return (Some(yaml), lines);
        }
        yaml.push(line);
    }
    (None, lines)
}

/// Returns the YAML of the front matter at the start of `text`, or `None`
/// if the text does not start with front matter.
fn front_matter_of(text: &str) -> Option<String> {
    split_front_matter(text).0.map(|yaml| yaml.join("\n"))
}

/// Builds the YAML front matter block for a new note.
fn build_front_matter(id: &str, title: &str, kind: Option<&str>, tags: &[&str]) -> Result<String> {
    // `serde_yaml_ng` quotes the values, so any title gives valid YAML.
    let mut fields = Mapping::new();
    fields.insert(Value::from(FIELD_ID), Value::from(id));
    fields.insert(Value::from(FIELD_TITLE), Value::from(title));
    if let Some(kind) = kind {
        fields.insert(Value::from(FIELD_TYPE), Value::from(kind));
    }
    if !tags.is_empty() {
        let sequence: Vec<Value> = tags.iter().map(|tag| Value::from(*tag)).collect();
        fields.insert(Value::from(FIELD_TAGS), Value::Sequence(sequence));
    }
    let yaml = serde_yaml_ng::to_string(&Value::Mapping(fields))
        .map_err(|error| Error::Invalid(format!("cannot write front matter: {error}")))?;
    Ok(format!("{FENCE}\n{}\n{FENCE}\n\n", yaml.trim_end()))
}

/// Returns the tags of a new note without whitespace and without a leading
/// `#`. Drops an empty tag.
fn normalize_tags<'a>(tags: &'a [&'a str]) -> Vec<&'a str> {
    tags.iter()
        .map(|tag| tag.trim().trim_start_matches(TAG_MARK))
        .filter(|tag| !tag.is_empty())
        .collect()
}

/// Returns a template name without `.md`, and its vault path below
/// `notes/templates/`. Accepts names with or without `.md`. Rejects empty
/// names, hidden paths, and paths that leave `notes/templates/`.
fn template_path(name: &str) -> Result<(String, String)> {
    let trimmed = name.trim().trim_matches(SEPARATOR);
    let clean = trimmed.strip_suffix(NOTE_EXTENSION).unwrap_or(trimmed);
    if clean.is_empty()
        || clean
            .split(SEPARATOR)
            .any(|part| part.is_empty() || part.starts_with(HIDDEN_PREFIX))
    {
        return Err(Error::Invalid(format!(
            "{name:?} is not a valid template name"
        )));
    }
    let path = join(TEMPLATES_DIR, &format!("{clean}{NOTE_EXTENSION}"));
    Ok((clean.to_string(), path))
}

/// Checks a folder below `notes/`, such as `projects/kitchen`, and returns
/// it without separators at its ends, with its vault path. An empty folder
/// is `notes/` itself.
fn notes_folder(folder: &str) -> Result<(&str, String)> {
    let folder = folder.trim_matches(SEPARATOR);
    // The note index does not read a hidden folder, so a note in one
    // would not show anywhere. A name of dots would also leave `notes/`.
    if folder
        .split(SEPARATOR)
        .any(|part| part.starts_with(HIDDEN_PREFIX))
    {
        return Err(Error::Invalid(format!(
            "{folder:?} is not a folder for notes. A folder name does not start with a dot."
        )));
    }
    if folder == TEMPLATES_SUBDIR || folder.starts_with(&format!("{TEMPLATES_SUBDIR}{SEPARATOR}")) {
        return Err(Error::Invalid(format!(
            "{TEMPLATES_DIR}/ holds templates, not notes. Use `cairn note template edit` to create a template."
        )));
    }
    let dir = if folder.is_empty() {
        NOTES_DIR.to_string()
    } else {
        join(NOTES_DIR, folder)
    };
    Ok((folder, dir))
}

/// Creates a folder below `notes/`, such as `projects/kitchen`, with the
/// folders above it, and returns its vault path. The folder follows the
/// rules of the folder of a new note. A folder that exists is an error, so
/// that a front end can say so.
pub fn create_folder<S: Storage + ?Sized>(storage: &mut S, folder: &str) -> Result<String> {
    let (name, dir) = notes_folder(folder)?;
    if name.is_empty() {
        return Err(Error::Invalid("a new folder needs a name".into()));
    }
    if !storage.create_dir(&dir)? {
        return Err(Error::FileExists(dir));
    }
    Ok(dir)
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

/// The characters other than letters and digits that the id of a new note
/// can have.
const ID_EXTRA_CHARS: [char; 2] = ['-', '_'];

fn is_note_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_alphanumeric() || ID_EXTRA_CHARS.contains(&c))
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

    /// Returns the position of the note for a wikilink target. The name is
    /// the text before the first `#`. The rest is a heading that Cairn
    /// ignores.
    fn resolve(&self, target: &str) -> Option<usize> {
        let name = target
            .split_once(HEADING_MARK)
            .map_or(target, |(name, _)| name);
        self.find(name.trim())
    }

    /// Returns the position of the note with a name. Compares the name with
    /// the ids, then the file names without `.md`, then the titles, and
    /// then the aliases.
    fn find(&self, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        self.ids
            .get(name)
            .or_else(|| self.stems.get(name))
            .or_else(|| {
                let lower = name.to_lowercase();
                self.titles.get(&lower).or_else(|| self.aliases.get(&lower))
            })
            .copied()
    }
}

/// A wikilink of a note, with the note that it names.
#[derive(Debug, Clone, Copy)]
pub enum Link<'a> {
    /// The link names this note.
    To(&'a Note),
    /// No note has the text of the link. The value is that text.
    Broken(&'a str),
}

impl PartialEq for Link<'_> {
    /// Two links are equal if they name the same note of the index, or if
    /// they are broken and have the same text.
    fn eq(&self, other: &Link<'_>) -> bool {
        match (self, other) {
            (Link::To(a), Link::To(b)) => std::ptr::eq(*a, *b),
            (Link::Broken(a), Link::Broken(b)) => a == b,
            _ => false,
        }
    }
}

/// The things that belong to a note. [`NoteIndex::related`] builds the
/// value.
#[derive(Debug, Clone)]
pub struct Related<'a> {
    /// The notes that the note links to, in the order of the links.
    pub links: Vec<Link<'a>>,
    /// The notes that link to the note, in index order.
    pub backlinks: Vec<&'a Note>,
    /// The names of the projects of the note, in the order of the names.
    pub projects: BTreeSet<&'a str>,
    /// The open tasks that refer to the note, in list order and then in
    /// file order.
    pub tasks: Vec<Entry<'a>>,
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
    /// subdirectories. Skips `notes/templates/` and hidden files and folders.
    pub fn load<S: Storage + ?Sized>(storage: &S) -> Result<NoteIndex> {
        let templates_prefix = format!("{TEMPLATES_DIR}{SEPARATOR}");
        let mut notes = Vec::new();
        for dir in NOTE_DIRS {
            for path in walk(storage, dir)? {
                if !path.ends_with(NOTE_EXTENSION) || path.starts_with(&templates_prefix) {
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
    /// next free minute of the same day, so two notes that a person creates
    /// in the same minute get different ids. Returns an error if no minute
    /// is free until the end of the day.
    pub fn free_id(&self, at: LocalTime) -> Result<String> {
        let date = at.date();
        (at.minute_of_day()..HOURS_IN_DAY * MINUTES_IN_HOUR)
            .filter_map(|minute| {
                LocalTime::new(date, minute / MINUTES_IN_HOUR, minute % MINUTES_IN_HOUR)
            })
            .map(note_id)
            .find(|id| !self.notes.iter().any(|note| note.id == *id))
            .ok_or_else(|| Error::Invalid(format!("no free note id left on {date}")))
    }

    /// Checks the fields of a new note and returns them in the form that
    /// the note gets.
    fn prepare_new<'a, S: Storage + ?Sized>(
        &self,
        storage: &S,
        id: &str,
        new: &'a NewNote<'a>,
    ) -> Result<Prepared<'a>> {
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
        let (folder, dir) = notes_folder(new.folder)?;
        let path = join(&dir, &file_name(id, title));
        // The storage refuses a path that is not a vault path, such as one
        // with an empty part.
        if storage.exists(&path)? {
            return Err(Error::FileExists(path));
        }
        Ok(Prepared {
            title,
            folder,
            path,
            kind: new.kind.map(str::trim).filter(|kind| !kind.is_empty()),
            tags: normalize_tags(new.tags),
        })
    }

    /// Adds the note at `path` with the text `text` to the index, and
    /// returns it.
    fn push(&mut self, path: &str, text: &str) -> Note {
        let note = Note::parse(path, text);
        self.lookup.add(self.notes.len(), &note);
        self.notes.push(note.clone());
        note
    }

    /// Creates the note `<id>-<slug>.md` with front matter, writes the file,
    /// and adds the note to the index. The note goes to `notes/`, or to the
    /// folder below `notes/` that `new` names. The storage creates a folder
    /// that does not exist. If a note has the id or the file exists, returns
    /// an error and writes nothing.
    pub fn create<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        id: &str,
        new: &NewNote<'_>,
    ) -> Result<Note> {
        let new = self.prepare_new(storage, id, new)?;
        let text = build_front_matter(id, new.title, new.kind, &new.tags)?;
        storage.write(&new.path, &text)?;
        Ok(self.push(&new.path, &text))
    }

    /// Creates a note from a Handlebars template in `notes/templates/`,
    /// writes the file, and adds the note to the index.
    ///
    /// If the rendered template starts with YAML front matter, Cairn writes
    /// the rendered text as the file. Otherwise, Cairn puts the standard
    /// front matter above the rendered text.
    pub fn create_from_template<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        id: &str,
        new: &NewNote<'_>,
        template: &str,
        at: LocalTime,
    ) -> Result<Note> {
        let new = self.prepare_new(storage, id, new)?;
        let (template_name, source_path) = template_path(template)?;
        let Some(source) = storage.read(&source_path)? else {
            return Err(Error::NoTemplate(template_name));
        };

        let vars = TemplateVars {
            id,
            title: new.title,
            slug: slug(new.title),
            date: at.date().to_string(),
            time: at.time(),
            kind: new.kind,
            tags: new.tags.clone(),
            folder: new.folder,
        };
        let mut handlebars = Handlebars::new();
        // Markdown uses characters such as `>`, `&`, and quotes directly.
        handlebars.register_escape_fn(handlebars::no_escape);
        handlebars.register_helper(YAML_HELPER, Box::new(yaml_value));
        let rendered = handlebars
            .render_template(&source, &vars)
            .map_err(|error| {
                Error::Invalid(format!("template {template_name:?} failed: {error}"))
            })?;

        let text = if let Some(yaml) = front_matter_of(&rendered) {
            // Cairn reads a note with front matter that is not valid YAML
            // as a note without front matter, so the note would lose its
            // id, its type, and its tags without a word. A title with a
            // quote does this to `title: "{{title}}"`.
            if let Err(error) = serde_yaml_ng::from_str::<Value>(&yaml) {
                return Err(Error::Invalid(format!(
                    "template {template_name:?} gives front matter that is not valid YAML \
                     ({error}). Write a text value as {{{{{YAML_HELPER} title}}}}."
                )));
            }
            rendered
        } else {
            let header = build_front_matter(id, new.title, new.kind, &new.tags)?;
            let body = rendered.trim_start_matches(['\r', '\n']);
            format!("{header}{body}")
        };
        storage.write(&new.path, &text)?;
        Ok(self.push(&new.path, &text))
    }

    /// Returns the journal note of a day, the note `journal/YYYY-MM-DD.md`.
    /// If the day has no journal note, creates the file with one heading,
    /// the date, and adds the note to the index. A journal note that exists
    /// stays as it is.
    pub fn journal<S: Storage + ?Sized>(&mut self, storage: &mut S, day: Date) -> Result<Note> {
        if let Some(note) = self
            .notes
            .iter()
            .find(|note| note.journal_date() == Some(day))
        {
            return Ok(note.clone());
        }
        let path = join(JOURNAL_DIR, &format!("{day}{NOTE_EXTENSION}"));
        // Another program can create the file after the index read the
        // vault. Then the file is not in the index, and it must not change.
        let text = match storage.read(&path)? {
            Some(text) => text,
            None => {
                let text = format!("# {day}\n");
                storage.write(&path, &text)?;
                text
            }
        };
        Ok(self.push(&path, &text))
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
        let tag = tag.trim_start_matches(TAG_MARK);
        self.notes.iter().filter(|note| note.has_tag(tag)).collect()
    }

    /// Returns the notes that belong to a project, in index order. A note
    /// belongs to a project in one of two ways:
    ///
    /// - The note has a tag with the name of the project. Case does not
    ///   matter.
    /// - An open task of the project in `vault` refers to the note with its
    ///   note tag.
    pub fn of_project(&self, vault: &Vault, name: &str) -> Vec<&Note> {
        let referred: Vec<&Note> = vault
            .open_in_project(name)
            .iter()
            .filter_map(|entry| entry.task.note_id())
            .filter_map(|id| self.resolve(id))
            .collect();
        let tag = name.trim_start_matches(TAG_MARK);
        self.notes
            .iter()
            .filter(|note| {
                note.has_tag(tag) || referred.iter().any(|other| std::ptr::eq(*other, *note))
            })
            .collect()
    }

    /// Returns the things that belong to a note: the notes that it links
    /// to, the notes that link to it, its projects, and its tasks.
    ///
    /// - A task belongs to a note if the task is open, is not in the
    ///   archive, and refers to the note with its note tag.
    /// - A project belongs to a note if the note has a tag with the name of
    ///   the project, or if one of those tasks is in the project. Case does
    ///   not matter for the tag.
    pub fn related<'a>(&'a self, vault: &'a Vault, note: &'a Note) -> Related<'a> {
        // A note can link to another note in more than one way: by its id,
        // by its title, and by an alias. Each note is in the result one
        // time. A link without a note is there one time for each text.
        let mut links: Vec<Link<'a>> = Vec::new();
        for text in &note.links {
            let link = match self.resolve(text) {
                Some(target) => Link::To(target),
                None => Link::Broken(text),
            };
            if !links.contains(&link) {
                links.push(link);
            }
        }

        let refers = |task: &Task| {
            let target = task.note_id().and_then(|id| self.resolve(id));
            target.is_some_and(|target| std::ptr::eq(target, note))
        };
        let tasks: Vec<Entry<'a>> = [ListKind::Inbox, ListKind::Todo]
            .into_iter()
            .flat_map(|kind| vault.open_in(kind))
            .filter(|entry| refers(entry.task))
            .collect();

        let mut projects: BTreeSet<&'a str> = vault
            .projects()
            .into_iter()
            .filter(|name| note.has_tag(name))
            .collect();
        for entry in &tasks {
            projects.extend(entry.task.projects());
        }

        Related {
            links,
            backlinks: self.backlinks(note),
            projects,
            tasks,
        }
    }

    /// Returns the notes that contain every word of the query in the title
    /// or in the text. Case does not matter. An empty query matches no
    /// note.
    pub fn search(&self, query: &str) -> Vec<&Note> {
        if query.trim().is_empty() {
            return Vec::new();
        }
        // A word has no whitespace, so no word matches across the line
        // break between the title and the text.
        self.notes
            .iter()
            .filter(|note| has_every_word(&format!("{}\n{}", note.title, note.text), query))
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
    fn the_first_number_sign_starts_the_heading_of_a_link() {
        let index = NoteIndex::from_notes(vec![
            Note::parse("notes/a.md", "---\ntitle: \"Part #1\"\n---\n"),
            Note::parse(
                "notes/b.md",
                "# Part\n\nSee [[Part #1]] and [[Part#intro]].\n",
            ),
        ]);
        // The text before the first `#` is the name, so a title with a `#`
        // is found only by its id or its file name.
        assert_eq!(index.resolve("Part #1").unwrap().path, "notes/b.md");
        assert_eq!(index.resolve("Part#intro").unwrap().path, "notes/b.md");
        assert_eq!(index.resolve(" Part # intro ").unwrap().path, "notes/b.md");
        assert_eq!(index.resolve("a#1").unwrap().path, "notes/a.md");
        assert!(index.resolve("#intro").is_none());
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
    fn a_note_belongs_to_a_project_by_its_tag_or_by_an_open_task() {
        let storage = MemoryStorage::with_files(&[
            (
                "todo.txt",
                "Order tiles +kitchen note:202611271030\n\
                 x 2026-11-20 Old +kitchen note:c\n\
                 Call +garden note:b\n",
            ),
            ("notes/202611271030-tiles.md", "# Tiles\n"),
            ("notes/b.md", "---\ntags: [Kitchen]\n---\n# B\n"),
            ("notes/c.md", "# C\n"),
        ]);
        let index = NoteIndex::load(&storage).unwrap();
        let vault = Vault::load(&storage).unwrap();
        // The first note has an open task of the project, and the second
        // note has the tag. The third note has only a completed task.
        assert_eq!(
            paths(&index.of_project(&vault, "kitchen")),
            vec!["notes/202611271030-tiles.md", "notes/b.md"]
        );
        assert_eq!(
            paths(&index.of_project(&vault, "garden")),
            vec!["notes/b.md"]
        );
        assert!(index.of_project(&vault, "none").is_empty());
    }

    #[test]
    fn a_note_has_its_links_its_projects_and_its_tasks() {
        let storage = MemoryStorage::with_files(&[
            (
                "todo.txt",
                "Order tiles +kitchen note:tiles\n\
                 x 2026-11-20 Old +garden note:tiles\n\
                 Call Bob +work\n",
            ),
            ("inbox.txt", "Ask about grout note:Tiles\n"),
            ("done.txt", "Archived +attic note:tiles\n"),
            (
                "notes/tiles.md",
                "---\ntags: [Work]\n---\n# Tiles\n\nSee [[grout]], [[Grout|the grout]], and [[missing]].\n",
            ),
            ("notes/grout.md", "# Grout\n\nBack to [[tiles]].\n"),
        ]);
        let index = NoteIndex::load(&storage).unwrap();
        let vault = Vault::load(&storage).unwrap();
        let tiles = index.resolve("tiles").unwrap();
        let grout = index.resolve("grout").unwrap();
        let related = index.related(&vault, tiles);

        // The two links to one note are one link. A link without a note
        // keeps its text.
        assert_eq!(
            related.links,
            vec![Link::To(grout), Link::Broken("missing")]
        );
        assert_eq!(paths(&related.backlinks), vec!["notes/grout.md"]);
        // The open tasks of the inbox and of the todo list refer to the
        // note. The completed task and the task of the archive do not
        // count.
        let tasks: Vec<String> = related
            .tasks
            .iter()
            .map(|entry| entry.task.to_string())
            .collect();
        assert_eq!(
            tasks,
            vec![
                "Ask about grout note:Tiles",
                "Order tiles +kitchen note:tiles"
            ]
        );
        // A project comes from a task of the note, or from a tag of the
        // note that names a project with an open task.
        let projects: Vec<&str> = related.projects.iter().copied().collect();
        assert_eq!(projects, vec!["kitchen", "work"]);

        let none = index.related(&vault, grout);
        assert!(none.tasks.is_empty() && none.projects.is_empty());
        assert_eq!(none.links, vec![Link::To(tiles)]);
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
        assert_eq!(note_id(at(d("2026-11-27"), 9, 5)), "202611270905");
    }

    fn at(date: Date, hour: u32, minute: u32) -> LocalTime {
        LocalTime::new(date, hour, minute).unwrap()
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
    }

    #[test]
    fn creates_the_journal_note_of_a_day_one_time() {
        let mut storage = MemoryStorage::with_files(&[(
            "journal/2026-11-26.md",
            "# Thursday\n\nWorked on the merge.\n",
        )]);
        let mut index = NoteIndex::load(&storage).unwrap();

        // A day without a note gets a file with the date as its heading.
        let friday = index.journal(&mut storage, d("2026-11-27")).unwrap();
        assert_eq!(friday.path, "journal/2026-11-27.md");
        assert_eq!(friday.title, "2026-11-27");
        assert_eq!(friday.journal_date(), Some(d("2026-11-27")));
        assert_eq!(
            storage.read("journal/2026-11-27.md").unwrap().as_deref(),
            Some("# 2026-11-27\n")
        );
        assert_eq!(index.resolve("2026-11-27"), Some(&friday));

        // A second call and a call for a day with a note change nothing.
        let before = storage.clone();
        assert_eq!(
            index.journal(&mut storage, d("2026-11-27")).unwrap(),
            friday
        );
        let thursday = index.journal(&mut storage, d("2026-11-26")).unwrap();
        assert_eq!(thursday.title, "Thursday");
        assert_eq!(storage, before);
        assert_eq!(index.notes().len(), 2);

        // A file that another program wrote after the load stays as it is.
        storage
            .write("journal/2026-11-28.md", "# Saturday\n")
            .unwrap();
        let saturday = index.journal(&mut storage, d("2026-11-28")).unwrap();
        assert_eq!(saturday.title, "Saturday");
        assert_eq!(
            storage.read("journal/2026-11-28.md").unwrap().as_deref(),
            Some("# Saturday\n")
        );
    }

    #[test]
    fn the_templates_dir_is_below_the_notes_dir() {
        assert_eq!(TEMPLATES_DIR, join(NOTES_DIR, TEMPLATES_SUBDIR));
    }

    #[test]
    fn a_note_in_a_subfolder_of_the_journal_is_not_the_note_of_a_day() {
        let mut storage =
            MemoryStorage::with_files(&[("journal/2026/2026-11-26.md", "# Thursday\n")]);
        let mut index = NoteIndex::load(&storage).unwrap();
        // The file is still a note.
        assert_eq!(index.notes().len(), 1);
        assert_eq!(index.notes()[0].journal_date(), None);
        let thursday = index.journal(&mut storage, d("2026-11-26")).unwrap();
        assert_eq!(thursday.path, "journal/2026-11-26.md");
        assert_eq!(index.notes().len(), 2);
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
                    folder: "",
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
        let new = titled("Taken");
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
    fn creates_a_note_in_a_folder_below_notes() {
        let mut storage = MemoryStorage::with_files(&[("notes/7-first.md", "# First\n")]);
        let mut index = NoteIndex::load(&storage).unwrap();
        let new = |folder| NewNote {
            folder,
            ..titled("Tile choices")
        };

        // The folder does not exist yet. A slash at an end changes nothing.
        let created = index
            .create(&mut storage, "8", &new("/projects/kitchen/"))
            .unwrap();
        assert_eq!(created.path, "notes/projects/kitchen/8-tile-choices.md");
        assert!(storage.exists(&created.path).unwrap());
        // A new load finds the note in its folder, and a link finds it by
        // its id.
        let reloaded = NoteIndex::load(&storage).unwrap();
        assert_eq!(reloaded.resolve("8"), Some(&created));

        // An id is unique in the whole vault, and not only in a folder.
        assert_eq!(
            index.create(&mut storage, "8", &new("other")),
            Err(Error::NoteIdTaken("8".to_string()))
        );

        // A folder cannot leave `notes/`, cannot be hidden, and cannot have
        // an empty name in its path.
        let before = storage.clone();
        for folder in [
            "..",
            "../journal",
            "a/../..",
            ".hidden",
            "a/.b",
            "a//b",
            "a\\b",
        ] {
            assert!(
                index.create(&mut storage, "9", &new(folder)).is_err(),
                "{folder:?}"
            );
        }
        assert_eq!(storage, before);
    }

    #[test]
    fn creates_a_folder_below_notes_once() {
        let mut storage = MemoryStorage::new();
        assert_eq!(
            create_folder(&mut storage, "/projects/kitchen/"),
            Ok("notes/projects/kitchen".to_string())
        );
        assert_eq!(
            create_folder(&mut storage, "projects/kitchen"),
            Err(Error::FileExists("notes/projects/kitchen".to_string()))
        );

        // The rules of the folder of a new note apply, and `notes/` itself
        // is not a new folder.
        let before = storage.clone();
        for folder in [
            "",
            "/",
            "..",
            ".hidden",
            "a//b",
            "templates",
            "templates/work",
        ] {
            assert!(create_folder(&mut storage, folder).is_err(), "{folder:?}");
        }
        assert_eq!(storage, before);
    }

    #[test]
    fn finds_a_free_id_when_the_minute_is_taken() {
        let mut storage = MemoryStorage::new();
        let mut index = NoteIndex::default();
        let new = titled("First");
        let day = d("2026-11-27");
        assert_eq!(index.free_id(at(day, 10, 59)).unwrap(), "202611271059");
        index.create(&mut storage, "202611271059", &new).unwrap();
        assert_eq!(index.free_id(at(day, 10, 59)).unwrap(), "202611271100");
        assert_eq!(index.free_id(at(day, 10, 58)).unwrap(), "202611271058");

        // No minute of the same day comes after 23:59.
        index.create(&mut storage, "202611272359", &new).unwrap();
        assert!(index.free_id(at(day, 23, 59)).is_err());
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

    #[test]
    fn lists_markdown_templates_and_skips_hidden_files() {
        let storage = MemoryStorage::with_files(&[
            ("notes/templates/meeting.md", "# {{title}}\n"),
            ("notes/templates/work/standup.md", "# Standup\n"),
            ("notes/templates/readme.txt", "ignored\n"),
            ("notes/templates/.draft.md", "hidden\n"),
            ("notes/templates/.old/note.md", "hidden dir\n"),
            ("notes/a.md", "# Note\n"),
        ]);
        assert_eq!(
            list_templates(&storage).unwrap(),
            vec!["meeting", "work/standup"]
        );
        // The note index does not read the templates in `notes/templates/`.
        let index = NoteIndex::load(&storage).unwrap();
        assert_eq!(index.notes().len(), 1);
        assert_eq!(index.notes()[0].path, "notes/a.md");
    }

    #[test]
    fn creates_reads_and_removes_templates() {
        let mut storage = MemoryStorage::new();
        let path = create_template(&mut storage, "work/meeting").unwrap();
        assert_eq!(path, "notes/templates/work/meeting.md");
        assert_eq!(
            read_template(&storage, "work/meeting").unwrap(),
            (
                "notes/templates/work/meeting.md".to_string(),
                DEFAULT_TEMPLATE.to_string(),
            )
        );
        // A second create of the same template fails and keeps the file.
        assert_eq!(
            create_template(&mut storage, "work/meeting.md"),
            Err(Error::FileExists(
                "notes/templates/work/meeting.md".to_string()
            ))
        );
        assert!(create_template(&mut storage, "../escape").is_err());
        assert!(create_template(&mut storage, ".hidden").is_err());

        // A delete removes the file, and a second delete returns
        // `NoTemplate`.
        assert_eq!(
            remove_template(&mut storage, "work/meeting").unwrap(),
            "notes/templates/work/meeting.md"
        );
        assert_eq!(
            remove_template(&mut storage, "work/meeting"),
            Err(Error::NoTemplate("work/meeting".to_string()))
        );
        assert!(list_templates(&storage).unwrap().is_empty());
    }

    #[test]
    fn a_template_keeps_the_front_matter_of_a_title_with_quotes() {
        let mut storage = MemoryStorage::new();
        create_template(&mut storage, "starter").unwrap();
        storage
            .write("notes/templates/old.md", "---\ntitle: \"{{title}}\"\n---\n")
            .unwrap();
        let mut index = NoteIndex::load(&storage).unwrap();
        let title = r#"Say "hi" to C:\temp"#;
        let new = titled(title);
        let day = d("2026-11-27");

        // The starter template writes the title with the `yaml` helper, so
        // the front matter stays valid and the note keeps its title.
        let note = index
            .create_from_template(
                &mut storage,
                "202611271030",
                &new,
                "starter",
                at(day, 10, 30),
            )
            .unwrap();
        assert_eq!(note.title, title);
        assert_eq!(note.id, "202611271030");

        // A template that writes the title in quotes gives YAML that is not
        // valid. Cairn refuses it and writes no note.
        let error = index
            .create_from_template(&mut storage, "202611271031", &new, "old", at(day, 10, 31))
            .unwrap_err();
        assert!(error.to_string().contains("not valid YAML"), "{error}");
        assert!(
            !storage
                .exists("notes/202611271031-say-hi-to-c-temp.md")
                .unwrap()
        );
    }

    #[test]
    fn creates_a_note_from_a_handlebars_template() {
        let mut storage = MemoryStorage::with_files(&[
            (
                "notes/templates/meeting.md",
                "---\nid: \"{{id}}\"\ntitle: \"{{title}}\"\ntype: {{#if type}}{{type}}{{else}}meeting{{/if}}\ntags: [meeting{{#each tags}}, {{this}}{{/each}}]\n---\n\n# {{title}}\n\nDate: {{date}} {{time}}\n> Quote & \"notes\" for {{slug}}\n",
            ),
            (
                "notes/templates/work/brief.md",
                "## Goal\n\nTopic: {{title}} ({{folder}})\n",
            ),
            ("notes/templates/broken.md", "{{#if title}}unclosed\n"),
        ]);
        let mut index = NoteIndex::load(&storage).unwrap();
        let day = d("2026-11-27");

        // A note cannot go in `notes/templates/`.
        assert!(
            index
                .create(
                    &mut storage,
                    "202611271029",
                    &NewNote {
                        folder: "templates",
                        ..titled("Not a template")
                    },
                )
                .is_err()
        );

        // A template with front matter keeps its rendered front matter.
        // Cairn does not HTML-escape the Markdown characters.
        let meeting = index
            .create_from_template(
                &mut storage,
                "202611271030",
                &NewNote {
                    tags: &["#work"],
                    ..titled("Design review")
                },
                "meeting",
                at(day, 10, 30),
            )
            .unwrap();
        assert_eq!(meeting.path, "notes/202611271030-design-review.md");
        assert_eq!(meeting.id, "202611271030");
        assert_eq!(meeting.title, "Design review");
        assert_eq!(meeting.kind.as_deref(), Some("meeting"));
        assert_eq!(meeting.tags, vec!["meeting", "work"]);
        assert_eq!(
            storage.read(&meeting.path).unwrap().as_deref(),
            Some(
                "---\nid: \"202611271030\"\ntitle: \"Design review\"\ntype: meeting\ntags: [meeting, work]\n---\n\n# Design review\n\nDate: 2026-11-27 10:30\n> Quote & \"notes\" for design-review\n"
            )
        );

        // A template without front matter gets the standard front matter
        // above the rendered body. A template name can end in `.md`.
        let brief = index
            .create_from_template(
                &mut storage,
                "202611271031",
                &NewNote {
                    kind: Some("permanent"),
                    tags: &["work"],
                    folder: "projects",
                    ..titled("Q4 plan")
                },
                "work/brief.md",
                at(day, 10, 31),
            )
            .unwrap();
        assert_eq!(brief.path, "notes/projects/202611271031-q4-plan.md");
        assert_eq!(brief.title, "Q4 plan");
        assert_eq!(brief.kind.as_deref(), Some("permanent"));
        assert_eq!(brief.tags, vec!["work"]);
        assert_eq!(
            storage.read(&brief.path).unwrap().as_deref(),
            Some(
                "---\nid: '202611271031'\ntitle: Q4 plan\ntype: permanent\ntags:\n- work\n---\n\n## Goal\n\nTopic: Q4 plan (projects)\n"
            )
        );

        // A missing or a broken template fails, and Cairn writes no note.
        let before = storage.clone();
        for (title, template) in [("Broken", "broken"), ("Escape", "../notes/a")] {
            let result = index.create_from_template(
                &mut storage,
                "202611271032",
                &titled(title),
                template,
                at(day, 10, 32),
            );
            assert!(result.is_err(), "{template:?}");
        }
        assert_eq!(
            index.create_from_template(
                &mut storage,
                "202611271032",
                &titled("Nope"),
                "missing",
                at(day, 10, 32),
            ),
            Err(Error::NoTemplate("missing".to_string()))
        );
        assert_eq!(storage, before);
    }

    /// Returns a new note with a title and no other field.
    fn titled(title: &str) -> NewNote<'_> {
        NewNote {
            title,
            kind: None,
            tags: &[],
            folder: "",
        }
    }
}
