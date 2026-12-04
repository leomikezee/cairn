//! The colors and the styles of the full-screen interface.
//!
//! Without a preset, the interface uses the 16 colors of the terminal, so
//! it follows the theme of the terminal. A preset, such as Catppuccin
//! Mocha, sets colors of a known theme. Without colors, the interface still
//! marks things with bold, dim, and reversed text.

use cairn_core::pomodoro::Phase;
use cairn_core::task::word_kind;
use cairn_core::task::PROJECT_PREFIX;
use cairn_core::{Date, PartKind, TagKeys, Task, TaskRef};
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

/// The colors of the interface, one for each purpose. The colors of a line
/// of a task are all different, so that each one means one thing there.
/// Without a preset, and in the presets with enough colors, no two
/// purposes share a color at all. A [`Preset`] gives every color, and the
/// `[tui.theme]` table of the config file can change each one, see
/// [`ThemeSettings`].
///
/// The things that have no color of their own use bold, dim, underlined,
/// or reversed text. Examples are today in a grid of days and the title of
/// a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// A `+project` word.
    pub project: Color,
    /// An `@context` word.
    pub context: Color,
    /// A note and a folder.
    pub note: Color,
    /// The priority `A`.
    pub priority_a: Color,
    /// The priority `B`.
    pub priority_b: Color,
    /// The priority `C`.
    pub priority_c: Color,
    /// A due date before today.
    pub overdue: Color,
    /// A due date of today.
    pub due_today: Color,
    /// The border of the pane that has the focus.
    pub border: Color,
    /// A key in the bottom rows.
    pub key: Color,
    /// The timer in a work session.
    pub timer_work: Color,
    /// The timer in a break.
    pub timer_break: Color,
    /// The name of a weekday in a grid of days.
    pub weekday: Color,
}

/// The colors without a preset. They are the 16 colors of the terminal, so
/// they follow the theme of the terminal.
const TERMINAL: Palette = Palette {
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
};

/// Returns a color from its `0xrrggbb` value.
const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// The accent colors of one flavor of Catppuccin, by their names in the
/// palette of Catppuccin. Rosewater, the one accent without a purpose here,
/// is left out.
struct Catppuccin {
    flamingo: u32,
    pink: u32,
    mauve: u32,
    red: u32,
    maroon: u32,
    peach: u32,
    yellow: u32,
    green: u32,
    teal: u32,
    sky: u32,
    sapphire: u32,
    blue: u32,
    lavender: u32,
}

/// The four flavors of Catppuccin, from
/// <https://github.com/catppuccin/palette>.
const LATTE: Catppuccin = Catppuccin {
    flamingo: 0xdd7878,
    pink: 0xea76cb,
    mauve: 0x8839ef,
    red: 0xd20f39,
    maroon: 0xe64553,
    peach: 0xfe640b,
    yellow: 0xdf8e1d,
    green: 0x40a02b,
    teal: 0x179299,
    sky: 0x04a5e5,
    sapphire: 0x209fb5,
    blue: 0x1e66f5,
    lavender: 0x7287fd,
};
const FRAPPE: Catppuccin = Catppuccin {
    flamingo: 0xeebebe,
    pink: 0xf4b8e4,
    mauve: 0xca9ee6,
    red: 0xe78284,
    maroon: 0xea999c,
    peach: 0xef9f76,
    yellow: 0xe5c890,
    green: 0xa6d189,
    teal: 0x81c8be,
    sky: 0x99d1db,
    sapphire: 0x85c1dc,
    blue: 0x8caaee,
    lavender: 0xbabbf1,
};
const MACCHIATO: Catppuccin = Catppuccin {
    flamingo: 0xf0c6c6,
    pink: 0xf5bde6,
    mauve: 0xc6a0f6,
    red: 0xed8796,
    maroon: 0xee99a0,
    peach: 0xf5a97f,
    yellow: 0xeed49f,
    green: 0xa6da95,
    teal: 0x8bd5ca,
    sky: 0x91d7e3,
    sapphire: 0x7dc4e4,
    blue: 0x8aadf4,
    lavender: 0xb7bdf8,
};
const MOCHA: Catppuccin = Catppuccin {
    flamingo: 0xf2cdcd,
    pink: 0xf5c2e7,
    mauve: 0xcba6f7,
    red: 0xf38ba8,
    maroon: 0xeba0ac,
    peach: 0xfab387,
    yellow: 0xf9e2af,
    green: 0xa6e3a1,
    teal: 0x94e2d5,
    sky: 0x89dceb,
    sapphire: 0x74c7ec,
    blue: 0x89b4fa,
    lavender: 0xb4befe,
};

impl Catppuccin {
    /// Returns the colors of the interface for this flavor. Each purpose
    /// has its own accent.
    const fn palette(&self) -> Palette {
        Palette {
            project: rgb(self.teal),
            context: rgb(self.mauve),
            note: rgb(self.blue),
            priority_a: rgb(self.red),
            priority_b: rgb(self.yellow),
            priority_c: rgb(self.green),
            overdue: rgb(self.maroon),
            due_today: rgb(self.peach),
            border: rgb(self.lavender),
            key: rgb(self.sapphire),
            timer_work: rgb(self.pink),
            timer_break: rgb(self.sky),
            weekday: rgb(self.flamingo),
        }
    }
}

/// The accent colors of Solarized, from
/// <https://ethanschoonover.com/solarized/>. Solarized uses the same
/// accents on a dark and on a light background.
const SOLARIZED_YELLOW: u32 = 0xb58900;
const SOLARIZED_ORANGE: u32 = 0xcb4b16;
const SOLARIZED_RED: u32 = 0xdc322f;
const SOLARIZED_MAGENTA: u32 = 0xd33682;
const SOLARIZED_VIOLET: u32 = 0x6c71c4;
const SOLARIZED_BLUE: u32 = 0x268bd2;
const SOLARIZED_CYAN: u32 = 0x2aa198;
const SOLARIZED_GREEN: u32 = 0x859900;
/// The tone of Solarized for emphasized text on a dark background, base1.
const SOLARIZED_DARK_EMPHASIS: u32 = 0x93a1a1;
/// The tone of Solarized for emphasized text on a light background, base01.
const SOLARIZED_LIGHT_EMPHASIS: u32 = 0x586e75;

/// Returns the colors of Solarized. Solarized has 8 accents for the 13
/// purposes, so the purposes that never show on the same line share them.
/// `emphasis` is the tone for emphasized text on the background, which
/// the names of the weekdays use.
const fn solarized(emphasis: u32) -> Palette {
    Palette {
        project: rgb(SOLARIZED_CYAN),
        context: rgb(SOLARIZED_MAGENTA),
        note: rgb(SOLARIZED_BLUE),
        priority_a: rgb(SOLARIZED_RED),
        priority_b: rgb(SOLARIZED_YELLOW),
        priority_c: rgb(SOLARIZED_GREEN),
        overdue: rgb(SOLARIZED_ORANGE),
        due_today: rgb(SOLARIZED_VIOLET),
        border: rgb(SOLARIZED_BLUE),
        key: rgb(SOLARIZED_CYAN),
        timer_work: rgb(SOLARIZED_MAGENTA),
        timer_break: rgb(SOLARIZED_GREEN),
        weekday: rgb(emphasis),
    }
}

/// The colors of Gruvbox on a dark background, from
/// <https://github.com/morhetz/gruvbox>. The bright accents mark the
/// things in a task, and the neutral accents mark the parts of the screen.
const GRUVBOX_DARK: Palette = Palette {
    // Bright aqua, purple, and blue.
    project: rgb(0x8ec07c),
    context: rgb(0xd3869b),
    note: rgb(0x83a598),
    // Bright red, yellow, and green.
    priority_a: rgb(0xfb4934),
    priority_b: rgb(0xfabd2f),
    priority_c: rgb(0xb8bb26),
    // Bright orange and neutral yellow.
    overdue: rgb(0xfe8019),
    due_today: rgb(0xd79921),
    // Neutral blue, aqua, purple, green, and orange.
    border: rgb(0x458588),
    key: rgb(0x689d6a),
    timer_work: rgb(0xb16286),
    timer_break: rgb(0x98971a),
    weekday: rgb(0xd65d0e),
};

/// The colors of Gruvbox on a light background. The faded accents mark the
/// things in a task, and the neutral accents mark the parts of the screen.
const GRUVBOX_LIGHT: Palette = Palette {
    // Faded aqua, purple, and blue.
    project: rgb(0x427b58),
    context: rgb(0x8f3f71),
    note: rgb(0x076678),
    // Faded red, yellow, and green.
    priority_a: rgb(0x9d0006),
    priority_b: rgb(0xb57614),
    priority_c: rgb(0x79740e),
    // Neutral red and faded orange.
    overdue: rgb(0xcc241d),
    due_today: rgb(0xaf3a03),
    // Neutral blue, aqua, purple, green, and orange.
    border: rgb(0x458588),
    key: rgb(0x689d6a),
    timer_work: rgb(0xb16286),
    timer_break: rgb(0x98971a),
    weekday: rgb(0xd65d0e),
};

/// The colors of Nord, from <https://www.nordtheme.com/docs/colors-and-palettes>.
/// Nord has 9 accents for the 13 purposes, so the purposes that never show
/// on the same line share them.
const NORD: Palette = Palette {
    // nord8, nord9, and nord10 from Frost.
    project: rgb(0x88c0d0),
    context: rgb(0x81a1c1),
    note: rgb(0x5e81ac),
    // nord11, nord13, and nord14 from Aurora.
    priority_a: rgb(0xbf616a),
    priority_b: rgb(0xebcb8b),
    priority_c: rgb(0xa3be8c),
    // nord12 and nord15 from Aurora.
    overdue: rgb(0xd08770),
    due_today: rgb(0xb48ead),
    // nord8 is the main accent of Nord.
    border: rgb(0x88c0d0),
    // nord7 from Frost.
    key: rgb(0x8fbcbb),
    timer_work: rgb(0xb48ead),
    timer_break: rgb(0xa3be8c),
    weekday: rgb(0xd08770),
};

/// The colors of Dracula, from <https://draculatheme.com/contribute>.
/// Dracula has 7 accents for the 13 purposes, so the purposes that never
/// show on the same line share them.
const DRACULA: Palette = Palette {
    // Cyan and purple.
    project: rgb(0x8be9fd),
    context: rgb(0xbd93f9),
    note: rgb(0xbd93f9),
    // Red, yellow, and green.
    priority_a: rgb(0xff5555),
    priority_b: rgb(0xf1fa8c),
    priority_c: rgb(0x50fa7b),
    // Pink and orange.
    overdue: rgb(0xff79c6),
    due_today: rgb(0xffb86c),
    // Purple is the main accent of Dracula.
    border: rgb(0xbd93f9),
    key: rgb(0x8be9fd),
    timer_work: rgb(0xff79c6),
    timer_break: rgb(0x50fa7b),
    weekday: rgb(0xffb86c),
};

/// A set of colors from a known theme. A preset sets only the colors of
/// the text. The background stays the one of the terminal, so a preset
/// looks right on a terminal with the same theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    CatppuccinLatte,
    CatppuccinFrappe,
    CatppuccinMacchiato,
    CatppuccinMocha,
    SolarizedDark,
    SolarizedLight,
    GruvboxDark,
    GruvboxLight,
    Nord,
    Dracula,
}

impl Preset {
    /// Every preset, in the order of the documentation.
    #[cfg(test)]
    pub const ALL: [Preset; 10] = [
        Preset::CatppuccinLatte,
        Preset::CatppuccinFrappe,
        Preset::CatppuccinMacchiato,
        Preset::CatppuccinMocha,
        Preset::SolarizedDark,
        Preset::SolarizedLight,
        Preset::GruvboxDark,
        Preset::GruvboxLight,
        Preset::Nord,
        Preset::Dracula,
    ];

    pub fn palette(self) -> Palette {
        match self {
            Preset::CatppuccinLatte => LATTE.palette(),
            Preset::CatppuccinFrappe => FRAPPE.palette(),
            Preset::CatppuccinMacchiato => MACCHIATO.palette(),
            Preset::CatppuccinMocha => MOCHA.palette(),
            Preset::SolarizedDark => solarized(SOLARIZED_DARK_EMPHASIS),
            Preset::SolarizedLight => solarized(SOLARIZED_LIGHT_EMPHASIS),
            Preset::GruvboxDark => GRUVBOX_DARK,
            Preset::GruvboxLight => GRUVBOX_LIGHT,
            Preset::Nord => NORD,
            Preset::Dracula => DRACULA,
        }
    }
}

/// The `[tui.theme]` table of the config file: a preset, and a color for
/// each purpose that the person changes. A color that the table sets wins
/// over the color of the preset. Without a preset, the colors are the 16
/// colors of the terminal. The name of a field is the name of its setting,
/// and `color_setting` reads and writes each value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub project: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub context: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub note: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub priority_a: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub priority_b: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub priority_c: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub overdue: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub due_today: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub border: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub key: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub timer_work: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub timer_break: Option<Color>,
    #[serde(with = "color_setting", skip_serializing_if = "Option::is_none")]
    pub weekday: Option<Color>,
}

impl ThemeSettings {
    /// Returns the colors of the preset, with the colors that the table
    /// sets in their places.
    pub fn palette(&self) -> Palette {
        let base = self.preset.map_or(TERMINAL, Preset::palette);
        Palette {
            project: self.project.unwrap_or(base.project),
            context: self.context.unwrap_or(base.context),
            note: self.note.unwrap_or(base.note),
            priority_a: self.priority_a.unwrap_or(base.priority_a),
            priority_b: self.priority_b.unwrap_or(base.priority_b),
            priority_c: self.priority_c.unwrap_or(base.priority_c),
            overdue: self.overdue.unwrap_or(base.overdue),
            due_today: self.due_today.unwrap_or(base.due_today),
            border: self.border.unwrap_or(base.border),
            key: self.key.unwrap_or(base.key),
            timer_work: self.timer_work.unwrap_or(base.timer_work),
            timer_break: self.timer_break.unwrap_or(base.timer_break),
            weekday: self.weekday.unwrap_or(base.weekday),
        }
    }
}

/// Reads and writes a color as the text of a setting in the config file.
/// The settings leave out a color that the table does not set, so
/// `serialize` gets only a color that is there.
mod color_setting {
    use ratatui::style::Color;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    use super::{color_name, parse_color};

    pub fn serialize<S: Serializer>(
        color: &Option<Color>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match color {
            Some(color) => serializer.serialize_str(&color_name(*color)),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Color>, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse_color(&text).map(Some).ok_or_else(|| {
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
    /// The colors without a preset: the 16 colors of the terminal.
    fn default() -> Palette {
        TERMINAL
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
    /// The style of an error in the status line. It has the color of a
    /// task that is overdue. Without colors it is still bold, and the
    /// status line puts a mark before it.
    pub fn error(self) -> Style {
        self.paint(self.palette.overdue)
            .add_modifier(Modifier::BOLD)
    }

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
        styled_words(text, |_, word| {
            if word.starts_with(PROJECT_PREFIX) {
                self.paint(self.palette.project)
            } else {
                Theme::dim()
            }
        })
    }

    /// Returns a dim line of text. A `+project` and an `@context` keep
    /// their colors.
    pub fn faded(self, text: &str) -> Line<'static> {
        styled_words(text, |_, word| self.faded_word(word))
    }

    /// Returns the style of one word of a dim line: a completed task, or a
    /// line below a title. A project and a context keep their colors, so
    /// that a person can still see where the line belongs. A due date has
    /// no color, because it is not urgent any more.
    fn faded_word(self, word: &str) -> Style {
        self.faded_part(word_kind(word, &TagKeys::default()))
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
        styled_words(text, |position, word| {
            if position == 0 && label {
                Theme::dim()
            } else {
                self.word(word, today, due_keys)
            }
        })
    }

    /// Returns the line of a row of a task with a style for each part. The
    /// row can start with spaces and the reference, such as `todo:12`,
    /// which is dim. [`Task::parts`] of `cairn-core` says what each part of
    /// the rest is, as it does for every front end:
    ///
    /// - The priority has a color for `A`, `B`, and `C`, and is bold.
    /// - A `+project` and an `@context` each have a color.
    /// - A due date before today and a due date of today have a color.
    ///   Another `key:value` tag is dim.
    /// - A completed task is dim. Its projects and its contexts keep their
    ///   colors.
    pub fn task(self, text: &str, today: Date, due_keys: &[String]) -> Line<'static> {
        let start = task_line_start(text);
        let mut spans = styled_words(&text[..start], |_, _| Theme::dim()).spans;
        let keys = TagKeys {
            due: due_keys.to_vec(),
            ..TagKeys::default()
        };
        let task = Task::parse(&text[start..]);
        let completed = task.is_completed();
        for part in task.parts(&keys) {
            let style = if completed {
                self.faded_part(part.kind)
            } else {
                self.part(part.kind, today)
            };
            spans.push(Span::styled(part.text, style));
        }
        Line::from(spans)
    }

    /// Returns the style of one part of an open task.
    fn part(self, kind: PartKind, today: Date) -> Style {
        match kind {
            // A date at the start of a line is plain, as other text is.
            PartKind::Space | PartKind::Text | PartKind::Date | PartKind::CompletionMark => {
                Style::new()
            }
            PartKind::Priority(letter) => self.priority(Some(letter)),
            PartKind::Project => self.paint(self.palette.project),
            PartKind::Context => self.paint(self.palette.context),
            PartKind::Due(date) if date < today => self
                .paint(self.palette.overdue)
                .add_modifier(Modifier::BOLD),
            PartKind::Due(date) if date == today => self
                .paint(self.palette.due_today)
                .add_modifier(Modifier::BOLD),
            PartKind::Due(_) | PartKind::Tag => Theme::dim(),
        }
    }

    /// Returns the style of one part of a completed task, or of a line below
    /// a title. A project and a context keep their colors, so that a person
    /// can still see where the line belongs. A due date has no color,
    /// because it is not urgent any more.
    fn faded_part(self, kind: PartKind) -> Style {
        let style = match kind {
            PartKind::Space => return Style::new(),
            PartKind::Project => self.paint(self.palette.project),
            PartKind::Context => self.paint(self.palette.context),
            _ => Style::new(),
        };
        style.add_modifier(Modifier::DIM)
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

    /// Returns the style of one word of a line of text, as the word would
    /// have in the body of a task. The format decides which words are tags,
    /// so a time such as 10:30 and a link are plain.
    fn word(self, word: &str, today: Date, due_keys: &[String]) -> Style {
        let keys = TagKeys {
            due: due_keys.to_vec(),
            ..TagKeys::default()
        };
        self.part(word_kind(word, &keys), today)
    }
}

/// Returns the position in the text of a task row where the line of the
/// task starts: after the spaces at the start and after the reference, such
/// as `todo:12`, if the row has one.
fn task_line_start(text: &str) -> usize {
    let after_indent = text.trim_start_matches(SPACE);
    let indent = text.len() - after_indent.len();
    match after_indent.split_once(SPACE) {
        Some((first, rest)) if first.parse::<TaskRef>().is_ok() => {
            text.len() - rest.trim_start_matches(SPACE).len()
        }
        _ => indent,
    }
}

/// Returns a line with a style for each word of a text. `style` gets the
/// position of a word and the word. One space separates two words, and the
/// line keeps every space of the text, so that the columns of a row stay
/// where they are.
fn styled_words(text: &str, mut style: impl FnMut(usize, &str) -> Style) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (position, word) in text.split(SPACE).enumerate() {
        if position > 0 {
            spans.push(Span::raw(SPACE.to_string()));
        }
        // Two spaces in the text give an empty word between them.
        if !word.is_empty() {
            spans.push(Span::styled(word.to_string(), style(position, word)));
        }
    }
    Line::from(spans)
}

/// Returns a style without its colors.
fn plain(style: Style) -> Style {
    Style {
        fg: None,
        bg: None,
        ..style
    }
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
    fn each_preset_keeps_the_colors_of_a_task_line_apart() {
        for preset in Preset::ALL {
            let palette = preset.palette();
            // The colors that can show on one line of a task are all
            // different.
            let line = [
                palette.project,
                palette.context,
                palette.priority_a,
                palette.priority_b,
                palette.priority_c,
                palette.overdue,
                palette.due_today,
            ];
            for (position, color) in line.iter().enumerate() {
                assert!(!line[..position].contains(color), "{preset:?}: {color:?}");
            }
            assert_ne!(palette.timer_work, palette.timer_break, "{preset:?}");
            // A preset sets colors of its theme, never the colors that the
            // terminal decides.
            for (name, color) in palette.colors() {
                assert!(matches!(color, Color::Rgb(..)), "{preset:?} {name}");
            }
        }
        // The themes with enough accents give each purpose its own color.
        for preset in [
            Preset::CatppuccinLatte,
            Preset::CatppuccinFrappe,
            Preset::CatppuccinMacchiato,
            Preset::CatppuccinMocha,
            Preset::GruvboxDark,
            Preset::GruvboxLight,
        ] {
            assert_eq!(preset.palette().shared_color(), None, "{preset:?}");
        }
        // The two Solarized presets differ in the tone for emphasis.
        assert_ne!(
            Preset::SolarizedDark.palette(),
            Preset::SolarizedLight.palette()
        );
        assert_eq!(Preset::CatppuccinMocha.palette().project, rgb(0x94e2d5));
    }

    #[test]
    fn a_color_of_the_table_wins_over_the_preset() {
        let mocha = Preset::CatppuccinMocha.palette();
        let settings = ThemeSettings {
            preset: Some(Preset::CatppuccinMocha),
            project: Some(Color::Red),
            ..ThemeSettings::default()
        };
        let palette = settings.palette();
        assert_eq!(palette.project, Color::Red);
        // The other colors come from the preset.
        assert_eq!(palette.context, mocha.context);
        assert_eq!(palette.weekday, mocha.weekday);
        // Without a preset, the colors are the 16 colors of the terminal.
        assert_eq!(ThemeSettings::default().palette(), TERMINAL);
        assert_eq!(Palette::default(), TERMINAL);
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
