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

use crate::date::{Date, DATE_LEN};
use crate::error::{Error, Result};

/// The text at the start of a completed task.
const COMPLETION_MARKER: &str = "x ";
/// The characters around the letter of a priority, as in `(A)`.
const PRIORITY_OPEN: char = '(';
const PRIORITY_CLOSE: char = ')';
/// The characters that end a line. A task never contains them.
const LINE_BREAKS: [char; 2] = ['\n', '\r'];
/// The first character of a project word, as in `+kitchen`.
pub const PROJECT_PREFIX: char = '+';
/// The first character of a context word, as in `@phone`.
pub const CONTEXT_PREFIX: char = '@';
/// The character between the key and the value of a tag.
pub const TAG_SEPARATOR: char = ':';
/// A value that starts with this text belongs to a URL, not to a tag.
const URL_VALUE_PREFIX: &str = "//";

/// The keys of the tags that have a meaning in the format. They are fixed,
/// so every device reads a vault the same way. They are the usual names in
/// todo.txt tools.
///
/// The tag that holds the due date.
pub const DUE_KEY: &str = "due";
/// The tag that holds the interval of a repeating task.
pub const RECURRENCE_KEY: &str = "rec";
/// The tag that holds the priority of a completed task.
pub const PRIORITY_KEY: &str = "pri";
/// The tag that holds the id of the note that a task refers to.
pub const NOTE_KEY: &str = "note";
/// The tag that holds the defer date. The date moves with the due date when
/// a repeating task gets its next task. The tag does not hide a task. The
/// rules of a view name the tags that hide a task from that view.
pub const DEFER_KEY: &str = "t";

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
        if text.contains(LINE_BREAKS) {
            return Err(Error::NotOneLine);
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
    /// the priority, and the dates. The body includes the projects, the
    /// contexts, and the tags.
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
    pub fn priority(&self) -> Option<char> {
        if self.completed {
            let value = self.tag(PRIORITY_KEY)?;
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
            self.write_tag(PRIORITY_KEY, value.as_deref());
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

    /// Replaces the body. Returns an error if `body` contains a line break.
    pub fn set_body(&mut self, body: &str) -> Result<()> {
        if body.contains(LINE_BREAKS) {
            return Err(Error::NotOneLine);
        }
        self.body.clear();
        self.body.push_str(body);
        Ok(())
    }

    /// Completes the task on the date `today`. Moves the priority into the
    /// priority tag, as other todo.txt tools do with `pri:`. Does nothing if
    /// the task is already completed.
    pub fn complete(&mut self, today: Date) {
        if self.completed {
            return;
        }
        if let Some(letter) = self.priority.take() {
            self.write_tag(PRIORITY_KEY, Some(&letter.to_string()));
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
            self.write_tag(PRIORITY_KEY, None);
            self.priority = priority;
        }
    }

    /// Returns the project names from the `+name` words, in order and
    /// without the plus sign.
    pub fn projects(&self) -> Vec<&str> {
        self.words()
            .filter_map(|word| match word {
                Word::Project(name) => Some(name),
                _ => None,
            })
            .collect()
    }

    /// Returns the context names from the `@name` words, in order and
    /// without the at sign.
    pub fn contexts(&self) -> Vec<&str> {
        self.words()
            .filter_map(|word| match word {
                Word::Context(name) => Some(name),
                _ => None,
            })
            .collect()
    }

    /// Returns all `key:value` tags, in order.
    pub fn tags(&self) -> Vec<(&str, &str)> {
        self.words()
            .filter_map(|word| match word {
                Word::Tag(key, value) => Some((key, value)),
                _ => None,
            })
            .collect()
    }

    /// Returns the value of the first tag that has this key.
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags()
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, value)| value)
    }

    /// Sets a tag, or replaces its value. If `value` is `None`, removes the
    /// tag. Does not change the rest of the body.
    pub fn set_tag(&mut self, key: &str, value: Option<&str>) -> Result<()> {
        if !is_tag_key(key) {
            return Err(Error::BadTagKey(key.to_string()));
        }
        if let Some(value) = value {
            if value.is_empty()
                || value.starts_with(URL_VALUE_PREFIX)
                || value.contains(char::is_whitespace)
            {
                return Err(Error::BadTagValue(value.to_string()));
            }
        }
        self.write_tag(key, value);
        Ok(())
    }

    /// Returns the due date. Returns `None` if the task has no due tag, or
    /// if the value of the tag is not a valid date, as in `due:soon`.
    pub fn due(&self) -> Option<Date> {
        self.date_tag(DUE_KEY)
    }

    pub fn set_due(&mut self, date: Option<Date>) {
        let value = date.map(|date| date.to_string());
        self.write_tag(DUE_KEY, value.as_deref());
    }

    /// Returns the defer date. Returns `None` if the task has no defer tag,
    /// or if the value of the tag is not a valid date.
    pub fn defer(&self) -> Option<Date> {
        self.date_tag(DEFER_KEY)
    }

    /// Returns the id of the note that the task refers to, from the note
    /// tag.
    pub fn note_id(&self) -> Option<&str> {
        self.tag(NOTE_KEY)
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
    /// caller chooses the key. No tag hides a task on its own.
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

    /// Adds a word that a person typed for the task. A `+project` or an
    /// `@context` goes at the end of the task. A `key:value` word sets the
    /// tag `key`, and replaces its value if the task already has the tag.
    /// Returns an error for any other word.
    pub fn apply_word(&mut self, word: &str) -> Result<()> {
        if Word::parse(word).is_project_or_context() {
            return self.add_word(word);
        }
        // `set_tag` checks the key and the value, and its error says which
        // of them is not valid.
        match word.split_once(TAG_SEPARATOR) {
            Some((key, value)) => self.set_tag(key, Some(value)),
            None => Err(Error::BadWord(word.to_string())),
        }
    }

    /// Removes a word that a person typed for the task. For a tag, `word`
    /// is the key, with or without a value.
    pub fn strip_word(&mut self, word: &str) -> Result<()> {
        if Word::parse(word).is_project_or_context() {
            self.remove_word(word);
            return Ok(());
        }
        let key = word.split_once(TAG_SEPARATOR).map_or(word, |(key, _)| key);
        self.set_tag(key, None)
    }

    /// Returns the words of the body with their meanings.
    fn words(&self) -> impl Iterator<Item = Word<'_>> {
        self.body.split_whitespace().map(Word::parse)
    }

    /// Sets the value of the first tag with this key, or adds the tag. With
    /// `None`, removes every tag with this key, as [`Task::remove_word`]
    /// removes every copy of a word.
    fn write_tag(&mut self, key: &str, value: Option<&str>) {
        let find = |body: &str| {
            word_spans(body)
                .into_iter()
                .find(|&(start, end)| match split_tag(&body[start..end]) {
                    Some((k, _)) => k == key,
                    None => false,
                })
        };
        match value {
            Some(value) => {
                let word = format!("{key}{TAG_SEPARATOR}{value}");
                match find(&self.body) {
                    Some((start, end)) => self.body.replace_range(start..end, &word),
                    None => self.append_word(&word),
                }
            }
            None => {
                // Each removal changes the byte ranges, so find the next tag
                // again.
                while let Some((start, end)) = find(&self.body) {
                    self.remove_span(start, end);
                }
            }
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
            write!(f, "{}{HEAD_SPACE}", priority_text(letter))?;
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
    let date = Date::parse(text.get(..DATE_LEN)?)?;
    let rest = text[DATE_LEN..].strip_prefix(HEAD_SPACE)?;
    Some((date, rest))
}

/// Reads `(A) ` from the start of `text`. Returns the letter and the rest of
/// the text.
fn take_priority(text: &str) -> Option<(char, &str)> {
    let mut chars = text.chars();
    if chars.next() != Some(PRIORITY_OPEN) {
        return None;
    }
    let letter = chars.next().filter(char::is_ascii_uppercase)?;
    if chars.next() != Some(PRIORITY_CLOSE) || chars.next() != Some(HEAD_SPACE) {
        return None;
    }
    Some((letter, chars.as_str()))
}

fn is_tag_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if first.is_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// One word of the body of a task, with its meaning in the format. Every
/// part of Cairn that needs the meaning of a word calls [`Word::parse`], so
/// that all parts read the same words as projects, contexts, and tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word<'a> {
    /// `+name`. The value is the name without the `+`.
    Project(&'a str),
    /// `@name`. The value is the name without the `@`.
    Context(&'a str),
    /// `key:value`. The values are the key and the value.
    Tag(&'a str, &'a str),
    /// Any other word. A `+` or an `@` alone is a plain word, and so is a
    /// word that [`split_tag`] does not accept, such as `10:30`.
    Plain(&'a str),
}

impl<'a> Word<'a> {
    /// Returns the meaning of one word. `word` has no whitespace.
    pub fn parse(word: &'a str) -> Word<'a> {
        let name = |prefix: char| word.strip_prefix(prefix).filter(|name| !name.is_empty());
        if let Some(name) = name(PROJECT_PREFIX) {
            Word::Project(name)
        } else if let Some(name) = name(CONTEXT_PREFIX) {
            Word::Context(name)
        } else if let Some((key, value)) = split_tag(word) {
            Word::Tag(key, value)
        } else {
            Word::Plain(word)
        }
    }

    /// Returns true if the word is a `+project` or an `@context`.
    pub fn is_project_or_context(&self) -> bool {
        matches!(self, Word::Project(_) | Word::Context(_))
    }
}

/// The meaning of one part of a task line. A front end gives each kind its
/// own look, so every front end reads a line the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// Whitespace between two parts. A front end keeps it as it is, so the
    /// columns of a line stay where they are.
    Space,
    /// The completion marker `x` at the start of a completed task.
    CompletionMark,
    /// The completion date or the creation date at the start of the line.
    Date,
    /// The priority at the start of an open task, as in `(A)`.
    Priority(char),
    /// A `+project` word.
    Project,
    /// An `@context` word.
    Context,
    /// A tag with a due key and a date as its value.
    Due(Date),
    /// Any other `key:value` tag.
    Tag,
    /// Any other word.
    Text,
}

/// One part of a task line, with its text and its meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    pub kind: PartKind,
}

impl Task {
    /// Returns the parts of the line in order. The texts of the parts,
    /// joined, are the line.
    pub fn parts(&self) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut push = |text: String, kind: PartKind| parts.push(Part { text, kind });
        let mut head = |text: String, kind: PartKind| {
            push(text, kind);
            // The parts at the start of a line each end with one space.
            push(HEAD_SPACE.to_string(), PartKind::Space);
        };
        if self.completed {
            head(
                COMPLETION_MARKER.trim_end().to_string(),
                PartKind::CompletionMark,
            );
            if let Some(date) = self.completion_date {
                head(date.to_string(), PartKind::Date);
            }
        } else if let Some(letter) = self.priority {
            head(priority_text(letter), PartKind::Priority(letter));
        }
        if let Some(date) = self.creation_date {
            head(date.to_string(), PartKind::Date);
        }
        for (text, is_space) in runs(&self.body) {
            let kind = if is_space {
                PartKind::Space
            } else {
                word_kind(text)
            };
            parts.push(Part {
                text: text.to_string(),
                kind,
            });
        }
        parts
    }
}

/// Returns the meaning of one word of the body of a task. A front end calls
/// this function for a word outside a task line too, such as a tag in the
/// details of a task.
pub fn word_kind(word: &str) -> PartKind {
    match Word::parse(word) {
        Word::Project(_) => PartKind::Project,
        Word::Context(_) => PartKind::Context,
        Word::Plain(_) => PartKind::Text,
        Word::Tag(key, value) => {
            let due = if key == DUE_KEY {
                Date::parse(value)
            } else {
                None
            };
            match due {
                Some(date) => PartKind::Due(date),
                None => PartKind::Tag,
            }
        }
    }
}

/// The space after each part at the start of a line.
const HEAD_SPACE: char = ' ';

/// Returns the text of a priority, such as `(A)`.
fn priority_text(letter: char) -> String {
    format!("{PRIORITY_OPEN}{letter}{PRIORITY_CLOSE}")
}

/// Returns the runs of a text: each run is whitespace or a word, with true
/// for whitespace.
fn runs(text: &str) -> Vec<(&str, bool)> {
    let mut runs = Vec::new();
    let mut start = 0;
    let mut space = None;
    for (index, c) in text.char_indices() {
        let is_space = c.is_whitespace();
        match space {
            Some(previous) if previous != is_space => {
                runs.push((&text[start..index], previous));
                start = index;
            }
            _ => {}
        }
        space = Some(is_space);
    }
    if let Some(is_space) = space {
        runs.push((&text[start..], is_space));
    }
    runs
}

/// Splits a `key:value` word into the key and the value. Returns `None` for
/// a word that is not a tag, such as `10:30` or `https://example.org`.
///
/// [`Word::parse`] uses this function. A front end calls [`Word::parse`] to
/// show a tag, so it marks the same words as tags that the task operations
/// read as tags.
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

    #[test]
    fn only_the_fixed_keys_have_a_meaning() {
        // A tag with another key is a plain tag, also in another language.
        assert_eq!(Task::parse("交报告 截止:2026-12-01").due(), None);
        assert_eq!(
            Task::parse("Send report due:2026-12-02").due(),
            Some(d("2026-12-02"))
        );
        assert_eq!(
            Task::parse("Later t:2026-12-03 start:2026-12-04").defer(),
            Some(d("2026-12-03"))
        );
        assert_eq!(Task::parse("Read").note_id(), None);
        assert_eq!(
            Task::parse("Read note:202611271030").note_id(),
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
            "x 2026-11-28",
            "x 2026-11-28 2026-02-30 impossible creation date stays in the body",
            "2026-02-30 impossible creation date",
            "(É) not an ASCII letter",
            "x (A) 2026-11-27 priority after x stays in the body",
            "Übung macht den Meister +größe @büro",
            "tab\tseparated\twords\t",
            "trailing spaces   ",
            "carriage return at the end\r",
        ];
        for line in lines {
            assert_eq!(Task::parse(line).to_string(), line, "{line:?}");
            // The parts of a line, joined, are the line too.
            let parts: String = Task::parse(line)
                .parts()
                .into_iter()
                .map(|part| part.text)
                .collect();
            assert_eq!(parts, line, "{line:?}");
        }
    }

    #[test]
    fn each_part_of_a_line_has_its_meaning() {
        let task =
            Task::parse("(A) 2026-11-27 Call  Bob +kitchen @phone due:2026-12-01 t:soon 10:30");
        let parts: Vec<(String, PartKind)> = task
            .parts()
            .into_iter()
            .filter(|part| part.kind != PartKind::Space)
            .map(|part| (part.text, part.kind))
            .collect();
        let part = |text: &str, kind| (text.to_string(), kind);
        assert_eq!(
            parts,
            vec![
                part("(A)", PartKind::Priority('A')),
                part("2026-11-27", PartKind::Date),
                part("Call", PartKind::Text),
                part("Bob", PartKind::Text),
                part("+kitchen", PartKind::Project),
                part("@phone", PartKind::Context),
                part("due:2026-12-01", PartKind::Due(d("2026-12-01"))),
                part("t:soon", PartKind::Tag),
                // A time is not a tag, because a key starts with a letter.
                part("10:30", PartKind::Text),
            ]
        );

        // A completed line starts with the marker and the date. A due tag
        // with a value that is not a date is a plain tag.
        let done = Task::parse("x 2026-11-28 Call Bob due:soon");
        let kinds: Vec<PartKind> = done
            .parts()
            .into_iter()
            .filter(|part| part.kind != PartKind::Space)
            .map(|part| part.kind)
            .collect();
        assert_eq!(
            kinds,
            vec![
                PartKind::CompletionMark,
                PartKind::Date,
                PartKind::Text,
                PartKind::Text,
                PartKind::Tag,
            ]
        );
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

        // Removing a tag removes every copy of it.
        let mut twice = Task::parse("Pay due:2026-12-01 rent due:2026-12-02 @home");
        twice.set_due(None);
        assert_eq!(twice.to_string(), "Pay rent @home");
    }

    #[test]
    fn reopening_removes_every_priority_tag() {
        let mut task = Task::parse("x 2026-11-28 foo pri:A pri:B");
        task.uncomplete();
        assert_eq!(task.to_string(), "(A) foo");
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
        assert_eq!(
            task.to_string(),
            "x 2026-11-28 2026-11-27 Call Bob @phone pri:A"
        );
        assert_eq!(task.priority(), Some('A'));

        // A second call to `complete` changes nothing.
        task.complete(d("2026-11-30"));
        assert_eq!(
            task.to_string(),
            "x 2026-11-28 2026-11-27 Call Bob @phone pri:A"
        );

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
    fn finds_a_whole_word_only() {
        let task = Task::parse("Fix @waitingroom sign +kitchen");
        assert!(task.has_word("+kitchen"));
        assert!(task.has_word("@waitingroom"));
        assert!(!task.has_word("@waiting"));
        assert!(task.has_context("waitingroom"));
        assert!(!task.has_context("waiting"));
    }

    #[test]
    fn a_word_has_one_meaning() {
        assert_eq!(Word::parse("+kitchen"), Word::Project("kitchen"));
        assert_eq!(Word::parse("@phone"), Word::Context("phone"));
        assert_eq!(
            Word::parse("due:2026-12-05"),
            Word::Tag("due", "2026-12-05")
        );
        // A prefix alone names nothing, and a time or a link is not a tag.
        for plain in ["+", "@", "tiles", "10:30", "https://example.org", "due:"] {
            assert_eq!(Word::parse(plain), Word::Plain(plain));
        }
        // The prefix decides first, so a colon in a name does not make a
        // tag.
        assert_eq!(Word::parse("+a:b"), Word::Project("a:b"));
    }

    #[test]
    fn applying_and_stripping_a_typed_word() {
        let mut task = Task::parse("Order tiles");
        task.apply_word("+kitchen").unwrap();
        task.apply_word("@waiting").unwrap();
        task.apply_word("due:2026-12-05").unwrap();
        task.apply_word("due:2026-12-06").unwrap();
        assert_eq!(
            task.to_string(),
            "Order tiles +kitchen @waiting due:2026-12-06"
        );
        // A word that is not a project, a context, or a tag changes nothing.
        for word in ["+", "@", "tiles", "due:"] {
            assert!(task.apply_word(word).is_err(), "{word}");
        }
        assert_eq!(
            task.to_string(),
            "Order tiles +kitchen @waiting due:2026-12-06"
        );

        task.strip_word("@waiting").unwrap();
        task.strip_word("due").unwrap();
        assert_eq!(task.to_string(), "Order tiles +kitchen");
        task.apply_word("t:2026-12-01").unwrap();
        task.strip_word("t:2026-12-01").unwrap();
        task.strip_word("+kitchen").unwrap();
        assert_eq!(task.to_string(), "Order tiles");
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
