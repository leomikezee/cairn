//! A [`TodoFile`] is one todo.txt file, an ordered list of lines.
//!
//! The order of lines belongs to the user. Only [`TodoFile::move_task`]
//! changes the order of the existing lines. When a caller parses a file
//! and prints it, the file keeps every byte. That includes blank lines and
//! a last line that has no line ending.
//!
//! A line ends with `\n`. Cairn does not treat `\r\n` as a line ending: a
//! `\r` before the `\n` is part of the line.

use std::fmt;

use crate::task::Task;

/// The line ending of every file that Cairn writes.
pub const LF: &str = "\n";
/// The character that ends a line.
const LINE_FEED: char = '\n';
/// The characters that a task, a title, and the task of a timer never
/// contain. A carriage return is not a line ending, but a new text cannot
/// contain one either.
pub(crate) const LINE_BREAKS: [char; 2] = [LINE_FEED, '\r'];

/// Returns true if a text has no line break, so that it fits on one line of
/// a file.
pub(crate) fn is_one_line(text: &str) -> bool {
    !text.contains(LINE_BREAKS)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TodoFile {
    tasks: Vec<Task>,
    /// True if the last line has a line ending. An empty file has no lines,
    /// so the value does not matter until [`TodoFile::push`] sets it.
    final_newline: bool,
}

impl TodoFile {
    pub fn parse(text: &str) -> TodoFile {
        let tasks = text
            .split_inclusive(LINE_FEED)
            .map(|line| Task::parse(line.strip_suffix(LINE_FEED).unwrap_or(line)))
            .collect();
        let final_newline = text.ends_with(LINE_FEED);
        TodoFile {
            tasks,
            final_newline,
        }
    }

    /// Returns every line in file order. The result includes blank lines.
    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Task> {
        self.tasks.get(index)
    }

    /// Returns a line to change.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut Task> {
        self.tasks.get_mut(index)
    }

    /// Adds a line at the end.
    pub fn push(&mut self, task: Task) {
        // If the last line had no line ending, give it one. Otherwise the
        // new line would join the last line.
        self.final_newline = true;
        self.tasks.push(task);
    }

    /// Adds a line before `index`. If `index` is past the end, adds the line
    /// at the end.
    pub fn insert(&mut self, index: usize, task: Task) {
        if index >= self.tasks.len() {
            self.push(task);
        } else {
            self.tasks.insert(index, task);
        }
    }

    /// Removes a line and returns it. Returns `None` if no line has this
    /// index.
    pub fn remove(&mut self, index: usize) -> Option<Task> {
        if index < self.tasks.len() {
            Some(self.tasks.remove(index))
        } else {
            None
        }
    }

    /// Removes every completed task and returns the tasks in file order.
    /// The other lines keep their order.
    pub fn take_completed(&mut self) -> Vec<Task> {
        let mut taken = Vec::new();
        let mut index = 0;
        while index < self.tasks.len() {
            if self.tasks[index].is_completed() {
                taken.push(self.tasks.remove(index));
            } else {
                index += 1;
            }
        }
        taken
    }

    /// Moves the line at index `from` to index `to`. If either index is out
    /// of range, changes nothing and returns false.
    pub fn move_task(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tasks.len() || to >= self.tasks.len() {
            return false;
        }
        let task = self.tasks.remove(from);
        self.tasks.insert(to, task);
        true
    }
}

impl fmt::Display for TodoFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let last = self.tasks.len().saturating_sub(1);
        for (index, task) in self.tasks.iter().enumerate() {
            write!(f, "{task}")?;
            if index < last || self.final_newline {
                f.write_str(LF)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_prints_back_unchanged() {
        let files = [
            "",
            "\n",
            "\n\n",
            "one",
            "one\n",
            "one\ntwo",
            "one\n\n  \ntwo\n",
            "one\r\ntwo\r\n",
            "one\r\ntwo",
            "one\r\ntwo\nthree\n",
            "one\ntwo\r\nthree",
            "one\r",
            "one\rtwo\n",
            "\r\n",
            "(A) 2026-11-27 Call Bob @phone\nx 2026-11-27 Done thing\n",
        ];
        for text in files {
            assert_eq!(TodoFile::parse(text).to_string(), text, "{text:?}");
        }
    }

    #[test]
    fn a_carriage_return_is_part_of_the_line() {
        let file = TodoFile::parse("one\r\ntwo\r\n");
        assert_eq!(file.len(), 2);
        assert_eq!(file.tasks()[0].body(), "one\r");
        assert_eq!(file.tasks()[1].body(), "two\r");
    }

    #[test]
    fn a_new_line_ends_in_lf() {
        let mut file = TodoFile::parse("one\r\n");
        file.push(Task::parse("two"));
        assert_eq!(file.to_string(), "one\r\ntwo\n");

        let mut empty = TodoFile::parse("");
        empty.push(Task::parse("one"));
        assert_eq!(empty.to_string(), "one\n");
    }

    #[test]
    fn pushing_after_an_unterminated_last_line_adds_the_line_break() {
        let mut file = TodoFile::parse("one");
        file.push(Task::parse("two"));
        assert_eq!(file.to_string(), "one\ntwo\n");
    }

    #[test]
    fn inserts_removes_and_moves_without_touching_other_lines() {
        let mut file = TodoFile::parse("a\nb\nc\n");
        file.insert(0, Task::parse("top"));
        assert_eq!(file.to_string(), "top\na\nb\nc\n");
        file.insert(99, Task::parse("end"));
        assert_eq!(file.to_string(), "top\na\nb\nc\nend\n");

        assert!(file.move_task(4, 1));
        assert_eq!(file.to_string(), "top\nend\na\nb\nc\n");
        assert!(file.move_task(0, 4));
        assert_eq!(file.to_string(), "end\na\nb\nc\ntop\n");
        assert!(!file.move_task(0, 5));
        assert!(!file.move_task(5, 0));

        assert_eq!(
            file.remove(1).map(|task| task.to_string()),
            Some("a".to_string())
        );
        assert_eq!(file.remove(9), None);
        assert_eq!(file.to_string(), "end\nb\nc\ntop\n");
    }

    #[test]
    fn taking_the_completed_tasks_keeps_the_other_lines() {
        let mut file = TodoFile::parse("x one\ntwo\n\nx 2026-11-27 three\nfour\n");
        let taken: Vec<String> = file
            .take_completed()
            .iter()
            .map(|task| task.to_string())
            .collect();
        assert_eq!(taken, vec!["x one", "x 2026-11-27 three"]);
        assert_eq!(file.to_string(), "two\n\nfour\n");
        assert!(file.take_completed().is_empty());
    }

    #[test]
    fn a_text_with_a_line_break_is_not_one_line() {
        assert!(is_one_line("Call Bob"));
        assert!(!is_one_line("one\ntwo"));
        assert!(!is_one_line("one\r"));
    }
}
