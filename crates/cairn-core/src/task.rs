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

/// The text at the start of a completed task.
const COMPLETION_MARKER: &str = "x ";
/// The first character of a project word, as in `+kitchen`.
pub const PROJECT_PREFIX: char = '+';
/// The first character of a context word, as in `@phone`.
pub const CONTEXT_PREFIX: char = '@';
/// The character between the key and the value of a tag.
pub const TAG_SEPARATOR: char = ':';
/// A value that starts with this text belongs to a URL, not to a tag.
const URL_VALUE_PREFIX: &str = "//";

/// The keys that [`TagKeys::default`] uses. They are the usual names in
/// todo.txt tools.
pub const DEFAULT_DUE_KEY: &str = "due";
pub const DEFAULT_RECURRENCE_KEY: &str = "rec";
pub const DEFAULT_PRIORITY_KEY: &str = "pri";
pub const DEFAULT_NOTE_KEY: &str = "note";

/// The keys of the tags that Cairn gives a meaning to. No key is fixed in
/// the code. A front end reads the keys from the user's settings, so a user
/// can name the tags in any language.
///
/// Each meaning has a list of keys. Cairn reads the first key of the list
/// that a task has. When Cairn writes a tag, it changes the key that the
/// task already has. If the task has none, Cairn writes the first key of
/// the list. An empty list turns the meaning off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagKeys {
    /// The tags that hold the due date of a task.
    pub due: Vec<String>,
    /// The tags that hold the interval of a repeating task.
    pub recurrence: Vec<String>,
    /// The tags that hold the priority of a completed task.
    pub priority: Vec<String>,
    /// The tags that hold the id of the note that a task refers to.
    pub note: Vec<String>,
}

impl Default for TagKeys {
    fn default() -> TagKeys {
        TagKeys {
            due: vec![DEFAULT_DUE_KEY.to_string()],
            recurrence: vec![DEFAULT_RECURRENCE_KEY.to_string()],
            priority: vec![DEFAULT_PRIORITY_KEY.to_string()],
            note: vec![DEFAULT_NOTE_KEY.to_string()],
        }
    }
}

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
        if let Some(after) = rest.strip_prefix(COMPLETION_MARKER) {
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
    /// priority from the priority tag.
    pub fn priority(&self, keys: &TagKeys) -> Option<char> {
        if self.completed {
            let value = self.value_in(&keys.priority)?;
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
    pub fn set_priority(&mut self, priority: Option<char>, keys: &TagKeys) -> Result<()> {
        if let Some(letter) = priority {
            if !letter.is_ascii_uppercase() {
                return Err(Error::Invalid(format!(
                    "priority must be a letter from A to Z, got {letter:?}"
                )));
            }
        }
        if self.completed {
            let value = priority.map(|letter| letter.to_string());
            self.set_value_in(&keys.priority, value.as_deref());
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

    /// Completes the task on the date `today`. Moves the priority into the
    /// priority tag, as other todo.txt tools do with `pri:`. Does nothing if
    /// the task is already completed.
    pub fn complete(&mut self, today: Date, keys: &TagKeys) {
        if self.completed {
            return;
        }
        if let Some(letter) = self.priority.take() {
            self.set_value_in(&keys.priority, Some(&letter.to_string()));
        }
        self.completed = true;
        self.completion_date = Some(today);
    }

    /// Reopens a completed task. Reverses the changes of [`Task::complete`].
    pub fn uncomplete(&mut self, keys: &TagKeys) {
        if !self.completed {
            return;
        }
        let priority = self.priority(keys);
        self.completed = false;
        self.completion_date = None;
        if priority.is_some() {
            self.set_value_in(&keys.priority, None);
            self.priority = priority;
        }
    }

    /// Returns the project names from the `+name` words, in order and
    /// without the plus sign.
    pub fn projects(&self) -> Vec<&str> {
        self.words_with_prefix(PROJECT_PREFIX)
    }

    /// Returns the context names from the `@name` words, in order and
    /// without the at sign.
    pub fn contexts(&self) -> Vec<&str> {
        self.words_with_prefix(CONTEXT_PREFIX)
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
            if value.is_empty()
                || value.starts_with(URL_VALUE_PREFIX)
                || value.contains(char::is_whitespace)
            {
                return Err(Error::Invalid(format!(
                    "{value:?} is not a valid tag value"
                )));
            }
        }
        self.write_tag(key, value);
        Ok(())
    }

    /// Returns the value of the first tag in `keys` that the task has.
    pub fn value_in(&self, keys: &[String]) -> Option<&str> {
        keys.iter().find_map(|key| self.tag(key))
    }

    /// Sets the value of a tag that can have any of the keys in `keys`.
    ///
    /// - With a value, changes the tag that the task already has. If the
    ///   task has none of the keys, adds a tag with the first key.
    /// - With `None`, removes the tag of every key.
    ///
    /// Does nothing if `keys` is empty. Skips a key or a value that is not
    /// valid in a tag.
    pub fn set_value_in(&mut self, keys: &[String], value: Option<&str>) {
        match value {
            Some(value) => {
                let key = keys
                    .iter()
                    .find(|key| self.tag(key).is_some())
                    .or(keys.first())
                    .cloned();
                if let Some(key) = key {
                    // An error means that the settings hold a key that
                    // cannot be a tag. The task then stays as it is.
                    let _ = self.set_tag(&key, Some(value));
                }
            }
            None => {
                for key in keys {
                    let _ = self.set_tag(key, None);
                }
            }
        }
    }

    /// Returns the due date from the due tag. Returns `None` if the tag is
    /// missing or its value is not a valid date.
    pub fn due(&self, keys: &TagKeys) -> Option<Date> {
        keys.due.iter().find_map(|key| self.date_tag(key))
    }

    pub fn set_due(&mut self, date: Option<Date>, keys: &TagKeys) {
        let value = date.map(|date| date.to_string());
        self.set_value_in(&keys.due, value.as_deref());
    }

    /// Returns the id of the note that the task refers to, from the note
    /// tag.
    pub fn note_id(&self, keys: &TagKeys) -> Option<&str> {
        self.value_in(&keys.note)
    }

    /// Returns the date in the value of the tag `key`. Returns `None` if the
    /// tag is missing or its value is not a valid date.
    pub fn date_tag(&self, key: &str) -> Option<Date> {
        self.tag(key).and_then(Date::parse)
    }

    /// Sets the tag `key` to a date, or removes the tag if `date` is `None`.
    /// Returns an error if `key` is not a valid tag key.
    pub fn set_date_tag(&mut self, key: &str, date: Option<Date>) -> Result<()> {
        let value = date.map(|date| date.to_string());
        self.set_tag(key, value.as_deref())
    }

    /// Returns true if the tag `key` hides the task on the date `today`. The
    /// caller chooses the key; no tag hides a task on its own.
    ///
    /// - A tag with a date as its value hides the task until that date. On
    ///   the date and after it, the tag hides nothing.
    /// - A tag with any other value hides the task always.
    /// - A task without the tag is not hidden.
    pub fn hidden_by_tag(&self, key: &str, today: Date) -> bool {
        match self.tag(key) {
            Some(value) => Date::parse(value).is_none_or(|date| date > today),
            None => false,
        }
    }

    /// Adds the word `+name` at the end. Does nothing if the task already
    /// has that word.
    pub fn add_project(&mut self, name: &str) {
        if !self.projects().contains(&name) {
            self.append_word(&format!("{PROJECT_PREFIX}{name}"));
        }
    }

    /// Returns true if the task has the word `+name`.
    pub fn has_project(&self, name: &str) -> bool {
        self.projects().contains(&name)
    }

    /// Returns true if the task has the word `@name`.
    pub fn has_context(&self, name: &str) -> bool {
        self.contexts().contains(&name)
    }

    /// Returns true if the body has this exact word, such as `+kitchen` or
    /// `@phone`.
    pub fn has_word(&self, word: &str) -> bool {
        self.body.split_whitespace().any(|w| w == word)
    }

    /// Adds a word at the end, such as `+kitchen` or `@phone`. Does nothing
    /// if the task already has the word. Returns an error if `word` is
    /// empty or contains whitespace.
    pub fn add_word(&mut self, word: &str) -> Result<()> {
        if word.is_empty() || word.contains(char::is_whitespace) {
            return Err(Error::Invalid(format!("{word:?} is not one word")));
        }
        if !self.has_word(word) {
            self.append_word(word);
        }
        Ok(())
    }

    /// Removes every copy of a word. Does not change the rest of the body.
    /// Returns true if the task had the word.
    pub fn remove_word(&mut self, word: &str) -> bool {
        let mut removed = false;
        // Each removal changes the byte ranges, so find the next word again.
        loop {
            let found = word_spans(&self.body)
                .into_iter()
                .find(|&(start, end)| &self.body[start..end] == word);
            let Some((start, end)) = found else {
                break;
            };
            self.remove_span(start, end);
            removed = true;
        }
        removed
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
                self.body
                    .replace_range(start..end, &format!("{key}{TAG_SEPARATOR}{value}"));
            }
            (Some((start, end)), None) => self.remove_span(start, end),
            (None, Some(value)) => self.append_word(&format!("{key}{TAG_SEPARATOR}{value}")),
            (None, None) => {}
        }
    }

    /// Removes the word at a byte range of the body. Removes one adjacent
    /// whitespace character with the word, so that no double space remains.
    fn remove_span(&mut self, start: usize, end: usize) {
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
            f.write_str(COMPLETION_MARKER)?;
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
///
/// A front end uses this function to show a tag, so that it marks the same
/// words as tags that the task operations read as tags.
pub fn split_tag(word: &str) -> Option<(&str, &str)> {
    let (key, value) = word.split_once(TAG_SEPARATOR)?;
    if !is_tag_key(key) || value.is_empty() || value.starts_with(URL_VALUE_PREFIX) {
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

    /// The tag keys of the default settings.
    fn keys() -> TagKeys {
        TagKeys::default()
    }

    #[test]
    fn tag_keys_can_have_other_names_and_languages() {
        let keys = TagKeys {
            due: vec!["截止".to_string(), "due".to_string()],
            priority: vec!["优先".to_string()],
            ..TagKeys::default()
        };
        // Cairn reads the first key of the list that the task has.
        assert_eq!(
            Task::parse("交报告 截止:2026-12-01").due(&keys),
            Some(d("2026-12-01"))
        );
        assert_eq!(
            Task::parse("Send report due:2026-12-02").due(&keys),
            Some(d("2026-12-02"))
        );
        assert_eq!(Task::parse("Send report 期限:2026-12-03").due(&keys), None);

        // Cairn changes the key that the task has, and adds the first key
        // of the list to a task that has none.
        let mut english = Task::parse("Send report due:2026-12-02");
        english.set_due(Some(d("2026-12-09")), &keys);
        assert_eq!(english.to_string(), "Send report due:2026-12-09");
        let mut plain = Task::parse("交报告");
        plain.set_due(Some(d("2026-12-09")), &keys);
        assert_eq!(plain.to_string(), "交报告 截止:2026-12-09");
        plain.set_due(None, &keys);
        assert_eq!(plain.to_string(), "交报告");

        let mut task = Task::parse("(A) 交报告");
        task.complete(d("2026-11-28"), &keys);
        assert_eq!(task.to_string(), "x 2026-11-28 交报告 优先:A");
        assert_eq!(task.priority(&keys), Some('A'));
        task.uncomplete(&keys);
        assert_eq!(task.to_string(), "(A) 交报告");
    }

    #[test]
    fn an_empty_list_of_keys_turns_the_meaning_off() {
        let keys = TagKeys {
            due: Vec::new(),
            priority: Vec::new(),
            ..TagKeys::default()
        };
        let mut task = Task::parse("(A) Send report due:2026-12-02");
        assert_eq!(task.due(&keys), None);
        task.set_due(Some(d("2026-12-09")), &keys);
        task.complete(d("2026-11-28"), &keys);
        assert_eq!(task.to_string(), "x 2026-11-28 Send report due:2026-12-02");
        assert_eq!(task.note_id(&TagKeys::default()), None);
        assert_eq!(
            Task::parse("Read note:202611271030").note_id(&TagKeys::default()),
            Some("202611271030")
        );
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
        assert_eq!(task.priority(&keys()), Some('B'));
        assert_eq!(task.creation_date(), Some(d("2026-11-27")));
        assert_eq!(task.body(), "Write spec +cairn @desk");

        let done = Task::parse("x 2026-11-28 2026-11-27 Write spec pri:B");
        assert!(done.is_completed());
        assert_eq!(done.completion_date(), Some(d("2026-11-28")));
        assert_eq!(done.creation_date(), Some(d("2026-11-27")));
        assert_eq!(done.priority(&keys()), Some('B'));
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
        assert_eq!(task.due(&keys()), Some(d("2026-12-01")));
        assert_eq!(task.date_tag("t"), Some(d("2026-11-30")));
        assert_eq!(task.date_tag("missing"), None);

        // A tag with a date hides the task until that date.
        assert!(task.hidden_by_tag("t", d("2026-11-29")));
        assert!(!task.hidden_by_tag("t", d("2026-11-30")));
        assert!(!task.hidden_by_tag("t", d("2026-12-01")));
        // Any key works, and a task without the tag is not hidden.
        assert!(Task::parse("Later start:2027-01-01").hidden_by_tag("start", d("2026-11-29")));
        assert!(!task.hidden_by_tag("start", d("2026-11-29")));
        // A tag with a value that is not a date hides the task always.
        assert!(Task::parse("Ask blocked:ann").hidden_by_tag("blocked", d("2026-11-29")));
        assert_eq!(task.tag("missing"), None);
    }

    #[test]
    fn an_invalid_due_date_is_kept_but_not_reported() {
        let task = Task::parse("Pay rent due:soon");
        assert_eq!(task.tag("due"), Some("soon"));
        assert_eq!(task.due(&keys()), None);
        assert_eq!(task.to_string(), "Pay rent due:soon");
    }

    #[test]
    fn sets_replaces_and_removes_tags_in_place() {
        let mut task = Task::parse("Pay rent  @home");
        task.set_due(Some(d("2026-12-01")), &keys());
        assert_eq!(task.to_string(), "Pay rent  @home due:2026-12-01");
        task.set_due(Some(d("2026-12-05")), &keys());
        assert_eq!(task.to_string(), "Pay rent  @home due:2026-12-05");
        task.set_due(None, &keys());
        assert_eq!(task.to_string(), "Pay rent  @home");

        let mut first = Task::parse("due:2026-12-01 Pay rent");
        first.set_due(None, &keys());
        assert_eq!(first.to_string(), "Pay rent");

        let mut middle = Task::parse("Pay due:2026-12-01 rent");
        middle.set_due(None, &keys());
        assert_eq!(middle.to_string(), "Pay rent");

        let mut only = Task::parse("due:2026-12-01");
        only.set_due(None, &keys());
        assert_eq!(only.to_string(), "");

        let mut empty = Task::parse("");
        empty.set_due(Some(d("2026-12-01")), &keys());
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
        assert!(task.set_priority(Some('a'), &keys()).is_err());
        assert!(task.set_priority(Some('1'), &keys()).is_err());
        assert_eq!(task.to_string(), "Pay rent");
    }

    #[test]
    fn completing_moves_the_priority_into_a_tag_and_back() {
        let mut task = Task::parse("(A) 2026-11-27 Call Bob @phone");
        task.complete(d("2026-11-28"), &keys());
        assert_eq!(
            task.to_string(),
            "x 2026-11-28 2026-11-27 Call Bob @phone pri:A"
        );
        assert_eq!(task.priority(&keys()), Some('A'));

        // A second call to `complete` changes nothing.
        task.complete(d("2026-11-30"), &keys());
        assert_eq!(
            task.to_string(),
            "x 2026-11-28 2026-11-27 Call Bob @phone pri:A"
        );

        task.uncomplete(&keys());
        assert_eq!(task.to_string(), "(A) 2026-11-27 Call Bob @phone");
    }

    #[test]
    fn priority_changes_follow_the_completion_state() {
        let mut task = Task::parse("Call Bob");
        task.set_priority(Some('C'), &keys()).unwrap();
        assert_eq!(task.to_string(), "(C) Call Bob");
        task.set_priority(None, &keys()).unwrap();
        assert_eq!(task.to_string(), "Call Bob");

        let mut done = Task::parse("x 2026-11-28 Call Bob");
        done.set_priority(Some('B'), &keys()).unwrap();
        assert_eq!(done.to_string(), "x 2026-11-28 Call Bob pri:B");
    }

    #[test]
    fn a_creation_date_needs_a_completion_date_on_a_completed_task() {
        let mut task = Task::parse("x Call Bob");
        assert!(task.set_creation_date(Some(d("2026-11-27"))).is_err());
        assert_eq!(task.to_string(), "x Call Bob");
    }

    #[test]
    fn finds_a_whole_word_only() {
        let task = Task::parse("Fix @waitingroom sign +kitchen");
        assert!(task.has_word("+kitchen"));
        assert!(task.has_word("@waitingroom"));
        assert!(!task.has_word("@waiting"));
        assert!(task.has_context("waitingroom"));
        assert!(!task.has_context("waiting"));
    }

    #[test]
    fn adding_and_removing_a_word_changes_only_that_word() {
        let mut task = Task::parse("(A) Quote  from Ann +kitchen @phone due:2026-12-05");
        task.add_word("@waiting").unwrap();
        task.add_word("@waiting").unwrap();
        assert_eq!(
            task.to_string(),
            "(A) Quote  from Ann +kitchen @phone due:2026-12-05 @waiting"
        );
        assert!(task.remove_word("+kitchen"));
        assert!(!task.remove_word("+kitchen"));
        assert_eq!(
            task.to_string(),
            "(A) Quote  from Ann @phone due:2026-12-05 @waiting"
        );
        assert!(task.add_word("two words").is_err());
        assert!(task.add_word("").is_err());

        let mut repeated = Task::parse("@waiting Ask @waiting Ann @waiting");
        assert!(repeated.remove_word("@waiting"));
        assert_eq!(repeated.to_string(), "Ask Ann");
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
