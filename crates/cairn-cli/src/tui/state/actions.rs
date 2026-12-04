//! The actions on tasks: the input line and its questions, and the changes
//! that the interface writes to the todo files.

use cairn_core::Position;

use super::*;

impl App {
    /// Opens the input line for a question. The questions about a task need
    /// a selected task.
    pub fn ask(&mut self, prompt: Prompt) {
        let text = match prompt {
            Prompt::Add
            | Prompt::Tag
            | Prompt::Untag
            | Prompt::NewNote
            | Prompt::NewNoteFromTemplate
            | Prompt::NewTemplate => String::new(),
            Prompt::Filter => self.filter.clone(),
            // A person changes the line as it is in the file.
            Prompt::Edit => match self.current_task() {
                Some((kind, index)) => match self.vault.list(&kind).file().get(index) {
                    Some(task) => task.to_string(),
                    None => String::new(),
                },
                None => String::new(),
            },
        };
        let needs_task = matches!(prompt, Prompt::Edit | Prompt::Tag | Prompt::Untag);
        if needs_task && self.current_task().is_none() {
            self.message = NEEDS_TASK.to_string();
            return;
        }
        if prompt != Prompt::NewNoteFromTemplate {
            self.pending_template = None;
        }
        self.message.clear();
        self.mode = Mode::Input {
            prompt,
            input: Input::new(text),
        };
    }

    /// Returns the input line while it is open.
    pub fn input_mut(&mut self) -> Option<&mut Input> {
        match &mut self.mode {
            Mode::Input { input, .. } => Some(input),
            _ => None,
        }
    }

    /// Closes the input line or the question without an action.
    pub fn cancel(&mut self) {
        self.mode = Mode::Normal;
        self.pending_template = None;
        self.message.clear();
    }

    /// Closes the input line and does the action with its text. An empty
    /// line does nothing, except that an empty filter shows every row.
    #[cfg(test)]
    pub fn submit<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        self.submit_at(storage, 0, 0).map(|_| ())
    }

    /// Closes the input line and does the action with its text, using `hour`
    /// and `minute` for the id of a new note. Returns the vault path of the
    /// created note when the prompt created one.
    pub fn submit_at<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        hour: u32,
        minute: u32,
    ) -> CliResult<Option<String>> {
        let Mode::Input { prompt, input } = std::mem::replace(&mut self.mode, Mode::Normal) else {
            return Ok(None);
        };
        let template = self.pending_template.take();
        let text = input.value().trim().to_string();
        if prompt == Prompt::Filter {
            self.filter = text;
            self.refresh();
            return Ok(None);
        }
        if text.is_empty() {
            return Ok(None);
        }
        let today = self.today;
        match prompt {
            Prompt::Add => {
                let kind = ListKind::Inbox;
                self.change(storage, |vault| {
                    let index = vault.add(&kind, &text, Some(today), Position::Bottom)?;
                    Ok(format!("added {}", task_ref(&kind, index)))
                })?;
            }
            Prompt::Edit => {
                let Some((kind, index)) = self.current_task() else {
                    return Ok(None);
                };
                self.change(storage, |vault| {
                    vault.replace(&kind, index, &text)?;
                    Ok(format!("edited {}", task_ref(&kind, index)))
                })?;
            }
            Prompt::Tag | Prompt::Untag => {
                let Some((kind, index)) = self.current_task() else {
                    return Ok(None);
                };
                let word: fn(&mut Task, &str) -> cairn_core::Result<()> = if prompt == Prompt::Tag {
                    Task::apply_word
                } else {
                    Task::strip_word
                };
                self.change(storage, |vault| {
                    vault.edit(&kind, index, |task| {
                        text.split_whitespace()
                            .try_for_each(|item| word(task, item))
                    })?;
                    Ok(format!("changed {}", task_ref(&kind, index)))
                })?;
            }
            Prompt::NewNote => {
                let path = self.create_note(storage, &text, None, hour, minute)?;
                return Ok(Some(path));
            }
            Prompt::NewNoteFromTemplate => {
                let path = self.create_note(storage, &text, template.as_deref(), hour, minute)?;
                return Ok(Some(path));
            }
            Prompt::NewTemplate => {
                let path = self.create_template(storage, &text)?;
                return Ok(Some(path));
            }
            Prompt::Filter => {}
        }
        Ok(None)
    }

    /// Removes the filter. Returns false if no filter was set.
    pub fn clear_filter(&mut self) -> bool {
        if self.filter.is_empty() {
            return false;
        }
        self.filter.clear();
        self.message.clear();
        self.refresh();
        true
    }

    /// Goes back one level, for Esc. The levels, from the first:
    ///
    /// 1. The filter goes away.
    /// 2. The focus goes back to the list from another pane.
    /// 3. The Notes tab goes to the folder above.
    ///
    /// Returns false if there is no level to go back from. Esc never quits,
    /// so that a person who presses it once too often to close something
    /// does not lose the interface.
    pub fn back(&mut self) -> bool {
        if self.clear_filter() {
            return true;
        }
        if self.focus != Focus::List {
            self.set_focus(Focus::List);
            return true;
        }
        if self.can_go_up() {
            self.go_up();
            return true;
        }
        false
    }

    /// Completes the selected task and writes the change.
    pub fn complete<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Some((kind, index)) = self.current_task() else {
            self.message = NEEDS_TASK.to_string();
            return Ok(());
        };
        let today = self.today;
        self.change(storage, |vault| {
            vault.complete(&kind, index, today)?;
            Ok(format!("completed {}", task_ref(&kind, index)))
        })?;
        Ok(())
    }

    /// Opens the selected completed task again and writes the change.
    pub fn reopen<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Some((kind, index)) = self.current_task() else {
            self.message = NEEDS_TASK.to_string();
            return Ok(());
        };
        self.change(storage, |vault| {
            vault.uncomplete(&kind, index)?;
            Ok(format!("reopened {}", task_ref(&kind, index)))
        })?;
        Ok(())
    }

    /// Asks for a yes or a no before the interface deletes the selected
    /// task.
    pub fn ask_delete(&mut self) {
        match self.current_task() {
            Some((kind, index)) => {
                self.message.clear();
                self.mode = Mode::ConfirmDelete(kind, index);
            }
            None => self.message = NEEDS_TASK.to_string(),
        }
    }

    /// Deletes the task that [`App::ask_delete`] asked about.
    pub fn confirm_delete<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Mode::ConfirmDelete(kind, index) = std::mem::replace(&mut self.mode, Mode::Normal)
        else {
            return Ok(());
        };
        self.change(storage, |vault| {
            let removed = vault.remove(&kind, index)?;
            Ok(format!("deleted  {}", removed.body().trim()))
        })?;
        Ok(())
    }

    /// Moves the selected task in its file to the place of the row above
    /// it, for -1, or of the row below it, for 1. The selection follows the
    /// task.
    pub fn move_task<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        delta: isize,
    ) -> CliResult<()> {
        let Some((kind, index)) = self.current_task() else {
            self.message = NEEDS_TASK.to_string();
            return Ok(());
        };
        // The details pane and these tabs do not show the tasks in the
        // order of the file, so a move by one row has no clear meaning.
        if self.focus == Focus::Detail {
            self.message = "move a task in the Inbox tab or the Next tab".to_string();
            return Ok(());
        }
        if matches!(self.tab, Tab::Agenda | Tab::Review) {
            self.message = "this tab is not in the order of the file".to_string();
            return Ok(());
        }
        let neighbor = self
            .selected()
            .checked_add_signed(delta)
            .and_then(|position| self.rows.get(position));
        let Some(Row {
            kind: RowKind::Task(other_kind, other),
            ..
        }) = neighbor
        else {
            // The task is at the end of the list, or the row next to it is
            // not a task.
            return Ok(());
        };
        let (other_kind, other) = (*other_kind, *other);
        if other_kind != kind {
            self.message =
                "the next row is in another list. Use m to move an inbox task.".to_string();
            return Ok(());
        }
        let moved = self.change(storage, |vault| {
            vault.reorder(&kind, index, other)?;
            Ok(format!("moved to {}", task_ref(&kind, other)))
        })?;
        if moved {
            self.select_task(&kind, other);
        }
        Ok(())
    }

    /// Returns the number of completed tasks in the inbox and in the todo
    /// list. The archive key moves these tasks.
    pub fn unarchived(&self) -> usize {
        [ListKind::Inbox, ListKind::Todo]
            .iter()
            .flat_map(|kind| self.vault.list(kind).file().tasks())
            .filter(|task| task.is_completed())
            .count()
    }

    /// Moves every completed task to the archive and writes the change.
    pub fn archive<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        self.change(storage, |vault| {
            let count = vault.archive();
            Ok(format!("archived {count} completed tasks"))
        })?;
        Ok(())
    }

    /// Moves the selected task from the inbox to the end of the todo list.
    pub fn move_to_todo<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Some((kind, index)) = self.current_task() else {
            self.message = NEEDS_TASK.to_string();
            return Ok(());
        };
        if kind != ListKind::Inbox {
            self.message = "only an inbox task moves to the todo list".to_string();
            return Ok(());
        }
        self.mode = Mode::MoveTo(kind, index);
        self.move_to_list(storage, ListKind::Todo)
    }

    /// Asks for the list that the selected task moves to.
    pub fn ask_move(&mut self) {
        match self.current_task() {
            Some((kind, index)) => {
                self.message.clear();
                self.mode = Mode::MoveTo(kind, index);
            }
            None => self.message = NEEDS_TASK.to_string(),
        }
    }

    /// Moves the task that [`App::ask_move`] asked about to the end of a
    /// list.
    pub fn move_to_list<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        to: ListKind,
    ) -> CliResult<()> {
        let Mode::MoveTo(kind, index) = std::mem::replace(&mut self.mode, Mode::Normal) else {
            return Ok(());
        };
        self.change(storage, |vault| {
            let placed = vault.move_to(&kind, index, &to, Position::Bottom)?;
            Ok(format!("moved to {}", task_ref(&to, placed)))
        })?;
        Ok(())
    }

    /// Applies a change to the lists and writes it. `edit` returns the
    /// message for the status line. Returns true if the change was written.
    ///
    /// The interface holds the lists in memory, and another program can
    /// change a file in the meantime. A write of the lists in memory would
    /// then remove the lines of the other program. [`Vault::save`] finds
    /// such a change and writes nothing. This function then reads the lists
    /// again.
    pub(super) fn change<S, F>(&mut self, storage: &mut S, edit: F) -> CliResult<bool>
    where
        S: Storage + ?Sized,
        F: FnOnce(&mut Vault) -> cairn_core::Result<String>,
    {
        // Keep the lists in memory as they are if the change fails.
        let mut changed = self.vault.clone();
        let result = edit(&mut changed).and_then(|message| {
            changed.save(storage)?;
            Ok(message)
        });
        match result {
            Ok(message) => {
                self.vault = changed;
                self.message = message;
                self.refresh();
                Ok(true)
            }
            Err(cairn_core::Error::Changed(_)) => {
                let on_disk = Vault::load(storage)?.with_rules(self.vault.rules().clone());
                let kept = self.kept_selection();
                self.vault = on_disk;
                self.refresh_after_reload(kept);
                self.show_error(CHANGED_ON_DISK.to_string());
                Ok(false)
            }
            Err(error) => {
                self.show_error(error.to_string());
                Ok(false)
            }
        }
    }

    /// Selects the row of a task, if the tab shows the task.
    pub(super) fn select_task(&mut self, kind: &ListKind, index: usize) {
        let wanted = RowKind::Task(*kind, index);
        if let Some(position) = self.rows.iter().position(|row| row.kind == wanted) {
            self.select_list(position);
        }
    }
}
