//! The Notes tab: the folders, the preview of a note, and the things that
//! belong to a note.

use cairn_core::browse::Folder;
use cairn_core::date::LocalTime;
use cairn_core::note::{NOTES_DIR, TEMPLATES_DIR, create_folder, edit_template, list_templates};
use cairn_core::storage::{SEPARATOR, join, strip_dir};
use cairn_core::{Link, NewNote};

use super::*;

/// The character before a tag of a note in the details pane.
const NOTE_TAG_MARK: char = '#';
/// The character between two lines of a text.
const LINE_BREAK: &str = "\n";
/// The text before a line that is below a title in the details pane.
const DETAIL_INDENT: &str = "  ";

impl App {
    /// Returns the vault path of the journal note of a day, and creates the
    /// note if the day has none. The day is the day of a dated view of the
    /// Agenda tab. In the schedule and in the other tabs, the day is today.
    pub fn journal_note<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<String> {
        let dated = self.agenda_view().is_some_and(AgendaView::is_dated);
        let day = if dated { self.day } else { self.today };
        let path = self.notes.journal(storage, day)?.path;
        // A new journal note is in the details of its day. After the editor,
        // the caller reads the vault again, and that read builds the list.
        self.detail_rows = self.build_detail_rows();
        self.parent_rows = self.build_parent_rows();
        Ok(path)
    }

    /// Opens the template picker with the templates in `notes/templates/`.
    /// Shows a message if no template exists.
    pub fn open_template_picker<S: Storage + ?Sized>(&mut self, storage: &S) -> CliResult<()> {
        let templates = list_templates(storage)?;
        if templates.is_empty() {
            self.message = format!("no templates in {TEMPLATES_DIR}/");
            return Ok(());
        }
        self.message.clear();
        self.mode = Mode::PickTemplate {
            templates,
            selected: 0,
        };
        Ok(())
    }

    /// Moves the selection in the template picker.
    pub fn move_template(&mut self, delta: isize) {
        let Mode::PickTemplate {
            templates,
            selected,
        } = &mut self.mode
        else {
            return;
        };
        if templates.is_empty() {
            return;
        }
        *selected = selected
            .saturating_add_signed(delta)
            .min(templates.len() - 1);
    }

    /// Confirms the selected template and opens the title prompt for the new
    /// note.
    pub fn choose_template(&mut self) {
        let Mode::PickTemplate {
            templates,
            selected,
        } = std::mem::replace(&mut self.mode, Mode::Normal)
        else {
            return;
        };
        if let Some(name) = templates.get(selected).cloned() {
            self.ask_with(Prompt::NewNoteFromTemplate, Some(name));
        }
    }

    /// Returns the folder below `notes/` for a new note. When the Notes tab
    /// shows a subfolder of `notes/`, the new note goes there. Elsewhere, it
    /// goes in `notes/`.
    fn target_note_folder(&self) -> String {
        if self.tab != Tab::Notes {
            return String::new();
        }
        strip_dir(&self.folder, NOTES_DIR)
            .unwrap_or_default()
            .to_string()
    }

    /// Returns the vault path of the folder of a new note or a new folder,
    /// such as `notes/projects`.
    pub(super) fn target_note_dir(&self) -> String {
        match self.target_note_folder().as_str() {
            "" => NOTES_DIR.to_string(),
            folder => join(NOTES_DIR, folder),
        }
    }

    /// Creates a folder in the folder of a new note, with the folders above
    /// it, and opens it in the Notes tab. `name` can have folders in it,
    /// such as `projects/kitchen`.
    pub(super) fn create_folder<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        name: &str,
    ) -> CliResult<()> {
        let below = self.target_note_folder();
        // A folder directly in `notes/` has no folder below `notes/` above
        // it, and `join` then gives the name alone.
        let folder = join(&below, name.trim_matches(SEPARATOR));
        let path = create_folder(storage, &folder)?;
        // The new folder and the folders above it are on disk now.
        let mut above = Some(path.as_str());
        while let Some(dir) = above {
            if !self.folders.iter().any(|known| known == dir) {
                self.folders.push(dir.to_string());
            }
            above = browse::parent(dir);
        }
        self.folders.sort();
        // The filter shows one list of notes and no folders, so it goes.
        self.filter.clear();
        self.folder = path.clone();
        self.set_tab(Tab::Notes);
        self.message = format!("created {path}");
        Ok(())
    }

    /// Creates a note, plain or from a Handlebars template, builds the rows
    /// again, and returns the vault path of the note.
    pub(super) fn create_note<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        title: &str,
        template: Option<&str>,
        at: LocalTime,
    ) -> CliResult<String> {
        let folder = self.target_note_folder();
        let new = NewNote {
            title,
            kind: None,
            tags: &[],
            folder: &folder,
        };
        let note = self.notes.add(storage, &new, template, at)?;
        self.message = format!("created {}", note.path);
        self.refresh();
        Ok(note.path)
    }

    /// Returns the vault path of a template in `notes/templates/` to open
    /// in the editor. Creates the template if it does not exist, as
    /// `cairn note template edit` does.
    pub(super) fn edit_template<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        name: &str,
    ) -> CliResult<String> {
        let (path, created) = edit_template(storage, name)?;
        self.message = if created {
            format!("created {path}")
        } else {
            format!("opened {path}")
        };
        Ok(path)
    }

    /// Returns the vault path of the selected note, in the pane that has
    /// the focus. Returns `None` if the selected row is not a note.
    pub fn current_note_path(&self) -> Option<String> {
        match self.current()?.kind {
            RowKind::Note(index) => self.notes.notes().get(index).map(|note| note.path.clone()),
            _ => None,
        }
    }

    /// Returns true if the Notes tab shows the folders, in three columns.
    /// With a filter, the tab shows one list of the notes that match.
    pub fn browser(&self) -> bool {
        self.tab == Tab::Notes && self.filter.is_empty()
    }

    /// Returns the folder that the Notes tab shows, as a path from the
    /// vault folder.
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Opens the selected folder. Does nothing on a row that is not a
    /// folder.
    pub fn open_selected(&mut self) {
        if let Some(RowKind::Folder(path)) = self.list_row().map(|row| row.kind.clone()) {
            self.open_folder(path);
        }
    }

    /// Shows a folder in the list of the Notes tab, with its first row
    /// selected. The list has the focus after it.
    pub(super) fn open_folder(&mut self, path: String) {
        self.focus = Focus::List;
        self.folder = path;
        self.selected[self.tab.index()] = 0;
        self.message.clear();
        self.refresh();
    }

    /// Returns true if the folder that the Notes tab shows has a folder
    /// above it. The first column shows that folder.
    pub fn has_folder_above(&self) -> bool {
        self.browser() && browse::parent(&self.folder).is_some()
    }

    /// Returns true if [`App::go_up`] goes to another folder.
    pub fn can_go_up(&self) -> bool {
        self.has_folder_above() || (self.browser() && self.folder != browse::HOME)
    }

    /// Goes to the folder above the folder that the Notes tab shows, and
    /// selects the folder that it comes from. Does nothing in `notes/`,
    /// which is the top of the tab.
    ///
    /// A person can be in `journal/`, after a link to a journal note. That
    /// folder has no folder above it in the tab, so the way out goes to
    /// `notes/`.
    pub fn go_up(&mut self) {
        if !self.can_go_up() {
            return;
        }
        let above = browse::parent(&self.folder)
            .unwrap_or(browse::HOME)
            .to_string();
        let from = RowKind::Folder(std::mem::replace(&mut self.folder, above));
        self.message.clear();
        self.refresh();
        self.select_kind(&from);
    }

    /// Returns the rows of the folder above the folder that the Notes tab
    /// shows, for the first column. The value is empty in `notes/`, which
    /// has no folder above it in the tab.
    pub fn parent_rows(&self) -> &[Row] {
        &self.parent_rows
    }

    /// Builds the rows of the first column, see [`App::parent_rows`].
    pub(super) fn build_parent_rows(&self) -> Vec<Row> {
        if !self.browser() {
            return Vec::new();
        }
        match browse::parent(&self.folder) {
            Some(above) => self.folder_rows(above),
            None => Vec::new(),
        }
    }

    /// Returns the position of the shown folder in [`App::parent_rows`].
    pub fn parent_selected(&self) -> Option<usize> {
        let shown = RowKind::Folder(self.folder.clone());
        self.parent_rows.iter().position(|row| row.kind == shown)
    }

    /// Returns one row for each folder and each note of a folder.
    pub(super) fn folder_rows(&self, folder: &str) -> Vec<Row> {
        browse::items(self.notes.notes(), folder, &self.folders)
            .iter()
            .map(|item| self.item_row(item))
            .collect()
    }

    pub(super) fn item_row(&self, item: &Item) -> Row {
        match item {
            Item::Folder(Folder { name, path, notes }) => Row {
                text: format!("{name}{SEPARATOR}  ({notes})"),
                kind: RowKind::Folder(path.clone()),
                lead: 0,
            },
            Item::Note(index) => {
                let text = match self.notes.notes().get(*index) {
                    Some(note) => note_text(note),
                    None => String::new(),
                };
                Row {
                    text,
                    kind: RowKind::Note(*index),
                    lead: 0,
                }
            }
        }
    }

    /// Returns the rows of the details of a folder: its path and its
    /// contents.
    pub(super) fn folder_detail(&self, path: &str) -> Vec<Row> {
        let mut rows = vec![title(format!("{path}{SEPARATOR}")), heading(String::new())];
        rows.extend(self.folder_rows(path));
        rows
    }

    /// Returns the lines of the preview of a note, while the list shows a
    /// note: its title, its type, its tags, and its text. Returns `None`
    /// for another row. The preview is text to read. The details pane
    /// below it has the things that belong to the note.
    #[cfg(test)]
    pub fn preview(&self) -> Option<Vec<String>> {
        let mut lines = self.preview_header()?;
        lines.push(String::new());
        lines.extend(self.preview_body()?.lines().map(str::to_string));
        Some(lines)
    }

    /// Returns the note of the preview. It is the note that the selected
    /// row of the list shows. Returns `None` for another row and in a grid
    /// of days.
    pub fn preview_note(&self) -> Option<&Note> {
        if self.grid_day().is_some() {
            return None;
        }
        let RowKind::Note(index) = self.list_row()?.kind else {
            return None;
        };
        self.notes.notes().get(index)
    }

    /// Returns the text of the note of the preview, in Markdown, without
    /// its front matter.
    pub fn preview_body(&self) -> Option<String> {
        let note = self.preview_note()?;
        let lines: Vec<&str> = note.body_lines().collect();
        Some(lines.join(LINE_BREAK))
    }

    /// Returns the lines above the text in the preview of a note: its
    /// title, its type, and its tags.
    pub fn preview_header(&self) -> Option<Vec<String>> {
        let note = self.preview_note()?;
        let mut lines = vec![note.title.clone()];
        if let Some(kind) = &note.kind {
            lines.push(format!("type  {kind}"));
        }
        if !note.tags.is_empty() {
            let tags: Vec<String> = note
                .tags
                .iter()
                .map(|tag| format!("{NOTE_TAG_MARK}{tag}"))
                .collect();
            lines.push(tags.join(" "));
        }
        Some(lines)
    }

    /// Returns the rows of the things that belong to a note: the notes that
    /// it links to, the notes that link to it, its projects, and its tasks.
    /// A person can select each of them, except a broken link, to go to it
    /// or to work on it.
    ///
    /// - A task belongs to a note if the task is open and refers to the
    ///   note with its note tag.
    /// - A project belongs to a note if the note has a tag with the name of
    ///   the project, or if one of those tasks is in the project.
    pub(super) fn note_detail(&self, note: &Note) -> Vec<Row> {
        let related = self.notes.related(&self.vault, note);
        let note_line = |other: &Note| Row {
            text: format!("{DETAIL_INDENT}{}", other.title),
            kind: self.note_row(other).kind,
            lead: 0,
        };
        let mut rows = Vec::new();
        if !related.links.is_empty() {
            rows.push(title(format!("Links to ({})", related.links.len())));
            rows.extend(related.links.iter().map(|link| match link {
                Link::To(target) => note_line(target),
                Link::Broken(text) => indented(heading(format!("{text} (no such note)"))),
            }));
        }
        if !related.backlinks.is_empty() {
            let count = related.backlinks.len();
            rows.push(title(format!("Linked from ({count})")));
            rows.extend(related.backlinks.iter().map(|other| note_line(other)));
        }
        if !related.projects.is_empty() {
            rows.push(title(format!("Projects ({})", related.projects.len())));
            for name in &related.projects {
                rows.push(Row {
                    text: format!("{DETAIL_INDENT}{PROJECT_PREFIX}{name}"),
                    kind: RowKind::Project(name.to_string()),
                    lead: 0,
                });
            }
        }
        if !related.tasks.is_empty() {
            rows.push(title(format!("Tasks ({})", related.tasks.len())));
            rows.extend(task_rows(&related.tasks).into_iter().map(indented));
        }
        if rows.is_empty() {
            rows.push(heading(NOTHING_RELATED.to_string()));
        }
        rows
    }
}
