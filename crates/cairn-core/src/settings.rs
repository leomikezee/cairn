//! The settings of a vault, in `cairn.toml` in the vault root. The file
//! syncs with the vault, so every device and every front end shows the same
//! views, uses the same pomodoro lengths, and shows the same calendar.
//!
//! A setting that the file leaves out takes its default, and a missing file
//! means the defaults. A setting that Cairn does not know is an error, so
//! that a misspelled name does not go unnoticed.
//!
//! The settings that belong to one device, such as the editor and the
//! colors of a terminal, are not here. Each front end keeps them.

use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::pomodoro::Lengths;
use crate::storage::Storage;
use crate::task::{CONTEXT_PREFIX, TAG_SEPARATOR};
use crate::vault::{Hide, Rules};

/// The name of the settings file in the vault root.
pub const SETTINGS_FILE: &str = "cairn.toml";

/// The two settings of one view. A field that the file does not set is
/// `None` and takes the default of the view from [`Rules::standard`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// The contexts that hide a task from the view, with or without the
    /// `@`.
    pub hide_contexts: Option<Vec<String>>,
    /// The keys of the tags that hide a task from the view, with or without
    /// the `:`. A tag with a date as its value hides the task until that
    /// date. A tag with any other value hides the task always.
    pub hide_tags: Option<Vec<String>>,
}

impl View {
    /// Returns the rules of the view. `defaults` holds the rules of the view
    /// when the file does not set them.
    fn hide(&self, defaults: &Hide) -> Hide {
        Hide {
            contexts: names(&self.hide_contexts, &defaults.contexts)
                .iter()
                .map(|name| name.trim_start_matches(CONTEXT_PREFIX).to_string())
                .filter(|name| !name.is_empty())
                .collect(),
            tags: names(&self.hide_tags, &defaults.tags)
                .iter()
                .map(|key| key.trim_end_matches(TAG_SEPARATOR).to_string())
                .filter(|key| !key.is_empty())
                .collect(),
        }
    }

    /// Returns the view with the default in every field that is not set.
    fn with_defaults(&self, defaults: &Hide) -> View {
        View {
            hide_contexts: Some(names(&self.hide_contexts, &defaults.contexts)),
            hide_tags: Some(names(&self.hide_tags, &defaults.tags)),
        }
    }
}

/// Returns the names that a field sets, trimmed. Returns the defaults if the
/// field is not set.
fn names(field: &Option<Vec<String>>, defaults: &[String]) -> Vec<String> {
    match field {
        Some(names) => names.iter().map(|name| name.trim().to_string()).collect(),
        None => defaults.to_vec(),
    }
}

/// The lengths of the pomodoro phases. A setting that the file leaves out
/// takes the value of the pomodoro technique.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pomo {
    /// The length of a work session in minutes. The default is 25. A
    /// length of 0 is not valid, so the type of each length refuses it when
    /// Cairn reads the file.
    pub work: NonZeroU32,
    /// The length of a short break in minutes. The default is 5.
    pub short_break: NonZeroU32,
    /// The length of a long break in minutes. The default is 15.
    pub long_break: NonZeroU32,
    /// A long break follows this number of work sessions. The default is 4.
    /// With 0, every break is short.
    pub long_break_every: u32,
}

impl Default for Pomo {
    fn default() -> Pomo {
        let lengths = Lengths::default();
        // No default length is 0, so the other value is never used.
        let minutes = |length| NonZeroU32::new(length).unwrap_or(NonZeroU32::MIN);
        Pomo {
            work: minutes(lengths.work),
            short_break: minutes(lengths.short_break),
            long_break: minutes(lengths.long_break),
            long_break_every: lengths.long_break_every,
        }
    }
}

/// The settings of the calendar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Calendar {
    /// True if a calendar shows the 干支 calendar in place of the Gregorian
    /// month and year. The default is false.
    pub ganzhi: bool,
}

/// The settings of a vault.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default)]
    pub calendar: Calendar,
    #[serde(default)]
    pub pomo: Pomo,
    /// What the next actions hide.
    #[serde(default)]
    pub next: View,
    /// What a plain list of tasks hides.
    #[serde(default)]
    pub list: View,
    /// What the agenda hides.
    #[serde(default)]
    pub agenda: View,
}

impl Settings {
    /// Reads the settings from their text.
    pub fn parse(text: &str) -> Result<Settings> {
        toml::from_str(text).map_err(|error| Error::BadSettings(error.to_string()))
    }

    /// Reads the settings file of the vault. Returns the defaults if the
    /// file does not exist.
    pub fn load<S: Storage + ?Sized>(storage: &S) -> Result<Settings> {
        match storage.read(SETTINGS_FILE)? {
            Some(text) => Settings::parse(&text),
            None => Ok(Settings::default()),
        }
    }

    /// Returns the rules of every view.
    pub fn rules(&self) -> Rules {
        let standard = Rules::standard();
        Rules {
            next: self.next.hide(&standard.next),
            list: self.list.hide(&standard.list),
            agenda: self.agenda.hide(&standard.agenda),
        }
    }

    /// Returns the length of each pomodoro phase.
    pub fn lengths(&self) -> Lengths {
        Lengths {
            work: self.pomo.work.get(),
            short_break: self.pomo.short_break.get(),
            long_break: self.pomo.long_break.get(),
            long_break_every: self.pomo.long_break_every,
        }
    }

    /// Returns true if a calendar shows the 干支 calendar.
    pub fn ganzhi(&self) -> bool {
        self.calendar.ganzhi
    }

    /// Returns the settings with the default in every setting that is not
    /// set. A front end writes this text for a new vault, so the file shows
    /// every setting that a person can change. Only the views can have a
    /// setting that is not set, because each view has its own defaults.
    pub fn with_defaults(self) -> Settings {
        let standard = Rules::standard();
        Settings {
            next: self.next.with_defaults(&standard.next),
            list: self.list.with_defaults(&standard.list),
            agenda: self.agenda.with_defaults(&standard.agenda),
            ..self
        }
    }

    /// Returns the text of the settings file.
    pub fn to_text(&self) -> Result<String> {
        toml::to_string(self).map_err(|error| Error::BadSettings(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_missing_file_and_an_empty_file_give_the_standard_rules() {
        let missing = Settings::load(&MemoryStorage::new()).unwrap();
        assert_eq!(missing, Settings::default());
        for text in ["", "[next]\n"] {
            let settings = Settings::parse(text).unwrap();
            assert_eq!(settings.rules(), Rules::standard(), "{text:?}");
            assert_eq!(settings.lengths(), Lengths::default(), "{text:?}");
            assert!(!settings.ganzhi(), "{text:?}");
        }
    }

    #[test]
    fn the_vault_holds_the_settings_file() {
        let storage = MemoryStorage::with_files(&[(SETTINGS_FILE, "[calendar]\nganzhi = true\n")]);
        assert!(Settings::load(&storage).unwrap().ganzhi());
    }

    #[test]
    fn each_setting_of_each_view_can_change_alone() {
        let text = "[next]\n\
                    hide_contexts = [\"@blocked\", \" later \", \"\"]\n\
                    [list]\n\
                    hide_tags = [\"start:\", \"hidden\"]\n\
                    [agenda]\n\
                    hide_contexts = []\n";
        let rules = Settings::parse(text).unwrap().rules();
        // A name can have the `@` or the `:`, and spaces around it.
        assert_eq!(rules.next.contexts, strings(&["blocked", "later"]));
        // The setting that the file leaves out keeps its default.
        assert_eq!(rules.next.tags, strings(&["t"]));
        assert!(rules.list.contexts.is_empty());
        assert_eq!(rules.list.tags, strings(&["start", "hidden"]));
        // An empty list hides nothing.
        assert!(rules.agenda.contexts.is_empty());
        assert!(rules.agenda.tags.is_empty());
    }

    #[test]
    fn the_pomodoro_lengths_can_change_alone() {
        let text = "[pomo]\nwork = 50\nlong_break_every = 0\n";
        let lengths = Settings::parse(text).unwrap().lengths();
        assert_eq!(
            lengths,
            Lengths {
                work: 50,
                short_break: 5,
                long_break: 15,
                long_break_every: 0,
            }
        );
    }

    #[test]
    fn a_wrong_setting_is_an_error() {
        for text in [
            "[pomo]\nwork = 0\n",
            "[pomo]\nshort_break = 0\n",
            "[pomo]\nlong_break = 0\n",
            "[pomo]\non_finish = \"notify-send\"\n",
            "[pomodoro]\nwork = 50\n",
            "[calendar]\nlunar = true\n",
            "[tags]\ndue = [\"截止\"]\n",
            "[next]\nhide = []\n",
        ] {
            let error = Settings::parse(text).unwrap_err().to_string();
            assert!(
                error.starts_with("cairn.toml is not valid"),
                "{text:?}: {error}"
            );
        }
    }

    #[test]
    fn the_text_with_defaults_names_every_setting_and_reads_back() {
        let settings = Settings::default().with_defaults();
        let text = settings.to_text().unwrap();
        for part in [
            "[calendar]\nganzhi = false\n",
            "[pomo]\nwork = 25\nshort_break = 5\nlong_break = 15\nlong_break_every = 4\n",
            "[next]\nhide_contexts = [\"waiting\", \"someday\"]\nhide_tags = [\"t\"]\n",
            "[list]\nhide_contexts = []\nhide_tags = []\n",
            "[agenda]\nhide_contexts = [\"someday\"]\nhide_tags = []\n",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }
        assert_eq!(Settings::parse(&text).unwrap(), settings);
    }
}
