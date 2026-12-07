//! All the notes of a vault and the wikilinks between them.
//!
//! A [`NoteIndex`] reads every note one time and keeps the notes in memory.
//! It finds the note of a wikilink, the notes that link to a note, the
//! journal note of a day, and the things that belong to a note.
//! `specs/note-format.md` specifies how a wikilink finds its note.
//!
//! [`crate::note`] exports the public items of this module, so a caller
//! writes `cairn_core::note::NoteIndex`. [`crate::template`] has the
//! functions of the index that create a note.

use std::collections::{BTreeSet, HashMap};

use crate::date::Date;
use crate::error::Result;
use crate::note::{HEADING_MARK, JOURNAL_DIR, NOTE_DIRS, NOTE_EXTENSION, Note, is_note_path};
use crate::query::has_every_word;
use crate::storage::{Storage, join, walk};
use crate::task::Task;
use crate::todo_file::LF;
use crate::vault::{Entry, ListKind, Vault};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link<'a> {
    /// The link names this note.
    To(&'a Note),
    /// No note has the text of the link. The value is that text.
    Broken(&'a str),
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
        let mut notes = Vec::new();
        for dir in NOTE_DIRS {
            for path in walk(storage, dir)? {
                if !is_note_path(&path) {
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

    fn from_notes(notes: Vec<Note>) -> NoteIndex {
        let lookup = Lookup::new(&notes);
        NoteIndex { notes, lookup }
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Returns true if a note has this id.
    pub(crate) fn has_id(&self, id: &str) -> bool {
        self.lookup.ids.contains_key(id)
    }

    /// Returns the position of a note in the index, by its vault path.
    /// Each note has its own path, so the position names one note.
    fn position(&self, note: &Note) -> Option<usize> {
        self.notes.iter().position(|other| other.path == note.path)
    }

    /// Returns the position of the note that a wikilink or a note tag
    /// refers to, as [`NoteIndex::resolve`] finds it.
    fn resolve_index(&self, target: &str) -> Option<usize> {
        self.lookup.resolve(target)
    }

    /// Returns the journal note of a day, with its position in the index.
    /// Returns `None` if the day has no journal note.
    pub fn journal_of(&self, day: Date) -> Option<(usize, &Note)> {
        self.notes
            .iter()
            .enumerate()
            .find(|(_, note)| note.journal_date() == Some(day))
    }

    /// Adds the note at `path` with the text `text` to the index, and
    /// returns it.
    pub(crate) fn push(&mut self, path: &str, text: &str) -> Note {
        let note = Note::parse(path, text);
        self.lookup.add(self.notes.len(), &note);
        self.notes.push(note.clone());
        note
    }

    /// Returns the journal note of a day, the note `journal/YYYY-MM-DD.md`.
    /// If the day has no journal note, creates the file with one heading,
    /// the date, and adds the note to the index. A journal note that exists
    /// stays as it is.
    pub fn journal<S: Storage + ?Sized>(&mut self, storage: &mut S, day: Date) -> Result<Note> {
        if let Some((_, note)) = self.journal_of(day) {
            return Ok(note.clone());
        }
        let path = join(JOURNAL_DIR, &format!("{day}{NOTE_EXTENSION}"));
        // Another program can create the file after the index read the
        // vault. Then the file is not in the index, and it must not change.
        let text = match storage.read(&path)? {
            Some(text) => text,
            None => {
                let text = format!("{HEADING_MARK} {day}{LF}");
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
        self.resolve_index(target).map(|index| &self.notes[index])
    }

    /// Returns the notes that link to `note`, in index order.
    pub fn backlinks(&self, note: &Note) -> Vec<&Note> {
        let Some(own) = self.position(note) else {
            return Vec::new();
        };
        let links_here = |other: &Note| {
            let mut targets = other.links.iter().map(|link| self.resolve_index(link));
            targets.any(|target| target == Some(own))
        };
        self.notes
            .iter()
            .enumerate()
            .filter(|(index, other)| *index != own && links_here(other))
            .map(|(_, other)| other)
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
        let referred: Vec<usize> = vault
            .open_in_project(name)
            .iter()
            .filter_map(|entry| entry.task.note_id())
            .filter_map(|id| self.resolve_index(id))
            .collect();
        self.notes
            .iter()
            .enumerate()
            .filter(|(index, note)| note.has_tag(name) || referred.contains(index))
            .map(|(_, note)| note)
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

        let own = self.position(note);
        let refers = |task: &Task| {
            let target = task.note_id().and_then(|id| self.resolve_index(id));
            target.is_some() && target == own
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

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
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
