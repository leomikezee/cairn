//! The layout that a person changes with the mouse: the lines between the
//! panes, the drag of such a line, the drag of a scrollbar, and the drag
//! that moves a task to another row.

use super::*;

impl App {
    /// Returns the places of the lines between the panes.
    pub fn splits(&self) -> Splits {
        self.splits
    }

    /// Returns the thing that the mouse drags.
    pub fn drag(&self) -> Option<Drag> {
        self.drag
    }

    /// Starts the drag of a line between two panes or of a scrollbar, or
    /// ends the drag when the mouse button goes up.
    pub fn set_drag(&mut self, drag: Option<Drag>) {
        self.drag = drag;
    }

    /// Returns true if the list has the focus and its tasks are in the
    /// order of their file, so that a person can move a task to another
    /// row. Only the Inbox tab and the Next tab are in that order.
    pub fn in_file_order(&self) -> bool {
        self.focus == Focus::List && matches!(self.tab, Tab::Inbox | Tab::Next)
    }

    /// Returns the list of the task of a row. Returns `None` for a row
    /// that is not a task.
    pub(super) fn list_of_row(&self, index: usize) -> Option<ListKind> {
        match self.rows.get(index)?.kind {
            RowKind::Task(kind, _) => Some(kind),
            _ => None,
        }
    }

    /// Starts the drag of the task of a row, when the mouse button goes
    /// down on it. A drag starts only in a tab that shows the tasks in the
    /// order of their file.
    pub fn start_row_drag(&mut self, index: usize) {
        if self.in_file_order() && self.list_of_row(index).is_some() {
            self.drag = Some(Drag::Row {
                from: index,
                over: index,
            });
        } else if self.row_drag().is_some() {
            self.drag = None;
        }
    }

    /// Moves the drag of a task to the row under the mouse. A task moves
    /// only in its own list, so a row of another list is not a place for
    /// it.
    pub fn drag_row_to(&mut self, index: usize) {
        let Some((from, _)) = self.row_drag() else {
            return;
        };
        if self.list_of_row(from).is_some() && self.list_of_row(from) == self.list_of_row(index) {
            self.drag = Some(Drag::Row { from, over: index });
        }
    }

    /// Returns the drag of a task: the row where it started, and the row
    /// under the mouse.
    pub fn row_drag(&self) -> Option<(usize, usize)> {
        match self.drag {
            Some(Drag::Row { from, over }) => Some((from, over)),
            _ => None,
        }
    }

    /// Ends the drag of a task, when the mouse button goes up. Returns the
    /// row where the drag started and the row where it ended, if the task
    /// goes to another row.
    pub fn end_row_drag(&mut self) -> Option<(usize, usize)> {
        let ended = self.row_drag()?;
        self.drag = None;
        Some(ended).filter(|(from, to)| from != to)
    }

    /// Moves the task of one row to the place of another row of the same
    /// list, and writes the change. The selection follows the task.
    pub fn move_row<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        from: usize,
        to: usize,
    ) -> CliResult<()> {
        let (Some(RowKind::Task(kind, index)), Some(RowKind::Task(other_kind, other))) = (
            self.rows.get(from).map(|row| row.kind.clone()),
            self.rows.get(to).map(|row| row.kind.clone()),
        ) else {
            return Ok(());
        };
        if kind != other_kind || !self.in_file_order() {
            return Ok(());
        }
        self.reorder(storage, kind, index, other)
    }

    /// Moves a task of a list to the line of another task of the list, and
    /// writes the change. The selection follows the task.
    pub(super) fn reorder<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        kind: ListKind,
        index: usize,
        other: usize,
    ) -> CliResult<()> {
        let moved = self.change(storage, |vault| {
            vault.reorder(TaskRef::new(kind, index), other)?;
            Ok(format!("moved to {}", task_ref(kind, other)))
        })?;
        if moved {
            self.select_kind(&RowKind::Task(kind, other));
        }
        Ok(())
    }

    /// Moves a line between two panes to a place, in thousandths of the
    /// width of the screen from its left side. The line stops where a pane
    /// would get narrower than the smallest width.
    pub fn move_divider(&mut self, divider: Divider, place: u16) {
        let (low, high) = (Splits::MIN_PANE, Splits::WHOLE - Splits::MIN_PANE);
        let browser = self.browser();
        let grid = self.grid_day().is_some();
        let splits = &mut self.splits;
        match divider {
            Divider::Parent => {
                splits.parent = place.clamp(low, splits.folder - Splits::MIN_PANE);
            }
            Divider::Detail if browser => {
                splits.folder = place.clamp(splits.parent + Splits::MIN_PANE, high);
            }
            Divider::Detail if grid => {
                splits.grid = place.clamp(low, high);
            }
            Divider::Detail => splits.list = place.clamp(low, high),
        }
    }
}
