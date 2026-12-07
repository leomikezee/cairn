//! New notes and the note templates.
//!
//! A new note gets an id from its creation time, a file name from its id
//! and its title, and front matter. A template is a Handlebars file in
//! `notes/templates/` that gives a new note its text. `specs/note-format.md`
//! specifies both.
//!
//! [`crate::note`] exports the public items of this module, so a caller
//! writes `cairn_core::note::create_template`.

use handlebars::{Handlebars, handlebars_helper};
use serde::Serialize;
use serde_yaml_ng::{Mapping, Value};

use crate::date::{HOURS_IN_DAY, LocalTime, MINUTES_IN_HOUR};
use crate::error::{Error, Result};
use crate::note::{
    FENCE, FIELD_ID, FIELD_TAGS, FIELD_TITLE, FIELD_TYPE, NOTE_EXTENSION, NOTES_DIR, Note,
    TEMPLATES_DIR, TEMPLATES_SUBDIR, clean_tag, scan,
};
use crate::note_index::NoteIndex;
use crate::storage::{HIDDEN_PREFIX, SEPARATOR, Storage, join, strip_dir, unchanged, walk};
use crate::todo_file::{LF, LINE_BREAKS, is_one_line};

/// The text of a new template.
const DEFAULT_TEMPLATE: &str = "---\nid: \"{{id}}\"\ntitle: {{yaml title}}\n---\n\n# {{title}}\n";
/// The name of the Handlebars helper that writes a text as one YAML value,
/// for front matter: `title: {{yaml title}}`. A title with a quote or a
/// backslash then still gives valid YAML.
const YAML_HELPER: &str = "yaml";
/// The character between the words of a slug.
const SLUG_SEPARATOR: char = '-';
/// The largest number of characters in a slug.
const MAX_SLUG_LENGTH: usize = 60;
/// The characters other than letters and digits that the id of a new note
/// can have.
const ID_EXTRA_CHARS: [char; 2] = ['-', '_'];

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
            .all(|c| c.is_alphanumeric() || ID_EXTRA_CHARS.contains(&c))
}

/// Returns the names of all `.md` templates in `notes/templates/` and its
/// subdirectories, sorted by name. A name is the path below
/// `notes/templates/` without `.md`, such as `meeting` or `work/standup`.
/// Skips hidden files and folders.
pub fn list_templates<S: Storage + ?Sized>(storage: &S) -> Result<Vec<String>> {
    let files = template_files(storage)?;
    Ok(files.into_iter().map(|file| file.name).collect())
}

/// A template of `notes/templates/` in a list: its name and its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateFile {
    /// The name, which is the path below `notes/templates/` without `.md`,
    /// such as `meeting` or `work/standup`.
    pub name: String,
    /// The vault path, such as `notes/templates/meeting.md`.
    pub path: String,
}

/// Returns the templates that [`list_templates`] names, each with its
/// vault path, sorted by name. A front end that shows the file of each
/// template uses this list and does not build a path from a name.
pub fn template_files<S: Storage + ?Sized>(storage: &S) -> Result<Vec<TemplateFile>> {
    let mut files = Vec::new();
    for path in walk(storage, TEMPLATES_DIR)? {
        if let Some(name) =
            strip_dir(&path, TEMPLATES_DIR).and_then(|rest| rest.strip_suffix(NOTE_EXTENSION))
        {
            files.push(TemplateFile {
                name: name.to_string(),
                path: path.clone(),
            });
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

/// A template of `notes/templates/` with its text, as a front end shows
/// and edits it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Template {
    /// The name, which is the path below `notes/templates/` without `.md`,
    /// such as `meeting` or `work/standup`.
    pub name: String,
    /// The vault path, such as `notes/templates/meeting.md`.
    pub path: String,
    /// The whole text of the file.
    pub text: String,
}

/// Reads an existing template from `notes/templates/`.
pub fn read_template<S: Storage + ?Sized>(storage: &S, name: &str) -> Result<Template> {
    let (name, path) = template_path(name)?;
    match storage.read(&path)? {
        Some(text) => Ok(Template { name, path, text }),
        None => Err(Error::NoTemplate(name)),
    }
}

/// Creates a new Handlebars template file in `notes/templates/` with starter
/// content and returns it. Returns an error if the name is invalid or the
/// template already exists.
pub fn create_template<S: Storage + ?Sized>(storage: &mut S, name: &str) -> Result<Template> {
    let (name, path) = template_path(name)?;
    if storage.exists(&path)? {
        return Err(Error::FileExists(path));
    }
    storage.write(&path, DEFAULT_TEMPLATE)?;
    Ok(Template {
        name,
        path,
        text: DEFAULT_TEMPLATE.to_string(),
    })
}

/// Returns the vault path of a template to edit. Keeps a template that
/// exists, and creates a missing one with the starter text. The second
/// value is true if the call created the template.
pub fn edit_template<S: Storage + ?Sized>(storage: &mut S, name: &str) -> Result<(String, bool)> {
    match read_template(storage, name) {
        Ok(template) => Ok((template.path, false)),
        Err(Error::NoTemplate(_)) => Ok((create_template(storage, name)?.path, true)),
        Err(error) => Err(error),
    }
}

/// Checks that a template exists and still has the text `base`, which a
/// front end read before a person changed the template. Returns the name
/// of the template without `.md`, and its vault path.
fn check_template<S: Storage + ?Sized>(
    storage: &S,
    name: &str,
    base: &str,
) -> Result<(String, String)> {
    let (name, path) = template_path(name)?;
    if unchanged(storage, &path, base)? {
        Ok((name, path))
    } else {
        Err(Error::NoTemplate(name))
    }
}

/// Replaces the whole text of a template and returns the template. `base`
/// is the text of the file when the front end read it. Returns
/// [`Error::NoTemplate`] for a template that does not exist, and
/// [`Error::Changed`] if another program changed the file in the meantime.
/// Both write nothing.
pub fn save_template<S: Storage + ?Sized>(
    storage: &mut S,
    name: &str,
    base: &str,
    text: &str,
) -> Result<Template> {
    let (name, path) = check_template(storage, name, base)?;
    storage.write(&path, text)?;
    Ok(Template {
        name,
        path,
        text: text.to_string(),
    })
}

/// Deletes an existing template from `notes/templates/` and returns its
/// vault path. `base` is the text of the file when the front end read it,
/// as in [`save_template`].
pub fn remove_template<S: Storage + ?Sized>(
    storage: &mut S,
    name: &str,
    base: &str,
) -> Result<String> {
    let (_, path) = check_template(storage, name, base)?;
    storage.remove(&path)?;
    Ok(path)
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
    if folder == TEMPLATES_SUBDIR || strip_dir(folder, TEMPLATES_SUBDIR).is_some() {
        return Err(Error::Invalid(format!(
            "{TEMPLATES_DIR}/ holds templates, not notes. Use `cairn note template edit` to create a template."
        )));
    }
    let dir = match folder {
        "" => NOTES_DIR.to_string(),
        folder => join(NOTES_DIR, folder),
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
    Ok(format!("{FENCE}{LF}{}{LF}{FENCE}{LF}{LF}", yaml.trim_end()))
}

impl NoteIndex {
    /// Creates a note for a person, with an id from the creation time `at`,
    /// as [`NoteIndex::free_id`] gives it. With `template`, the note comes
    /// from that template of `notes/templates/`, as in
    /// [`NoteIndex::create_from_template`]. Without one, it gets the
    /// standard front matter, as in [`NoteIndex::create`]. Every front end
    /// creates a note with this function.
    pub fn add<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        new: &NewNote<'_>,
        template: Option<&str>,
        at: LocalTime,
    ) -> Result<Note> {
        let id = self.free_id(at)?;
        match template {
            Some(name) => self.create_from_template(storage, &id, new, name, at),
            None => self.create(storage, &id, new),
        }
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
            .find(|id| !self.has_id(id))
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
        if title.is_empty() || !is_one_line(title) {
            return Err(Error::Invalid("a note title is one line of text".into()));
        }
        if !is_note_id(id) {
            return Err(Error::Invalid(format!("{id:?} is not a valid note id")));
        }
        if self.has_id(id) {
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
            tags: new.tags.iter().copied().filter_map(clean_tag).collect(),
        })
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
        let Template {
            name: template_name,
            text: source,
            ..
        } = read_template(storage, template)?;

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

        // The parser of the notes says if the rendered text starts with
        // front matter, so a new note has front matter exactly when Cairn
        // reads front matter from it.
        let text = if let Some(yaml) = scan(&rendered).front_matter {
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
            let body = rendered.trim_start_matches(LINE_BREAKS);
            format!("{header}{body}")
        };
        storage.write(&new.path, &text)?;
        Ok(self.push(&new.path, &text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    use crate::storage::MemoryStorage;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn at(date: Date, hour: u32, minute: u32) -> LocalTime {
        LocalTime::new(date, hour, minute).unwrap()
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

    #[test]
    fn makes_ids_from_the_creation_time() {
        assert_eq!(note_id(at(d("2026-11-27"), 9, 5)), "202611270905");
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
    fn a_new_note_gets_a_free_id_with_or_without_a_template() {
        let mut storage =
            MemoryStorage::with_files(&[("notes/templates/meeting.md", "Agenda of {{title}}\n")]);
        let mut index = NoteIndex::load(&storage).unwrap();
        let time = at(d("2026-11-27"), 10, 30);
        let plain = index
            .add(&mut storage, &titled("First"), None, time)
            .unwrap();
        assert_eq!(plain.path, "notes/202611271030-first.md");
        // The minute is taken, so the second note gets the next one.
        let meeting = index
            .add(&mut storage, &titled("Second"), Some("meeting"), time)
            .unwrap();
        assert_eq!(meeting.path, "notes/202611271031-second.md");
        assert!(
            meeting.text.ends_with("Agenda of Second\n"),
            "{}",
            meeting.text
        );
        assert_eq!(
            index.add(&mut storage, &titled("Third"), Some("missing"), time),
            Err(Error::NoTemplate("missing".to_string()))
        );
        assert_eq!(index.notes().len(), 2);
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
        let files = template_files(&storage).unwrap();
        let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "notes/templates/meeting.md",
                "notes/templates/work/standup.md"
            ]
        );
        assert_eq!(files[1].name, "work/standup");
        // The note index does not read the templates in `notes/templates/`.
        let index = NoteIndex::load(&storage).unwrap();
        assert_eq!(index.notes().len(), 1);
        assert_eq!(index.notes()[0].path, "notes/a.md");
    }

    #[test]
    fn creates_reads_and_removes_templates() {
        let mut storage = MemoryStorage::new();
        let path = "notes/templates/work/meeting.md";
        let starter = Template {
            name: "work/meeting".to_string(),
            path: path.to_string(),
            text: DEFAULT_TEMPLATE.to_string(),
        };
        assert_eq!(
            create_template(&mut storage, "work/meeting"),
            Ok(starter.clone())
        );
        // A name can end in `.md`. The template keeps its name without it.
        assert_eq!(read_template(&storage, "work/meeting.md"), Ok(starter));
        // A second create of the same template fails and keeps the file.
        assert_eq!(
            create_template(&mut storage, "work/meeting.md"),
            Err(Error::FileExists(
                "notes/templates/work/meeting.md".to_string()
            ))
        );
        assert!(create_template(&mut storage, "../escape").is_err());
        assert!(create_template(&mut storage, ".hidden").is_err());

        // A save and a delete need the text that the front end read. With
        // another text, they change nothing.
        assert_eq!(
            save_template(&mut storage, "work/meeting", "old text", "# Mine\n"),
            Err(Error::Changed(path.to_string()))
        );
        assert_eq!(
            remove_template(&mut storage, "work/meeting", "old text"),
            Err(Error::Changed(path.to_string()))
        );
        let saved = save_template(&mut storage, "work/meeting", DEFAULT_TEMPLATE, "# Mine\n");
        assert_eq!(
            saved.map(|template| template.text),
            Ok("# Mine\n".to_string())
        );
        assert_eq!(storage.read(path).unwrap().as_deref(), Some("# Mine\n"));

        // A delete removes the file, and a second delete returns
        // `NoTemplate`. A save of a template that is gone does too.
        assert_eq!(
            remove_template(&mut storage, "work/meeting", "# Mine\n"),
            Ok(path.to_string())
        );
        let gone = Err(Error::NoTemplate("work/meeting".to_string()));
        assert_eq!(
            remove_template(&mut storage, "work/meeting", "# Mine\n"),
            gone
        );
        assert_eq!(
            save_template(&mut storage, "work/meeting", "# Mine\n", "text").map(|_| ()),
            gone.map(|_: String| ())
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
}
