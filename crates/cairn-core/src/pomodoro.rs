//! The pomodoro timer and the log of work sessions.
//!
//! A [`Timer`] is the state of one device. It records when a phase started
//! and how long the phase is. The front end stores it outside the vault. A
//! command reads the stored timer and compares it with the current time, so
//! no process needs to run while the timer runs.
//!
//! A [`Session`] is one finished phase: a work session or a break. The
//! sessions are lines of `pomodoro.txt` in the vault, so they sync with the
//! rest of the vault.
//!
//! This module does not read the clock. The caller passes the current time.

use crate::date::Date;
use crate::error::{Error, Result};
use crate::storage::Storage;

/// The file in the vault root that holds the log of work sessions.
pub const LOG_FILE: &str = "pomodoro.txt";

/// The seconds in one minute.
const MINUTE: i64 = 60;
/// The text after the number of minutes in a line of the log, as in `25m`.
const MINUTES_SUFFIX: char = 'm';
/// The text before the name of a break in a line of the log, as in
/// `phase:short-break`.
const PHASE_PREFIX: &str = "phase:";
/// The character between the hour and the minute of a time.
const TIME_SEPARATOR: char = ':';
/// The character between the key and the value of a line of a stored timer.
const STATE_SEPARATOR: char = '=';

/// The keys of the lines of a stored timer.
const KEY_PHASE: &str = "phase";
const KEY_STARTED_AT: &str = "started_at";
const KEY_SECONDS: &str = "seconds";
const KEY_STARTED_LOCAL: &str = "started_local";
const KEY_TASK: &str = "task";

/// One part of the pomodoro cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    Work,
    ShortBreak,
    LongBreak,
}

impl Phase {
    /// Returns the name of the phase in a stored timer, in the log, and in
    /// messages.
    pub fn name(&self) -> &'static str {
        match self {
            Phase::Work => "work",
            Phase::ShortBreak => "short-break",
            Phase::LongBreak => "long-break",
        }
    }

    fn parse(name: &str) -> Option<Phase> {
        [Phase::Work, Phase::ShortBreak, Phase::LongBreak]
            .into_iter()
            .find(|phase| phase.name() == name)
    }

    pub fn is_break(&self) -> bool {
        !matches!(self, Phase::Work)
    }
}

/// The length of each phase in minutes. The values come from the user's
/// settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lengths {
    pub work: u32,
    pub short_break: u32,
    pub long_break: u32,
    /// A long break follows this number of work sessions. With 0, every
    /// break is short.
    pub long_break_every: u32,
}

impl Default for Lengths {
    /// Returns the lengths of the pomodoro technique: 25 minutes of work, a
    /// break of 5 minutes, and a break of 15 minutes after 4 work sessions.
    fn default() -> Lengths {
        Lengths {
            work: 25,
            short_break: 5,
            long_break: 15,
            long_break_every: 4,
        }
    }
}

impl Lengths {
    /// Returns the length of a phase in minutes.
    pub fn minutes(&self, phase: Phase) -> u32 {
        match phase {
            Phase::Work => self.work,
            Phase::ShortBreak => self.short_break,
            Phase::LongBreak => self.long_break,
        }
    }

    /// Returns the kind of break that follows the work sessions of today.
    /// `completed_today` is the number of work sessions in the log for
    /// today.
    pub fn next_break(&self, completed_today: usize) -> Phase {
        let every = self.long_break_every as usize;
        if every > 0 && completed_today > 0 && completed_today.is_multiple_of(every) {
            Phase::LongBreak
        } else {
            Phase::ShortBreak
        }
    }
}

/// A date and a time of day in the time zone of the user. The log shows the
/// start of a session in this form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub date: Date,
    pub hour: u32,
    pub minute: u32,
}

impl LocalTime {
    /// Returns the time as `YYYY-MM-DD HH:MM`.
    fn to_text(self) -> String {
        format!(
            "{} {:02}{TIME_SEPARATOR}{:02}",
            self.date, self.hour, self.minute
        )
    }

    /// Parses `YYYY-MM-DD` and `HH:MM`.
    fn parse(date: &str, time: &str) -> Option<LocalTime> {
        let date = Date::parse(date)?;
        let (hour, minute) = time.split_once(TIME_SEPARATOR)?;
        if hour.len() != 2 || minute.len() != 2 {
            return None;
        }
        let hour: u32 = hour.parse().ok()?;
        let minute: u32 = minute.parse().ok()?;
        if hour > 23 || minute > 59 {
            return None;
        }
        Some(LocalTime { date, hour, minute })
    }
}

/// A timer that was started. The timer does not change while it runs. A
/// front end asks for the time that remains at the current time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    pub phase: Phase,
    /// The start, in seconds after 1970-01-01 00:00 UTC.
    pub started_at: i64,
    /// The length of the phase in seconds.
    pub seconds: i64,
    /// The start in the time zone of the user, for the log.
    pub started_local: LocalTime,
    /// The text of the task that the work is for.
    pub task: Option<String>,
}

impl Timer {
    /// Starts a timer. `now` is the current time in seconds after
    /// 1970-01-01 00:00 UTC, and `local` is the same moment in the time zone
    /// of the user.
    pub fn start(
        phase: Phase,
        minutes: u32,
        now: i64,
        local: LocalTime,
        task: Option<&str>,
    ) -> Result<Timer> {
        if minutes == 0 {
            return Err(Error::Invalid(
                "a timer needs a length of 1 minute or more".into(),
            ));
        }
        let task = match task.map(str::trim) {
            Some(text) if text.contains('\n') || text.contains('\r') => {
                return Err(Error::Invalid(
                    "the task of a timer must be a single line".into(),
                ))
            }
            Some("") | None => None,
            Some(text) => Some(text.to_string()),
        };
        Ok(Timer {
            phase,
            started_at: now,
            seconds: i64::from(minutes) * MINUTE,
            started_local: local,
            task,
        })
    }

    /// Returns the seconds that remain at the time `now`. The value is 0 or
    /// less after the end of the phase.
    pub fn remaining(&self, now: i64) -> i64 {
        self.seconds - (now - self.started_at).max(0)
    }

    /// Returns the seconds that passed at the time `now`.
    pub fn elapsed(&self, now: i64) -> i64 {
        (now - self.started_at).max(0)
    }

    pub fn is_finished(&self, now: i64) -> bool {
        self.remaining(now) <= 0
    }

    /// Returns the session for the log. A break gives a session too, so the
    /// log shows the whole time of the pomodoro cycle.
    pub fn session(&self) -> Session {
        Session {
            phase: self.phase,
            start: self.started_local,
            minutes: u32::try_from(self.seconds / MINUTE).unwrap_or(u32::MAX),
            task: self.task.clone().unwrap_or_default(),
        }
    }

    /// Returns the text that a front end stores for the timer. The text has
    /// one `key=value` line for each field.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        let mut line = |key: &str, value: &str| {
            text.push_str(key);
            text.push(STATE_SEPARATOR);
            text.push_str(value);
            text.push('\n');
        };
        line(KEY_PHASE, self.phase.name());
        line(KEY_STARTED_AT, &self.started_at.to_string());
        line(KEY_SECONDS, &self.seconds.to_string());
        line(KEY_STARTED_LOCAL, &self.started_local.to_text());
        if let Some(task) = &self.task {
            line(KEY_TASK, task);
        }
        text
    }

    /// Parses the text of [`Timer::to_text`].
    pub fn parse(text: &str) -> Result<Timer> {
        let value = |key: &str| stored_value(text, key);
        let broken = || Error::Invalid("the stored timer is not valid".into());
        let phase = value(KEY_PHASE).and_then(Phase::parse).ok_or_else(broken)?;
        let started_at: i64 = value(KEY_STARTED_AT)
            .and_then(|value| value.parse().ok())
            .ok_or_else(broken)?;
        let seconds: i64 = value(KEY_SECONDS)
            .and_then(|value| value.parse().ok())
            .filter(|seconds| *seconds > 0)
            .ok_or_else(broken)?;
        let started_local = value(KEY_STARTED_LOCAL)
            .and_then(|value| value.split_once(' '))
            .and_then(|(date, time)| LocalTime::parse(date, time))
            .ok_or_else(broken)?;
        let task = value(KEY_TASK)
            .map(str::trim)
            .filter(|task| !task.is_empty())
            .map(str::to_string);
        Ok(Timer {
            phase,
            started_at,
            seconds,
            started_local,
            task,
        })
    }
}

/// Returns the value of the first `key=value` line of a stored timer that
/// has this key.
fn stored_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once(STATE_SEPARATOR))
        .find(|(k, _)| *k == key)
        .map(|(_, value)| value)
}

/// One finished phase. A session is one line of the log. A work session has
/// the text of its task. A break has the tag `phase:` with the name of the
/// break.
///
/// ```text
/// 2026-11-27 10:30 25m Order the tiles +kitchen
/// 2026-11-27 10:55 5m phase:short-break
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub phase: Phase,
    /// The start of the session in the time zone of the user.
    pub start: LocalTime,
    /// The length of the session in minutes.
    pub minutes: u32,
    /// The text of the task of a work session. The text is empty for a
    /// break and for a work session that had no task.
    pub task: String,
}

impl Session {
    pub fn to_line(&self) -> String {
        let head = format!("{} {}{MINUTES_SUFFIX}", self.start.to_text(), self.minutes);
        if self.phase.is_break() {
            format!("{head} {PHASE_PREFIX}{}", self.phase.name())
        } else if self.task.is_empty() {
            head
        } else {
            format!("{head} {}", self.task)
        }
    }

    /// Parses a line of the log. Returns `None` for a line in another form.
    pub fn parse(line: &str) -> Option<Session> {
        let mut parts = line.trim_end().splitn(4, ' ');
        let start = LocalTime::parse(parts.next()?, parts.next()?)?;
        let minutes: u32 = parts.next()?.strip_suffix(MINUTES_SUFFIX)?.parse().ok()?;
        let text = parts.next().unwrap_or("").trim();
        // A text that is the phase tag of a break marks a break. Any other
        // text is the task of a work session.
        let rest = text
            .strip_prefix(PHASE_PREFIX)
            .and_then(Phase::parse)
            .filter(Phase::is_break);
        Some(match rest {
            Some(phase) => Session {
                phase,
                start,
                minutes,
                task: String::new(),
            },
            None => Session {
                phase: Phase::Work,
                start,
                minutes,
                task: text.to_string(),
            },
        })
    }
}

/// Reads the sessions of the log, in file order. Skips a line in another
/// form.
pub fn read_log<S: Storage + ?Sized>(storage: &S) -> Result<Vec<Session>> {
    let text = storage.read(LOG_FILE)?.unwrap_or_default();
    Ok(text.lines().filter_map(Session::parse).collect())
}

/// Adds a session at the end of the log. Keeps every line that the log
/// already has, including a line in another form.
pub fn append_session<S: Storage + ?Sized>(storage: &mut S, session: &Session) -> Result<()> {
    let mut text = storage.read(LOG_FILE)?.unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&session.to_line());
    text.push('\n');
    storage.write(LOG_FILE, &text)
}

/// Returns the number of work sessions that started on a date. Breaks do not
/// count, because this number decides when a long break follows.
pub fn sessions_on(sessions: &[Session], date: Date) -> usize {
    sessions
        .iter()
        .filter(|session| session.phase == Phase::Work && session.start.date == date)
        .count()
}

/// Returns a number of seconds as `MM:SS`. A negative number gives the same
/// text as the positive number.
pub fn format_clock(seconds: i64) -> String {
    let seconds = seconds.abs();
    format!(
        "{:02}{TIME_SEPARATOR}{:02}",
        seconds / MINUTE,
        seconds % MINUTE
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;

    /// 2026-11-27 10:30 in a time zone, as seconds after 1970.
    const START: i64 = 1_795_775_400;

    fn local(hour: u32, minute: u32) -> LocalTime {
        LocalTime {
            date: Date::parse("2026-11-27").unwrap(),
            hour,
            minute,
        }
    }

    fn work(task: Option<&str>) -> Timer {
        Timer::start(Phase::Work, 25, START, local(10, 30), task).unwrap()
    }

    #[test]
    fn counts_down_from_the_start() {
        let timer = work(Some("Order the tiles +kitchen"));
        assert_eq!(timer.remaining(START), 25 * 60);
        assert_eq!(timer.remaining(START + 60), 24 * 60);
        assert_eq!(timer.elapsed(START + 60), 60);
        assert!(!timer.is_finished(START + 25 * 60 - 1));
        assert!(timer.is_finished(START + 25 * 60));
        assert_eq!(timer.remaining(START + 26 * 60), -60);
        // A clock that went back does not give more than the full length.
        assert_eq!(timer.remaining(START - 500), 25 * 60);
    }

    #[test]
    fn rejects_a_timer_that_cannot_run() {
        assert!(Timer::start(Phase::Work, 0, START, local(10, 30), None).is_err());
        assert!(Timer::start(Phase::Work, 25, START, local(10, 30), Some("two\nlines")).is_err());
        // A task of spaces is no task.
        assert_eq!(work(Some("   ")).task, None);
    }

    #[test]
    fn the_stored_text_round_trips() {
        for timer in [
            work(Some("Order the tiles +kitchen due:2026-12-05")),
            work(None),
            Timer::start(Phase::LongBreak, 15, START, local(23, 5), None).unwrap(),
        ] {
            assert_eq!(Timer::parse(&timer.to_text()).unwrap(), timer);
        }
        assert_eq!(
            work(Some("a=b")).to_text(),
            "phase=work\nstarted_at=1795775400\nseconds=1500\nstarted_local=2026-11-27 10:30\ntask=a=b\n"
        );
        // A task can contain the separator.
        assert_eq!(
            Timer::parse(&work(Some("a=b")).to_text()).unwrap().task,
            Some("a=b".to_string())
        );
        for broken in [
            "",
            "phase=sleep\nstarted_at=1\nseconds=60\nstarted_local=2026-11-27 10:30\n",
            "phase=work\nstarted_at=x\nseconds=60\nstarted_local=2026-11-27 10:30\n",
            "phase=work\nstarted_at=1\nseconds=0\nstarted_local=2026-11-27 10:30\n",
            "phase=work\nstarted_at=1\nseconds=60\nstarted_local=2026-11-27 25:00\n",
        ] {
            assert!(Timer::parse(broken).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn every_timer_gives_a_session_for_the_log() {
        let session = work(Some("Order the tiles")).session();
        assert_eq!(session.to_line(), "2026-11-27 10:30 25m Order the tiles");
        assert_eq!(work(None).session().to_line(), "2026-11-27 10:30 25m");
        let rest = Timer::start(Phase::ShortBreak, 5, START, local(10, 55), None).unwrap();
        assert_eq!(
            rest.session().to_line(),
            "2026-11-27 10:55 5m phase:short-break"
        );
        let long = Timer::start(Phase::LongBreak, 15, START, local(12, 0), None).unwrap();
        assert_eq!(
            long.session().to_line(),
            "2026-11-27 12:00 15m phase:long-break"
        );
    }

    #[test]
    fn a_break_line_round_trips_and_does_not_count_as_a_work_session() {
        let lines = [
            "2026-11-27 10:30 25m Order the tiles",
            "2026-11-27 10:55 5m phase:short-break",
            "2026-11-27 11:00 25m",
            "2026-11-27 11:25 15m phase:long-break",
        ];
        let sessions: Vec<Session> = lines
            .iter()
            .map(|line| Session::parse(line).unwrap())
            .collect();
        let phases: Vec<Phase> = sessions.iter().map(|session| session.phase).collect();
        assert_eq!(
            phases,
            vec![
                Phase::Work,
                Phase::ShortBreak,
                Phase::Work,
                Phase::LongBreak
            ]
        );
        for (session, line) in sessions.iter().zip(lines) {
            assert_eq!(session.to_line(), line);
        }
        // Only the work sessions decide when a long break follows.
        assert_eq!(
            sessions_on(&sessions, Date::parse("2026-11-27").unwrap()),
            2
        );

        // A text that only looks like the tag is the task of a work session.
        for task in ["phase:work", "phase:nap", "phase:short-break now"] {
            let line = format!("2026-11-27 10:30 25m {task}");
            let session = Session::parse(&line).unwrap();
            assert_eq!(session.phase, Phase::Work, "{line}");
            assert_eq!(session.task, task);
        }
    }

    #[test]
    fn a_session_line_round_trips() {
        for line in [
            "2026-11-27 10:30 25m Order the tiles +kitchen",
            "2026-11-27 09:05 50m",
            "2026-11-27 23:59 1m a  task  with  spaces",
        ] {
            assert_eq!(Session::parse(line).unwrap().to_line(), line, "{line}");
        }
        for other in [
            "",
            "a note in the log",
            "2026-11-27 10:30 25 no suffix",
            "2026-11-27 1030 25m no separator",
            "2026-11-27 24:00 25m no such hour",
            "2026-13-01 10:30 25m no such date",
        ] {
            assert_eq!(Session::parse(other), None, "{other:?}");
        }
    }

    #[test]
    fn the_log_keeps_its_lines_and_grows_at_the_end() {
        let mut storage =
            MemoryStorage::with_files(&[(LOG_FILE, "2026-11-26 16:00 25m Old\na comment")]);
        let session = work(Some("Order the tiles")).session();
        append_session(&mut storage, &session).unwrap();
        append_session(&mut storage, &work(None).session()).unwrap();
        assert_eq!(
            storage.read(LOG_FILE).unwrap().unwrap(),
            "2026-11-26 16:00 25m Old\na comment\n2026-11-27 10:30 25m Order the tiles\n2026-11-27 10:30 25m\n"
        );

        let sessions = read_log(&storage).unwrap();
        assert_eq!(sessions.len(), 3);
        assert_eq!(
            sessions_on(&sessions, Date::parse("2026-11-27").unwrap()),
            2
        );
        assert_eq!(
            sessions_on(&sessions, Date::parse("2026-11-28").unwrap()),
            0
        );

        let mut empty = MemoryStorage::new();
        assert!(read_log(&empty).unwrap().is_empty());
        append_session(&mut empty, &session).unwrap();
        assert_eq!(read_log(&empty).unwrap(), vec![session]);
    }

    #[test]
    fn a_long_break_follows_every_fourth_session() {
        let lengths = Lengths::default();
        let breaks: Vec<Phase> = (0..=8).map(|done| lengths.next_break(done)).collect();
        assert_eq!(
            breaks,
            vec![
                Phase::ShortBreak,
                Phase::ShortBreak,
                Phase::ShortBreak,
                Phase::ShortBreak,
                Phase::LongBreak,
                Phase::ShortBreak,
                Phase::ShortBreak,
                Phase::ShortBreak,
                Phase::LongBreak,
            ]
        );
        assert_eq!(lengths.minutes(Phase::Work), 25);
        assert_eq!(lengths.minutes(Phase::LongBreak), 15);

        let never = Lengths {
            long_break_every: 0,
            ..Lengths::default()
        };
        assert_eq!(never.next_break(4), Phase::ShortBreak);
    }

    #[test]
    fn formats_seconds_as_a_clock() {
        assert_eq!(format_clock(0), "00:00");
        assert_eq!(format_clock(59), "00:59");
        assert_eq!(format_clock(25 * 60), "25:00");
        assert_eq!(format_clock(-133), "02:13");
        assert_eq!(format_clock(100 * 60 + 5), "100:05");
    }
}
