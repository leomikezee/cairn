//! A [`TodoFile`] is one todo.txt file, an ordered list of lines.
//!
//! The order of lines belongs to the user. Only [`TodoFile::move_task`]
//! changes the position of an existing line. When a caller parses a file
//! and prints it, the file keeps every byte. That includes blank lines,
//! line endings, and a last line that has no line ending.

use std::fmt;

use crate::task::Task;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoFile {
    tasks: Vec<Task>,
    /// Lines end in `\r\n` instead of `\n`.
    crlf: bool,
    /// The last line has a line ending.
    final_newline: bool,
}

impl Default for TodoFile {
    fn default() -> Self {
        TodoFile::new()
    }
}

impl TodoFile {
    /// Creates an empty file. New lines in the file end in `\n`.
    pub fn new() -> TodoFile {
        TodoFile {
            tasks: Vec::new(),
            crlf: false,
            final_newline: true,
        }
    }

    pub fn parse(text: &str) -> TodoFile {
        if text.is_empty() {
            return TodoFile::new();
        }
        let final_newline = text.ends_with('\n');
        let content = if final_newline {
            &text[..text.len() - 1]
        } else {
            text
        };
        let lines: Vec<&str> = content.split('\n').collect();
        // The number of lines that have a line ending in the file.
        let terminated = if final_newline {
            lines.len()
        } else {
            lines.len() - 1
        };
        // Treat the file as CRLF only when every line ending is `\r\n`. In a
        // file with mixed line endings, each `\r` stays in the body of its
        // line. The file still prints back unchanged.
        let crlf = terminated > 0 && lines[..terminated].iter().all(|line| line.ends_with('\r'));
        let tasks = lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                if crlf && index < terminated {
                    Task::parse(&line[..line.len() - 1])
                } else {
                    Task::parse(line)
                }
            })
            .collect();
        TodoFile {
            tasks,
            crlf,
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
        let ending = if self.crlf { "\r\n" } else { "\n" };
        let last = self.tasks.len().saturating_sub(1);
        for (index, task) in self.tasks.iter().enumerate() {
            write!(f, "{task}")?;
            if index < last || self.final_newline {
                f.write_str(ending)?;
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
            "\r\n",
            "(A) 2026-11-27 Call Bob @phone\nx 2026-11-27 Done thing\n",
        ];
        for text in files {
            assert_eq!(TodoFile::parse(text).to_string(), text, "{text:?}");
        }
    }

    #[test]
    fn crlf_is_not_part_of_the_task() {
        let file = TodoFile::parse("one\r\ntwo\r\n");
        assert_eq!(file.len(), 2);
        assert_eq!(file.tasks()[0].body(), "one");
        assert_eq!(file.tasks()[1].body(), "two");
    }

    #[test]
    fn pushing_keeps_the_file_line_ending() {
        let mut file = TodoFile::parse("one\r\n");
        file.push(Task::parse("two"));
        assert_eq!(file.to_string(), "one\r\ntwo\r\n");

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
}
