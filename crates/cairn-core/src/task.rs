//! One line of a todo.txt file.
//!
//! [`Task::parse`] never fails and never loses text.
//! `Task::parse(line).to_string()` is always equal to `line`.
//!
//! The parser extracts only the parts at the start of the line that the
//! todo.txt format defines: the completion marker, the priority, and the
//! dates. All the text after those parts is the body. The parser keeps the
//! body unchanged. The accessors read projects, contexts, and `key:value`
//! tags from the body on each call.

use std::fmt;

use crate::date::Date;
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    completed: bool,
    completion_date: Option<Date>,
    priority: Option<char>,
    creation_date: Option<Date>,
    body: String,
}

impl Task {
    /// Parses one line. The line must not contain a line break. For text
    /// that a person typed, use [`Task::new`].
    pub fn parse(line: &str) -> Task {
        let mut task = Task {
            completed: false,
            completion_date: None,
            priority: None,
            creation_date: None,
            body: String::new(),
        };
        let mut rest = line;
        if let Some(after) = rest.strip_prefix("x ") {
            task.completed = true;
            rest = after;
            if let Some((date, after)) = take_date(rest) {
                task.completion_date = Some(date);
                rest = after;
                if let Some((date, after)) = take_date(rest) {
                    task.creation_date = Some(date);
                    rest = after;
                }
            }
        } else {
            if let Some((priority, after)) = take_priority(rest) {
                task.priority = Some(priority);
                rest = after;
            }
            if let Some((date, after)) = take_date(rest) {
                task.creation_date = Some(date);
                rest = after;
            }
        }
        task.body.push_str(rest);
        task
    }

    /// Parses text that a person typed. Returns an error if the text
    /// contains a line break, because a task is exactly one line.
    pub fn new(text: &str) -> Result<Task> {
        if text.contains('\n') || text.contains('\r') {
            return Err(Error::Invalid("a task must be a single line".into()));
        }
        Ok(Task::parse(text))
    }

    pub fn is_completed(&self) -> bool {
        self.completed
    }

    pub fn completion_date(&self) -> Option<Date> {
        self.completion_date
    }

    pub fn creation_date(&self) -> Option<Date> {
        self.creation_date
    }

    /// Returns the body. The body is the text after the completion marker,
    /// the priority, and the dates. The body includes the projects, the contexts, and the
    /// tags.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Returns true if the line is empty or contains only whitespace. A
    /// blank line stays in the file but is not a task.
    pub fn is_blank(&self) -> bool {
        !self.completed
            && self.priority.is_none()
            && self.creation_date.is_none()
            && self.body.trim().is_empty()
    }

    /// Returns the priority letter. For a completed task, returns the
    /// priority from the `pri:` tag.
    pub fn priority(&self) -> Option<char> {
        if self.completed {
            let value = self.tag("pri")?;
            let mut chars = value.chars();
            match (chars.next(), chars.next()) {
                (Some(letter), None) if letter.is_ascii_uppercase() => Some(letter),
                _ => None,
            }
        } else {
            self.priority
        }
    }

    /// Sets or clears the priority. The priority must be a letter from `A`
    /// to `Z`.
    pub fn set_priority(&mut self, priority: Option<char>) -> Result<()> {
        if let Some(letter) = priority {
            if !letter.is_ascii_uppercase() {
                return Err(Error::Invalid(format!(
                    "priority must be a letter from A to Z, got {letter:?}"
                )));
            }
        }
        if self.completed {
            let value = priority.map(|letter| letter.to_string());
            self.write_tag("pri", value.as_deref());
        } else {
            self.priority = priority;
        }
        Ok(())
    }

    /// Sets or clears the creation date. Returns an error for a completed
    /// task that has no completion date. A parser would read the creation
    /// date of such a task as the completion date.
    pub fn set_creation_date(&mut self, date: Option<Date>) -> Result<()> {
        if self.completed && self.completion_date.is_none() && date.is_some() {
            return Err(Error::Invalid(
                "a completed task needs a completion date before a creation date".into(),
            ));
        }
        self.creation_date = date;
        Ok(())
    }

    /// Replaces the body.
    pub fn set_body(&mut self, body: &str) -> Result<()> {
        if body.contains('\n') || body.contains('\r') {
            return Err(Error::Invalid("a task must be a single line".into()));
        }
        self.body.clear();
        self.body.push_str(body);
        Ok(())
    }

    /// Completes the task on the date `today`. Moves the priority into a
    /// `pri:` tag, as other todo.txt tools do. Does nothing if the task is
    /// already completed.
    pub fn complete(&mut self, today: Date) {
        if self.completed {
            return;
        }
        if let Some(letter) = self.priority.take() {
            self.write_tag("pri", Some(&letter.to_string()));
        }
        self.completed = true;
        self.completion_date = Some(today);
    }

    /// Reopens a completed task. Reverses the changes of [`Task::complete`].
    pub fn uncomplete(&mut self) {
        if !self.completed {
            return;
        }
        let priority = self.priority();
        self.completed = false;
        self.completion_date = None;
        if priority.is_some() {
            self.write_tag("pri", None);
            self.priority = priority;
        }
    }

    /// Returns the project names from the `+name` words, in order and
    /// without the plus sign.
    pub fn projects(&self) -> Vec<&str> {
        self.words_with_prefix('+')
    }

    /// Returns the context names from the `@name` words, in order and
    /// without the at sign.
    pub fn contexts(&self) -> Vec<&str> {
        self.words_with_prefix('@')
    }

    /// Returns all `key:value` tags, in order.
    pub fn tags(&self) -> Vec<(&str, &str)> {
        self.body.split_whitespace().filter_map(split_tag).collect()
    }

    /// Returns the value of the first tag that has this key.
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.body
            .split_whitespace()
            .filter_map(split_tag)
            .find(|(k, _)| *k == key)
            .map(|(_, value)| value)
    }

    /// Sets a tag, or replaces its value. If `value` is `None`, removes the
    /// tag. Does not change the rest of the body.
    pub fn set_tag(&mut self, key: &str, value: Option<&str>) -> Result<()> {
        if !is_tag_key(key) {
            return Err(Error::Invalid(format!("{key:?} is not a valid tag key")));
        }
        if let Some(value) = value {
            if value.is_empty() || value.starts_with("//") || value.contains(char::is_whitespace) {
                return Err(Error::Invalid(format!("{value:?} is not a valid tag value")));
            }
        }
        self.write_tag(key, value);
        Ok(())
    }

    /// Returns the due date from the `due:` tag. Returns `None` if the tag
    /// is missing or its value is not a valid date.
    pub fn due(&self) -> Option<Date> {
        self.tag("due").and_then(Date::parse)
    }

    pub fn set_due(&mut self, date: Option<Date>) {
        let value = date.map(|date| date.to_string());
        self.write_tag("due", value.as_deref());
    }

    /// Returns the defer date from the `t:` tag. Before the defer date, the
    /// task does not appear in the next actions.
    pub fn threshold(&self) -> Option<Date> {
        self.tag("t").and_then(Date::parse)
    }

    pub fn set_threshold(&mut self, date: Option<Date>) {
        let value = date.map(|date| date.to_string());
        self.write_tag("t", value.as_deref());
    }

    /// Adds the word `+name` at the end. Does nothing if the task already
    /// has that word.
    pub fn add_project(&mut self, name: &str) {
        if !self.projects().contains(&name) {
            self.append_word(&format!("+{name}"));
        }
    }

    /// Returns true if the body contains `needle`. Case does not matter.
    pub fn contains_text(&self, needle: &str) -> bool {
        self.body.to_lowercase().contains(&needle.to_lowercase())
    }

    fn words_with_prefix(&self, prefix: char) -> Vec<&str> {
        self.body
            .split_whitespace()
            .filter_map(|word| word.strip_prefix(prefix))
            .filter(|name| !name.is_empty())
            .collect()
    }

    fn write_tag(&mut self, key: &str, value: Option<&str>) {
        let found = word_spans(&self.body).into_iter().find(|&(start, end)| {
            match split_tag(&self.body[start..end]) {
                Some((k, _)) => k == key,
                None => false,
            }
        });
        match (found, value) {
            (Some((start, end)), Some(value)) => {
                self.body.replace_range(start..end, &format!("{key}:{value}"));
            }
            (Some((start, end)), None) => {
                // Remove one adjacent whitespace character with the tag, so
                // that no double space remains.
                let before = self.body[..start].char_indices().next_back();
                let range = match before {
                    Some((index, _)) => index..end,
                    None => {
                        let after = self.body[end..].chars().next();
                        start..end + after.map_or(0, char::len_utf8)
                    }
                };
                self.body.replace_range(range, "");
            }
            (None, Some(value)) => self.append_word(&format!("{key}:{value}")),
            (None, None) => {}
        }
    }

    /// Adds a word after the last visible character. Whitespace at the end
    /// of the body stays at the end.
    fn append_word(&mut self, word: &str) {
        let end = self.body.trim_end().len();
        if end == 0 {
            self.body.insert_str(0, word);
        } else {
            self.body.insert_str(end, &format!(" {word}"));
        }
    }
}

impl fmt::Display for Task {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.completed {
            f.write_str("x ")?;
            if let Some(date) = self.completion_date {
                write!(f, "{date} ")?;
            }
        } else if let Some(letter) = self.priority {
            write!(f, "({letter}) ")?;
        }
        if let Some(date) = self.creation_date {
            write!(f, "{date} ")?;
        }
        f.write_str(&self.body)
    }
}

/// Reads `YYYY-MM-DD ` from the start of `text`. Returns the date and the
/// rest of the text.
fn take_date(text: &str) -> Option<(Date, &str)> {
    let date = Date::parse(text.get(0..10)?)?;
    if text.as_bytes().get(10) != Some(&b' ') {
        return None;
    }
    Some((date, &text[11..]))
}

/// Reads `(A) ` from the start of `text`. Returns the letter and the rest of
/// the text.
fn take_priority(text: &str) -> Option<(char, &str)> {
    let bytes = text.as_bytes();
    if bytes.len() < 4 || bytes[0] != b'(' || bytes[2] != b')' || bytes[3] != b' ' {
        return None;
    }
    if !bytes[1].is_ascii_uppercase() {
        return None;
    }
    Some((char::from(bytes[1]), &text[4..]))
}

fn is_tag_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if first.is_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// Splits a `key:value` word into the key and the value. Returns `None` for
/// a word that is not a tag, such as `10:30` or `https://example.org`.
fn split_tag(word: &str) -> Option<(&str, &str)> {
    let (key, value) = word.split_once(':')?;
    if !is_tag_key(key) || value.is_empty() || value.starts_with("//") {
        return None;
    }
    Some((key, value))
}

/// Returns the byte range of each word in a body. Whitespace separates the
/// words.
fn word_spans(body: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for (index, c) in body.char_indices() {
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                spans.push((s, index));
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(s) = start {
        spans.push((s, body.len()));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn every_line_prints_back_unchanged() {
        let lines = [
            "",
            "   ",
            "Call Bob",
            "(A) Call Bob @phone +kitchen due:2026-12-01",
            "(A) 2026-11-27 Call Bob",
            "2026-11-27 Call Bob",
            "x 2026-11-28 2026-11-27 Call Bob pri:A",
            "x 2026-11-28 Call Bob",
            "x Call Bob",
            "x",
            "x ",
            "(A)",
            "(A) ",
            "(a) lower case is not a priority",
            "(A)no space",
            "2026-11-27",
            "2026-13-45 not a date",
            "  (A) leading spaces",
            "(A)  two spaces after priority",
            "x 2026-11-28 ",
            "x (A) 2026-11-27 priority after x stays in the body",
            "Übung macht den Meister +größe @büro",
            "tab\tseparated\twords\t",
            "trailing spaces   ",
            "carriage return at the end\r",
        ];
        for line in lines {
            assert_eq!(Task::parse(line).to_string(), line, "{line:?}");
        }
    }

    #[test]
    fn reads_the_leading_markers() {
        let task = Task::parse("(B) 2026-11-27 Write spec +cairn @desk");
        assert!(!task.is_completed());
        assert_eq!(task.priority(), Some('B'));
        assert_eq!(task.creation_date(), Some(d("2026-11-27")));
        assert_eq!(task.body(), "Write spec +cairn @desk");

        let done = Task::parse("x 2026-11-28 2026-11-27 Write spec pri:B");
        assert!(done.is_completed());
        assert_eq!(done.completion_date(), Some(d("2026-11-28")));
        assert_eq!(done.creation_date(), Some(d("2026-11-27")));
        assert_eq!(done.priority(), Some('B'));
    }

    #[test]
    fn reads_projects_contexts_and_tags() {
        let task = Task::parse(
            "Mail report to a@b.org +work +q4 @desk at 10:30 see https://example.org due:2026-12-01 t:2026-11-30 + @",
        );
        assert_eq!(task.projects(), vec!["work", "q4"]);
        assert_eq!(task.contexts(), vec!["desk"]);
        assert_eq!(
            task.tags(),
            vec![("due", "2026-12-01"), ("t", "2026-11-30")]
        );
        assert_eq!(task.due(), Some(d("2026-12-01")));
        assert_eq!(task.threshold(), Some(d("2026-11-30")));
        assert_eq!(task.tag("missing"), None);
    }

    #[test]
    fn an_invalid_due_date_is_kept_but_not_reported() {
        let task = Task::parse("Pay rent due:soon");
        assert_eq!(task.tag("due"), Some("soon"));
        assert_eq!(task.due(), None);
        assert_eq!(task.to_string(), "Pay rent due:soon");
    }

    #[test]
    fn sets_replaces_and_removes_tags_in_place() {
        let mut task = Task::parse("Pay rent  @home");
        task.set_due(Some(d("2026-12-01")));
        assert_eq!(task.to_string(), "Pay rent  @home due:2026-12-01");
        task.set_due(Some(d("2026-12-05")));
        assert_eq!(task.to_string(), "Pay rent  @home due:2026-12-05");
        task.set_due(None);
        assert_eq!(task.to_string(), "Pay rent  @home");

        let mut first = Task::parse("due:2026-12-01 Pay rent");
        first.set_due(None);
        assert_eq!(first.to_string(), "Pay rent");

        let mut middle = Task::parse("Pay due:2026-12-01 rent");
        middle.set_due(None);
        assert_eq!(middle.to_string(), "Pay rent");

        let mut only = Task::parse("due:2026-12-01");
        only.set_due(None);
        assert_eq!(only.to_string(), "");

        let mut empty = Task::parse("");
        empty.set_due(Some(d("2026-12-01")));
        assert_eq!(empty.to_string(), "due:2026-12-01");
    }

    #[test]
    fn a_new_tag_goes_before_trailing_whitespace() {
        let mut task = Task::parse("Pay rent\r");
        task.set_tag("note", Some("202611271030")).unwrap();
        assert_eq!(task.to_string(), "Pay rent note:202611271030\r");
    }

    #[test]
    fn rejects_bad_tags_and_priorities() {
        let mut task = Task::parse("Pay rent");
        assert!(task.set_tag("", Some("x")).is_err());
        assert!(task.set_tag("1st", Some("x")).is_err());
        assert!(task.set_tag("key", Some("")).is_err());
        assert!(task.set_tag("key", Some("two words")).is_err());
        assert!(task.set_priority(Some('a')).is_err());
        assert!(task.set_priority(Some('1')).is_err());
        assert_eq!(task.to_string(), "Pay rent");
    }

    #[test]
    fn completing_moves_the_priority_into_a_tag_and_back() {
        let mut task = Task::parse("(A) 2026-11-27 Call Bob @phone");
        task.complete(d("2026-11-28"));
        assert_eq!(task.to_string(), "x 2026-11-28 2026-11-27 Call Bob @phone pri:A");
        assert_eq!(task.priority(), Some('A'));

        // A second call to `complete` changes nothing.
        task.complete(d("2026-11-30"));
        assert_eq!(task.to_string(), "x 2026-11-28 2026-11-27 Call Bob @phone pri:A");

        task.uncomplete();
        assert_eq!(task.to_string(), "(A) 2026-11-27 Call Bob @phone");
    }

    #[test]
    fn priority_changes_follow_the_completion_state() {
        let mut task = Task::parse("Call Bob");
        task.set_priority(Some('C')).unwrap();
        assert_eq!(task.to_string(), "(C) Call Bob");
        task.set_priority(None).unwrap();
        assert_eq!(task.to_string(), "Call Bob");

        let mut done = Task::parse("x 2026-11-28 Call Bob");
        done.set_priority(Some('B')).unwrap();
        assert_eq!(done.to_string(), "x 2026-11-28 Call Bob pri:B");
    }

    #[test]
    fn a_creation_date_needs_a_completion_date_on_a_completed_task() {
        let mut task = Task::parse("x Call Bob");
        assert!(task.set_creation_date(Some(d("2026-11-27"))).is_err());
        assert_eq!(task.to_string(), "x Call Bob");
    }

    #[test]
    fn adds_a_project_once() {
        let mut task = Task::parse("Buy tiles");
        task.add_project("kitchen");
        task.add_project("kitchen");
        assert_eq!(task.to_string(), "Buy tiles +kitchen");
    }

    #[test]
    fn blank_lines_are_not_tasks() {
        assert!(Task::parse("").is_blank());
        assert!(Task::parse("  \t").is_blank());
        assert!(!Task::parse("x ").is_blank());
        assert!(!Task::parse("a").is_blank());
    }

    #[test]
    fn new_rejects_line_breaks() {
        assert!(Task::new("one\ntwo").is_err());
        assert!(Task::new("one\r").is_err());
        assert!(Task::new("one").is_ok());
    }
}
