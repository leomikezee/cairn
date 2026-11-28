//! The colors and the styles of the full-screen interface.
//!
//! The interface uses the 16 colors of the terminal, so it follows the
//! theme of the terminal. Without colors, it still marks things with bold,
//! dim, and reversed text.

use cairn_core::pomodoro::Phase;
use cairn_core::task::PROJECT_PREFIX;
use cairn_core::{Date, TaskRef, Word};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use serde::{Deserialize, Serialize};

use super::state::{Row, RowKind};

/// The default color of a `+project` word.
const PROJECT_COLOR: Color = Color::Cyan;
/// The default color of an `@context` word.
const CONTEXT_COLOR: Color = Color::Magenta;
/// The default color of a note and of a folder.
const NOTE_COLOR: Color = Color::Blue;
/// The default color of the priority `A`.
const PRIORITY_A_COLOR: Color = Color::Red;
/// The default color of the priority `B`.
const PRIORITY_B_COLOR: Color = Color::Yellow;
/// The default color of the priority `C`.
const PRIORITY_C_COLOR: Color = Color::Green;
/// The default color of a due date before today.
const OVERDUE_COLOR: Color = Color::LightRed;
/// The default color of a due date of today.
const DUE_TODAY_COLOR: Color = Color::LightYellow;
/// The default color of the border of the pane that has the focus.
const BORDER_COLOR: Color = Color::LightBlue;
/// The default color of a key in the bottom rows.
const KEY_COLOR: Color = Color::LightCyan;
/// The default color of the timer in a work session.
const TIMER_WORK_COLOR: Color = Color::LightMagenta;
/// The default color of the timer in a break.
const TIMER_BREAK_COLOR: Color = Color::LightGreen;
/// The default color of the name of a weekday in a grid of days. The 12
/// colors of the terminal with a hue each have another purpose, and the
/// grays look like plain text. So this color is an orange from the 256
/// colors, which most terminals have.
const WEEKDAY_COLOR: Color = Color::Indexed(208);

/// The colors of the interface. Each color has one purpose, and no two
/// purposes share a color, so a color on the screen always means the same
/// thing. A person can set each color in the `[tui.theme]` table of the
/// config file.
///
/// The things that have no color of their own use bold, dim, underlined,
/// or reversed text. Examples are today in a grid of days and the title of
/// a group.
///
/// The palette is also the `[tui.theme]` table. The name of a field is the
/// name of its setting, and `color_setting` reads and writes each value.
/// A setting that the config file leaves out takes its default color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Palette {
    /// A `+project` word.
    #[serde(with = "color_setting")]
    pub project: Color,
    /// An `@context` word.
    #[serde(with = "color_setting")]
    pub context: Color,
    /// A note and a folder.
    #[serde(with = "color_setting")]
    pub note: Color,
    /// The priority `A`.
    #[serde(with = "color_setting")]
    pub priority_a: Color,
    /// The priority `B`.
    #[serde(with = "color_setting")]
    pub priority_b: Color,
    /// The priority `C`.
    #[serde(with = "color_setting")]
    pub priority_c: Color,
    /// A due date before today.
    #[serde(with = "color_setting")]
    pub overdue: Color,
    /// A due date of today.
    #[serde(with = "color_setting")]
    pub due_today: Color,
    /// The border of the pane that has the focus.
    #[serde(with = "color_setting")]
    pub border: Color,
    /// A key in the bottom rows.
    #[serde(with = "color_setting")]
    pub key: Color,
    /// The timer in a work session.
    #[serde(with = "color_setting")]
    pub timer_work: Color,
    /// The timer in a break.
    #[serde(with = "color_setting")]
    pub timer_break: Color,
    /// The name of a weekday in a grid of days.
    #[serde(with = "color_setting")]
    pub weekday: Color,
}

/// Reads and writes a color as the text of a setting in the config file.
mod color_setting {
    use ratatui::style::Color;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    use super::{color_name, parse_color};

    pub fn serialize<S: Serializer>(color: &Color, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&color_name(*color))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse_color(&text).ok_or_else(|| {
            D::Error::custom(format!(
                "{text:?} is not a color. Use a name such as red or lightblue, a number from \
                 0 to 255, or #rrggbb."
            ))
        })
    }
}

impl Palette {
    /// Returns each color with the name of its setting, in the order of
    /// the config file. The tests use it to compare the colors.
    #[cfg(test)]
    pub fn colors(&self) -> [(&'static str, Color); 13] {
        [
            ("project", self.project),
            ("context", self.context),
            ("note", self.note),
            ("priority_a", self.priority_a),
            ("priority_b", self.priority_b),
            ("priority_c", self.priority_c),
            ("overdue", self.overdue),
            ("due_today", self.due_today),
            ("border", self.border),
            ("key", self.key),
            ("timer_work", self.timer_work),
            ("timer_break", self.timer_break),
            ("weekday", self.weekday),
        ]
    }

    /// Returns the names of two settings that have the same color, if
    /// there are two. The tests use it to check that the default colors
    /// are all different. A person can share a color in the config file.
    #[cfg(test)]
    pub fn shared_color(&self) -> Option<(&'static str, &'static str)> {
        let colors = self.colors();
        colors
            .iter()
            .enumerate()
            .find_map(|(position, (name, color))| {
                colors[..position]
                    .iter()
                    .find(|(_, other)| other == color)
                    .map(|(first, _)| (*first, *name))
            })
    }
}

impl Default for Palette {
    fn default() -> Palette {
        Palette {
            project: PROJECT_COLOR,
            context: CONTEXT_COLOR,
            note: NOTE_COLOR,
            priority_a: PRIORITY_A_COLOR,
            priority_b: PRIORITY_B_COLOR,
            priority_c: PRIORITY_C_COLOR,
            overdue: OVERDUE_COLOR,
            due_today: DUE_TODAY_COLOR,
            border: BORDER_COLOR,
            key: KEY_COLOR,
            timer_work: TIMER_WORK_COLOR,
            timer_break: TIMER_BREAK_COLOR,
            weekday: WEEKDAY_COLOR,
        }
    }
}

/// Reads a color from the text of a setting. The text is the name of one
/// of the 16 colors of the terminal, such as `red` or `lightblue`, a
/// number from 0 to 255 of the 256 colors, or a color as `#rrggbb`.
pub fn parse_color(text: &str) -> Option<Color> {
    text.trim().parse().ok()
}

/// Returns the text of a color for the config file.
pub fn color_name(color: Color) -> String {
    color.to_string().to_lowercase()
}
/// The word that starts a completed line of a todo file.
const COMPLETED_MARK: &str = "x";
/// The character between two words of a line.
const SPACE: char = ' ';
/// The text before a note in a day of the month grid.
const NOTE_ITEM_MARK: char = '#';
/// The end of the line that counts the completed tasks of a day.
const DONE_SUFFIX: &str = " done";

/// The styles of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// True if the interface uses colors.
    color: bool,
    palette: Palette,
}

impl Default for Theme {
    /// The theme with the default colors.
    fn default() -> Theme {
        Theme::new(true, Palette::default())
    }
}

impl Theme {
    pub fn new(color: bool, palette: Palette) -> Theme {
        Theme { color, palette }
    }

    /// Returns a style with a color, or a plain style without colors.
    fn paint(self, color: Color) -> Style {
        if self.color {
            Style::new().fg(color)
        } else {
            Style::new()
        }
    }

    pub fn bold() -> Style {
        Style::new().add_modifier(Modifier::BOLD)
    }

    pub fn dim() -> Style {
        Style::new().add_modifier(Modifier::DIM)
    }

    /// The style of the selected row, the open tab, and the open view.
    pub fn selected() -> Style {
        Style::new().add_modifier(Modifier::REVERSED)
    }

    /// The style of the border of a pane.
    pub fn border(self, focused: bool) -> Style {
        if focused {
            self.paint(self.palette.border).add_modifier(Modifier::BOLD)
        } else {
            Theme::dim()
        }
    }

    /// The style of a key in the bottom rows.
    pub fn key(self) -> Style {
        self.paint(self.palette.key).add_modifier(Modifier::BOLD)
    }

    /// The style of the line about the pomodoro timer. A work session and
    /// a break have different colors.
    pub fn timer(self, text: &str) -> Style {
        if text.starts_with(Phase::Work.name()) {
            self.paint(self.palette.timer_work)
                .add_modifier(Modifier::BOLD)
        } else {
            self.paint(self.palette.timer_break)
                .add_modifier(Modifier::BOLD)
        }
    }

    /// The style of the name of a weekday in a grid of days.
    pub fn weekday(self) -> Style {
        self.paint(self.palette.weekday)
            .add_modifier(Modifier::BOLD)
    }

    /// The style of today in a grid of days. Today has no color of its
    /// own, so it is bold and underlined.
    pub fn today() -> Style {
        Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }

    /// Returns one line of a day of the large month grid, with the style
    /// for its kind: the projects, the journal note, or the completed
    /// tasks. The other lines are plain.
    pub fn day_item(self, text: &str) -> Line<'static> {
        let style = if text.starts_with(PROJECT_PREFIX) {
            self.paint(self.palette.project)
        } else if text.starts_with(NOTE_ITEM_MARK) {
            self.paint(self.palette.note)
        } else if text.ends_with(DONE_SUFFIX) {
            // The completed tasks are dim, as a completed task is in a
            // list.
            Theme::dim()
        } else {
            Style::new()
        };
        Line::styled(text.to_string(), style)
    }

    /// Returns the lines that another program printed, for this theme. The
    /// program has its own colors. Without colors, the lines keep only
    /// their bold, italic, dim, and underlined parts.
    pub fn external(self, mut lines: Vec<Line<'static>>) -> Vec<Line<'static>> {
        if self.color {
            return lines;
        }
        for line in &mut lines {
            line.style = plain(line.style);
            for span in &mut line.spans {
                span.style = plain(span.style);
            }
        }
        lines
    }

    /// Returns the line of a row with the styles for its kind. The list of
    /// a tab and every details pane use this function, so a task, a
    /// project, a context, and a tag look the same in every place.
    pub fn row(self, row: &Row, today: Date, due_keys: &[String]) -> Line<'static> {
        let text = row.text.clone();
        match &row.kind {
            RowKind::Task(..) => self.task(&row.text, today, due_keys),
            RowKind::Project(_) => self.project(&row.text),
            RowKind::Note(_) => Line::styled(text, self.paint(self.palette.note)),
            RowKind::Folder(_) => Line::styled(
                text,
                self.paint(self.palette.note).add_modifier(Modifier::BOLD),
            ),
            RowKind::Title => Line::styled(text, Theme::bold()),
            // A line below a title, such as a pomodoro session, is less
            // important than a task, so it is dim. It can have the text of
            // a task, so its projects and contexts keep their colors.
            RowKind::Heading if text.starts_with(SPACE) => self.faded(&row.text),
            RowKind::Heading => self.text(&row.text, today, due_keys),
        }
    }

    /// Returns the line of a project. Only the name of the project has the
    /// color of a project. The other words, such as the numbers of its
    /// tasks, are dim.
    fn project(self, text: &str) -> Line<'static> {
        let mut spans: Vec<Span<'static>> = Vec::new();
        for (position, word) in text.split(SPACE).enumerate() {
            if position > 0 {
                spans.push(Span::raw(SPACE.to_string()));
            }
            if word.is_empty() {
                continue;
            }
            let style = if word.starts_with(PROJECT_PREFIX) {
                self.paint(self.palette.project)
            } else {
                Theme::dim()
            };
            spans.push(Span::styled(word.to_string(), style));
        }
        Line::from(spans)
    }

    /// Returns a dim line of text. A `+project` and an `@context` keep
    /// their colors.
    pub fn faded(self, text: &str) -> Line<'static> {
        let mut spans: Vec<Span<'static>> = Vec::new();
        for (position, word) in text.split(SPACE).enumerate() {
            if position > 0 {
                spans.push(Span::raw(SPACE.to_string()));
            }
            if !word.is_empty() {
                spans.push(Span::styled(word.to_string(), self.faded_word(word)));
            }
        }
        Line::from(spans)
    }

    /// Returns the style of one word of a dim line: a completed task, or a
    /// line below a title. A project and a context keep their colors, so
    /// that a person can still see where the line belongs. A due date has
    /// no color, because it is not urgent any more.
    fn faded_word(self, word: &str) -> Style {
        let style = match Word::parse(word) {
            Word::Project(_) => self.paint(self.palette.project),
            Word::Context(_) => self.paint(self.palette.context),
            Word::Tag(..) | Word::Plain(_) => Style::new(),
        };
        style.add_modifier(Modifier::DIM)
    }

    /// Returns a line of text with a style for each word. A `+project`, an
    /// `@context`, and a `key:value` tag look as they do in a task.
    ///
    /// A line of the details of a task starts with a label, such as
    /// `contexts` or `tags`, and two or more spaces. The label is dim.
    pub fn text(self, text: &str, today: Date, due_keys: &[String]) -> Line<'static> {
        let label = text
            .split_once(SPACE)
            .is_some_and(|(first, rest)| !first.is_empty() && rest.starts_with(SPACE));
        let mut spans: Vec<Span<'static>> = Vec::new();
        for (position, word) in text.split(SPACE).enumerate() {
            if position > 0 {
                spans.push(Span::raw(SPACE.to_string()));
            }
            if word.is_empty() {
                continue;
            }
            let style = if position == 0 && label {
                Theme::dim()
            } else {
                self.word(word, today, due_keys)
            };
            spans.push(Span::styled(word.to_string(), style));
        }
        Line::from(spans)
    }

    /// Returns the line of a task with a style for each word:
    ///
    /// - The reference, such as `todo:12`, is dim.
    /// - The priority has a color for `A`, `B`, and `C`, and is bold.
    /// - A `+project` and an `@context` each have a color.
    /// - A due date before today and a due date of today have a color.
    ///   Another `key:value` tag is dim.
    /// - A completed task is dim. Its projects and its contexts keep their
    ///   colors.
    pub fn task(self, text: &str, today: Date, due_keys: &[String]) -> Line<'static> {
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut completed = false;
        // The words before the body of the task: the reference, the
        // completion marker, and the priority.
        let mut in_head = true;
        for (position, word) in text.split(SPACE).enumerate() {
            if position > 0 {
                spans.push(Span::raw(SPACE.to_string()));
            }
            if word.is_empty() {
                continue;
            }
            let style = if in_head && word.parse::<TaskRef>().is_ok() {
                Theme::dim()
            } else if in_head && word == COMPLETED_MARK {
                completed = true;
                Theme::dim()
            } else if completed {
                in_head = false;
                self.faded_word(word)
            } else if in_head && priority_of(word).is_some() {
                in_head = false;
                self.priority(priority_of(word))
            } else {
                in_head = false;
                self.word(word, today, due_keys)
            };
            spans.push(Span::styled(word.to_string(), style));
        }
        Line::from(spans)
    }

    fn priority(self, priority: Option<char>) -> Style {
        let style = match priority {
            Some('A') => self.paint(self.palette.priority_a),
            Some('B') => self.paint(self.palette.priority_b),
            Some('C') => self.paint(self.palette.priority_c),
            // A lower priority is still a marker, so it is bold. It is dim
            // so that it is less visible than the first three.
            _ => Theme::dim(),
        };
        style.add_modifier(Modifier::BOLD)
    }

    /// Returns the style of one word of the body of a task.
    fn word(self, word: &str, today: Date, due_keys: &[String]) -> Style {
        // The format decides which words are tags. A time such as 10:30
        // and a link are not tags, so they are plain.
        let (key, value) = match Word::parse(word) {
            Word::Project(_) => return self.paint(self.palette.project),
            Word::Context(_) => return self.paint(self.palette.context),
            Word::Plain(_) => return Style::new(),
            Word::Tag(key, value) => (key, value),
        };
        let due = due_keys
            .iter()
            .any(|due_key| due_key == key)
            .then(|| Date::parse(value))
            .flatten();
        match due {
            Some(date) if date < today => self
                .paint(self.palette.overdue)
                .add_modifier(Modifier::BOLD),
            Some(date) if date == today => self
                .paint(self.palette.due_today)
                .add_modifier(Modifier::BOLD),
            _ => Theme::dim(),
        }
    }
}

/// Returns a style without its colors.
fn plain(style: Style) -> Style {
    Style {
        fg: None,
        bg: None,
        ..style
    }
}

/// Returns the letter of a priority word, such as `A` for `(A)`.
fn priority_of(word: &str) -> Option<char> {
    let mut letters = word.strip_prefix('(')?.strip_suffix(')')?.chars();
    let letter = letters.next().filter(char::is_ascii_uppercase)?;
    letters.next().is_none().then_some(letter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> Date {
        Date::new(2026, 11, 27).unwrap()
    }

    fn due_keys() -> Vec<String> {
        vec!["due".to_string()]
    }

    /// Returns the words of a line with the color and the modifiers of
    /// each one. The spaces between the words are not in the result.
    fn words(line: &Line<'_>) -> Vec<(String, Option<Color>, Modifier)> {
        line.spans
            .iter()
            .filter(|span| !span.content.trim().is_empty())
            .map(|span| {
                (
                    span.content.to_string(),
                    span.style.fg,
                    span.style.add_modifier,
                )
            })
            .collect()
    }

    #[test]
    fn each_part_of_a_task_line_has_its_style() {
        let text =
            "todo:3  (A) Call Bob +kitchen @phone due:2026-11-20 t:2026-12-01 see:https://a.b";
        let line = Theme::default().task(text, today(), &due_keys());
        // The text of the line does not change.
        assert_eq!(line.to_string(), text);
        let bold = Modifier::BOLD;
        let none = Modifier::empty();
        assert_eq!(
            words(&line),
            vec![
                ("todo:3".to_string(), None, Modifier::DIM),
                ("(A)".to_string(), Some(PRIORITY_A_COLOR), bold),
                ("Call".to_string(), None, none),
                ("Bob".to_string(), None, none),
                ("+kitchen".to_string(), Some(PROJECT_COLOR), none),
                ("@phone".to_string(), Some(CONTEXT_COLOR), none),
                // The due date is before today.
                ("due:2026-11-20".to_string(), Some(OVERDUE_COLOR), bold),
                ("t:2026-12-01".to_string(), None, Modifier::DIM),
                ("see:https://a.b".to_string(), None, Modifier::DIM),
            ]
        );
    }

    #[test]
    fn a_due_date_has_a_color_only_when_it_is_near() {
        let theme = Theme::default();
        let color = |text: &str| words(&theme.task(text, today(), &due_keys()))[1].1;
        assert_eq!(color("Pay due:2026-11-26"), Some(OVERDUE_COLOR));
        assert_eq!(color("Pay due:2026-11-27"), Some(DUE_TODAY_COLOR));
        assert_eq!(color("Pay due:2026-11-28"), None);
        // A tag with another key is not a due date, and a value that is
        // not a date has no color.
        assert_eq!(color("Pay t:2026-11-20"), None);
        assert_eq!(color("Pay due:soon"), None);
        // The settings can name another key for the due date.
        let other = vec!["fällig".to_string()];
        let line = theme.task("Zahlen fällig:2026-11-20", today(), &other);
        assert_eq!(words(&line)[1].1, Some(OVERDUE_COLOR));
    }

    #[test]
    fn a_word_with_a_colon_is_a_tag_only_by_the_rules_of_the_format() {
        let line = Theme::default().task(
            "Dentist moved to 10:30 key:value no-space+plus",
            today(),
            &due_keys(),
        );
        let plain = Modifier::empty();
        assert_eq!(
            words(&line),
            vec![
                ("Dentist".to_string(), None, plain),
                ("moved".to_string(), None, plain),
                ("to".to_string(), None, plain),
                // A time is not a tag, because a key starts with a letter.
                ("10:30".to_string(), None, plain),
                ("key:value".to_string(), None, Modifier::DIM),
                // A plus sign inside a word does not make a project.
                ("no-space+plus".to_string(), None, plain),
            ]
        );
        // The same holds in a line of text, such as the text of a task at
        // the top of its details.
        let text = Theme::default().text("Meet at 10:30 key:value", today(), &due_keys());
        assert_eq!(words(&text)[2], ("10:30".to_string(), None, plain));
        assert_eq!(words(&text)[3].2, Modifier::DIM);
    }

    #[test]
    fn a_completed_task_is_dim() {
        let line = Theme::default().task(
            "  todo:1  x 2026-11-27 Call Bob +kitchen @phone due:2026-11-20",
            today(),
            &due_keys(),
        );
        for (word, color, modifier) in words(&line) {
            // The project and the context keep their colors. The due
            // date is before today, and it has no color, because the task
            // is completed.
            let expected = match word.as_str() {
                "+kitchen" => Some(PROJECT_COLOR),
                "@phone" => Some(CONTEXT_COLOR),
                _ => None,
            };
            assert_eq!(color, expected, "{word}");
            assert_eq!(modifier, Modifier::DIM, "{word}");
        }
    }

    #[test]
    fn a_word_that_looks_like_a_marker_in_the_body_is_plain() {
        let theme = Theme::default();
        // The priority and the completion marker count only at the start.
        let line = theme.task("Read (A) and x and todo:1", today(), &due_keys());
        for (word, color, _) in words(&line) {
            assert_eq!(color, None, "{word}");
        }
        // A lone `+` or `@` is not a project or a context, and a link is
        // not a tag.
        let line = theme.task("a + b @ c http://x.y", today(), &due_keys());
        for (word, color, modifier) in words(&line) {
            assert_eq!(color, None, "{word}");
            assert_eq!(modifier, Modifier::empty(), "{word}");
        }
    }

    #[test]
    fn without_colors_the_styles_keep_bold_and_dim() {
        let line = Theme::new(false, Palette::default()).task(
            "todo:3  (A) Call +kitchen due:2026-11-20",
            today(),
            &due_keys(),
        );
        let found = words(&line);
        assert!(found.iter().all(|(_, color, _)| color.is_none()));
        assert_eq!(found[0].2, Modifier::DIM);
        assert_eq!(found[1].2, Modifier::BOLD);
        assert_eq!(found[4].2, Modifier::BOLD);
        assert_eq!(Theme::new(false, Palette::default()).key().fg, None);
        assert_eq!(Theme::default().key().fg, Some(KEY_COLOR));
    }

    #[test]
    fn the_lines_of_another_program_have_no_colors_when_the_colors_are_off() {
        let lines = vec![Line::from(vec![
            Span::styled("red", Style::new().fg(Color::Red).bg(Color::Black)),
            Span::styled(
                " bold",
                Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD),
            ),
        ])
        .style(Style::new().fg(Color::Green))];
        let rendered = Theme::new(false, Palette::default()).external(lines.clone());
        // The words stay, and no part has a color. The bold part is still
        // bold.
        assert_eq!(rendered[0].to_string(), "red bold");
        assert_eq!((rendered[0].style.fg, rendered[0].style.bg), (None, None));
        for span in &rendered[0].spans {
            assert_eq!((span.style.fg, span.style.bg), (None, None), "{span:?}");
        }
        assert_eq!(rendered[0].spans[1].style.add_modifier, Modifier::BOLD);
        // With colors, the lines are as the program printed them.
        assert_eq!(Theme::default().external(lines.clone()), lines);
    }

    #[test]
    fn no_color_has_two_purposes() {
        // Each default color has one purpose.
        let palette = Palette::default();
        assert_eq!(palette.shared_color(), None);
        let colors = palette.colors();
        for (position, (name, color)) in colors.iter().enumerate() {
            for (other_name, other) in &colors[position + 1..] {
                assert_ne!(color, other, "{name} and {other_name}");
            }
        }

        // Every place that uses a color uses the color of one purpose.
        // The styles without a purpose of their own have no color.
        let theme = Theme::default();
        assert_eq!(theme.border(true).fg, Some(BORDER_COLOR));
        assert_eq!(theme.border(false).fg, None);
        assert_eq!(theme.key().fg, Some(KEY_COLOR));
        assert_eq!(theme.timer("work 10:00").fg, Some(TIMER_WORK_COLOR));
        assert_eq!(theme.timer("long-break 10:00").fg, Some(TIMER_BREAK_COLOR));
        assert_eq!(theme.weekday().fg, Some(WEEKDAY_COLOR));
        assert_eq!(Theme::today().fg, None);
        assert_eq!(Theme::selected().fg, None);
        assert_eq!(Theme::bold().fg, None);
        assert_eq!(Theme::dim().fg, None);
        let color = |text: &str| words(&theme.task(text, today(), &due_keys()))[0].1;
        assert_eq!(color("(A) Call"), Some(PRIORITY_A_COLOR));
        assert_eq!(color("(B) Call"), Some(PRIORITY_B_COLOR));
        assert_eq!(color("(C) Call"), Some(PRIORITY_C_COLOR));
        assert_eq!(color("(D) Call"), None);
        assert_eq!(color("due:2026-11-20"), Some(OVERDUE_COLOR));
        assert_eq!(color("due:2026-11-27"), Some(DUE_TODAY_COLOR));

        // A person can give two purposes one color in the config file.
        // The check finds the two settings.
        let shared = Palette {
            key: PROJECT_COLOR,
            ..Palette::default()
        };
        assert_eq!(shared.shared_color(), Some(("project", "key")));
    }

    #[test]
    fn a_palette_changes_the_colors() {
        let palette = Palette {
            project: Color::LightGreen,
            priority_a: Color::Rgb(255, 0, 128),
            ..Palette::default()
        };
        let line = Theme::new(true, palette).task("(A) Call +kitchen @phone", today(), &due_keys());
        let found = words(&line);
        assert_eq!(found[0].1, Some(Color::Rgb(255, 0, 128)));
        assert_eq!(found[2].1, Some(Color::LightGreen));
        // A color that the palette does not change keeps its default.
        assert_eq!(found[3].1, Some(CONTEXT_COLOR));
    }

    #[test]
    fn reads_and_writes_the_text_of_a_color() {
        assert_eq!(parse_color("red"), Some(Color::Red));
        assert_eq!(parse_color(" LightBlue "), Some(Color::LightBlue));
        assert_eq!(parse_color("#ff0080"), Some(Color::Rgb(255, 0, 128)));
        assert_eq!(parse_color("208"), Some(Color::Indexed(208)));
        assert_eq!(parse_color("no such color"), None);
        // The text of each default color reads back as the same color.
        for (name, color) in Palette::default().colors() {
            assert_eq!(parse_color(&color_name(color)), Some(color), "{name}");
        }
        assert_eq!(color_name(Color::Cyan), "cyan");
    }

    #[test]
    fn rows_and_day_lines_have_the_style_of_their_kind() {
        let theme = Theme::default();
        let row = |text: &str, kind: RowKind| Row {
            text: text.to_string(),
            kind,
        };
        let line = |row: &Row| theme.row(row, today(), &due_keys());
        // Only the name of a project has the color of a project.
        let project = line(&row(
            "+kitchen  2 open, 1 next",
            RowKind::Project("kitchen".into()),
        ));
        let found = words(&project);
        assert_eq!(
            found[0],
            (
                "+kitchen".to_string(),
                Some(PROJECT_COLOR),
                Modifier::empty()
            )
        );
        for (word, color, modifier) in &found[1..] {
            assert_eq!((*color, *modifier), (None, Modifier::DIM), "{word}");
        }

        assert_eq!(
            line(&row("plan  Plan", RowKind::Note(0))).style.fg,
            Some(NOTE_COLOR)
        );
        // The title of a group is bold.
        assert_eq!(
            line(&row("Due: 2", RowKind::Title)).style.add_modifier,
            Modifier::BOLD
        );
        // A task has the same styles in a list and in a details pane, also
        // below a title, where it starts with spaces.
        let task = line(&row(
            "  todo:1  (D) Call +kitchen @phone t:2026-12-01",
            RowKind::Task(cairn_core::ListKind::Todo, 0),
        ));
        assert_eq!(
            words(&task),
            vec![
                ("todo:1".to_string(), None, Modifier::DIM),
                // A priority below C is bold and dim.
                ("(D)".to_string(), None, Modifier::BOLD | Modifier::DIM),
                ("Call".to_string(), None, Modifier::empty()),
                (
                    "+kitchen".to_string(),
                    Some(PROJECT_COLOR),
                    Modifier::empty()
                ),
                ("@phone".to_string(), Some(CONTEXT_COLOR), Modifier::empty()),
                ("t:2026-12-01".to_string(), None, Modifier::DIM),
            ]
        );
        // A line of the details of a task has a dim label, and its words
        // have the styles of a task.
        let contexts = line(&row("contexts  @phone @home", RowKind::Heading));
        assert_eq!(
            words(&contexts),
            vec![
                ("contexts".to_string(), None, Modifier::DIM),
                ("@phone".to_string(), Some(CONTEXT_COLOR), Modifier::empty()),
                ("@home".to_string(), Some(CONTEXT_COLOR), Modifier::empty()),
            ]
        );
        let tags = line(&row("tags      due:2026-11-20 rec:1w", RowKind::Heading));
        assert_eq!(words(&tags)[1].1, Some(OVERDUE_COLOR));
        assert_eq!(words(&tags)[2].2, Modifier::DIM);
        // The text of a task has no label, so its first word is not dim.
        let body = line(&row("Call Bob +kitchen", RowKind::Heading));
        assert_eq!(words(&body)[0].2, Modifier::empty());
        assert_eq!(words(&body)[2].1, Some(PROJECT_COLOR));
        // A line below a title, such as a pomodoro session, is dim. It has
        // the text of a task, so its project and its context keep their
        // colors.
        let session = line(&row(
            "  2026-11-27 09:00 25m Call Bob +kitchen @phone",
            RowKind::Heading,
        ));
        assert_eq!(
            session.to_string(),
            "  2026-11-27 09:00 25m Call Bob +kitchen @phone"
        );
        for (word, color, modifier) in words(&session) {
            let expected = match word.as_str() {
                "+kitchen" => Some(PROJECT_COLOR),
                "@phone" => Some(CONTEXT_COLOR),
                _ => None,
            };
            assert_eq!(color, expected, "{word}");
            assert_eq!(modifier, Modifier::DIM, "{word}");
        }

        assert_eq!(
            theme.day_item("+garden +kitchen").style.fg,
            Some(PROJECT_COLOR)
        );
        assert_eq!(theme.day_item("# Friday").style.fg, Some(NOTE_COLOR));
        // The lines without a color of their own have none. The count of
        // the completed tasks is dim.
        assert_eq!(theme.day_item("2 done").style.fg, None);
        assert_eq!(theme.day_item("2 done").style.add_modifier, Modifier::DIM);
        assert_eq!(theme.day_item("4 pomodoros").style.fg, None);
        assert_eq!(theme.day_item("3 tasks").style.fg, None);
        assert_eq!(theme.timer("work 18:42").fg, Some(TIMER_WORK_COLOR));
        assert_eq!(theme.timer("short-break 04:10").fg, Some(TIMER_BREAK_COLOR));
    }
}
