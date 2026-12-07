//! The pomodoro timer and the log of work sessions.
//!
//! A [`Timer`] belongs to the vault. It records when a phase started and how
//! long the phase is. [`start`] stores it in `pomodoro.state` in the vault
//! root, so every device and every front end that opens the vault shows the
//! same timer. A command reads the stored timer and compares it with the
//! current time, so no process needs to run while the timer runs.
//!
//! A [`Session`] is one finished phase: a work session or a break. The
//! sessions are lines of `pomodoro.txt` in the vault, so they sync with the
//! rest of the vault.
//!
//! This module does not read the clock. The caller passes the current time.
//! It also has the lines that tell a person what a start or a stop did, so
//! that every front end says the same thing.

use serde::{Deserialize, Serialize};

use crate::date::{DATE_TIME_SEPARATOR, Date, LocalTime, TIME_SEPARATOR};
use crate::error::{Error, Result};
use crate::storage::Storage;
use crate::task::Task;
use crate::todo_file::{CR, CRLF, LF, is_one_line};

/// The file in the vault root that holds the log of work sessions.
pub const LOG_FILE: &str = "pomodoro.txt";
/// The file in the vault root that holds the timer that runs. The file
/// exists only while a timer is stored.
pub const TIMER_FILE: &str = "pomodoro.state";

/// The seconds in one minute.
const MINUTE: i64 = 60;
/// The character after the number of minutes in a line of the log, as in
/// `25m`.
const MINUTES_SUFFIX: char = 'm';
/// The text before the name of a break in a line of the log, as in
/// `phase:short-break`.
const PHASE_PREFIX: &str = "phase:";
/// The character between the parts of a line of the log.
const PART_SEPARATOR: char = ' ';
/// The number of parts before the text in a line of the log: the date, the
/// time, and the length.
const HEAD_PARTS: usize = 3;

/// The file of a stored timer, which is TOML. The names of the fields are
/// the keys of the file, and the order of the fields is the order of its
/// lines. `specs/vault-format.md` specifies the file.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredTimer {
    /// The name of the phase, as [`Phase::name`] gives it.
    phase: String,
    started_at: i64,
    seconds: i64,
    /// The start as `YYYY-MM-DD HH:MM`. It is a text and not a TOML date,
    /// so that it is the same text as in the log.
    started_local: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    task: Option<String>,
}

/// The line that a front end shows when no timer is stored.
pub const NO_TIMER: &str = "no timer runs";
/// The text between the time and the task in the line of a timer.
const TASK_INDENT: &str = "  ";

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

/// The length of each phase in minutes. The values come from the `[pomo]`
/// table of the settings file, which refuses a phase length of 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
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

/// Parses `YYYY-MM-DD` and `HH:MM`.
fn parse_local(date: &str, time: &str) -> Option<LocalTime> {
    LocalTime::parse_time(Date::parse(date)?, time)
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
            Some(text) if !is_one_line(text) => {
                return Err(Error::Invalid(
                    "the task of a timer must be a single line".into(),
                ));
            }
            // The log would read this text back as a break.
            Some(text) if phase == Phase::Work && break_phase(text).is_some() => {
                return Err(Error::Invalid(format!(
                    "{text} marks a break in the log, so it cannot be the task of a work session"
                )));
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
        self.seconds - self.elapsed(now)
    }

    /// Returns the seconds that passed at the time `now`.
    pub fn elapsed(&self, now: i64) -> i64 {
        (now - self.started_at).max(0)
    }

    pub fn is_finished(&self, now: i64) -> bool {
        self.remaining(now) <= 0
    }

    /// Returns what a stop at the time `now` does. The caller logs a
    /// finished session and removes the stored timer.
    fn stop(&self, now: i64) -> Stopped {
        if self.is_finished(now) {
            Stopped::Finished(self.session())
        } else {
            Stopped::Early(self.phase, self.elapsed(now))
        }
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

    /// Returns the text that says that the phase is over, such as
    /// `work is over`.
    pub fn over(&self) -> String {
        format!("{} is over", self.phase.name())
    }

    /// Returns one line that shows the phase, the time, and the task at
    /// the time `now`, such as `work 18:42  Order the tiles`. After the end
    /// of the phase, the line says how long ago the phase ended.
    pub fn describe(&self, now: i64) -> String {
        let remaining = self.remaining(now);
        let mut line = if remaining > 0 {
            format!("{} {}", self.phase.name(), format_clock(remaining))
        } else {
            format!("{}, {} ago", self.over(), format_clock(remaining))
        };
        if let Some(task) = &self.task {
            line.push_str(TASK_INDENT);
            line.push_str(task);
        }
        line
    }

    /// Returns the text of the file that stores the timer. The text is TOML
    /// with one line for each field.
    pub fn to_text(&self) -> Result<String> {
        let stored = StoredTimer {
            phase: self.phase.name().to_string(),
            started_at: self.started_at,
            seconds: self.seconds,
            started_local: self.started_local.to_string(),
            task: self.task.clone(),
        };
        toml::to_string(&stored)
            .map_err(|error| Error::Invalid(format!("cannot write {TIMER_FILE}: {error}")))
    }

    /// Parses the text of [`Timer::to_text`]. A text that is not TOML, a
    /// key that the file does not have, and a value that no timer has all
    /// give the same error. The error says that the file does not hold a
    /// valid timer.
    pub fn parse(text: &str) -> Result<Timer> {
        let broken = || Error::Invalid(format!("{TIMER_FILE} does not hold a valid timer"));
        let stored: StoredTimer = toml::from_str(text).map_err(|_| broken())?;
        let phase = Phase::parse(&stored.phase).ok_or_else(broken)?;
        if stored.seconds <= 0 {
            return Err(broken());
        }
        let started_local = stored
            .started_local
            .split_once(DATE_TIME_SEPARATOR)
            .and_then(|(date, time)| parse_local(date, time))
            .ok_or_else(broken)?;
        let task = stored
            .task
            .as_deref()
            .map(str::trim)
            .filter(|task| !task.is_empty())
            .map(str::to_string);
        Ok(Timer {
            phase,
            started_at: stored.started_at,
            seconds: stored.seconds,
            started_local,
            task,
        })
    }
}

/// What a stop of the timer does with the phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// The phase ran to its end, and its session goes to the log.
    Finished(Session),
    /// The person stopped the phase before its end. The log does not get
    /// it. The values are the phase and the seconds that passed.
    Early(Phase, i64),
}

impl Stopped {
    /// Returns the line that tells a person what the stop did.
    pub fn message(&self) -> String {
        match self {
            Stopped::Finished(session) => session.logged(),
            Stopped::Early(phase, elapsed) => format!(
                "stopped the {} timer after {}. The log does not get a session.",
                phase.name(),
                format_clock(*elapsed)
            ),
        }
    }
}

/// Returns the line that tells a person what [`stop_timer`] did. Without a
/// stored timer, the line is [`NO_TIMER`].
pub fn stop_message(stopped: Option<&Stopped>) -> String {
    stopped.map_or_else(|| NO_TIMER.to_string(), Stopped::message)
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
        let head = format!(
            "{}{PART_SEPARATOR}{}{MINUTES_SUFFIX}",
            self.start, self.minutes
        );
        if self.phase.is_break() {
            format!("{head}{PART_SEPARATOR}{PHASE_PREFIX}{}", self.phase.name())
        } else if self.task.is_empty() {
            head
        } else {
            format!("{head}{PART_SEPARATOR}{}", self.task)
        }
    }

    /// Returns the line that tells a person that the session went to the
    /// log. A break goes to the log too, so the log shows the whole time of
    /// the pomodoro cycle.
    pub fn logged(&self) -> String {
        format!("logged  {}", self.to_line())
    }

    /// Parses a line of the log. Returns `None` for a line in another form.
    ///
    /// The reader is lenient where a person can type a line by hand. The
    /// spaces around the text do not matter, and the length is any number
    /// that `u32` reads, such as `025`.
    fn parse(line: &str) -> Option<Session> {
        let mut parts = line.trim_end().splitn(HEAD_PARTS + 1, PART_SEPARATOR);
        let start = parse_local(parts.next()?, parts.next()?)?;
        let minutes: u32 = parts.next()?.strip_suffix(MINUTES_SUFFIX)?.parse().ok()?;
        let text = parts.next().unwrap_or("").trim();
        // A text that is the phase tag of a break marks a break. Any other
        // text is the task of a work session.
        let (phase, task) = match break_phase(text) {
            Some(phase) => (phase, String::new()),
            None => (Phase::Work, text.to_string()),
        };
        Some(Session {
            phase,
            start,
            minutes,
            task,
        })
    }
}

/// Returns the break that a text of the log marks, as in
/// `phase:short-break`. Returns `None` for any other text.
fn break_phase(text: &str) -> Option<Phase> {
    text.strip_prefix(PHASE_PREFIX)
        .and_then(Phase::parse)
        .filter(Phase::is_break)
}

/// Reads the timer that the vault stores. Returns `None` if no timer is
/// stored, and an error if the file does not hold a valid timer.
pub fn load_timer<S: Storage + ?Sized>(storage: &S) -> Result<Option<Timer>> {
    storage
        .read(TIMER_FILE)?
        .map(|text| Timer::parse(&text))
        .transpose()
}

/// Stores a timer in the vault. It replaces a timer that the vault stores.
/// The write is complete or absent, so a reader never sees half a timer.
fn save_timer<S: Storage + ?Sized>(storage: &mut S, timer: &Timer) -> Result<()> {
    storage.write(TIMER_FILE, &timer.to_text()?)
}

/// Removes the timer that the vault stores. Succeeds if no timer is stored.
fn clear_timer<S: Storage + ?Sized>(storage: &mut S) -> Result<()> {
    storage.remove(TIMER_FILE)
}

/// The phase that [`start`] starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start<'a> {
    /// A work session, on a task or on nothing. The timer and the log get
    /// the body of the task, without the priority and the dates at the
    /// start of its line. Without `minutes`, the session has the length of
    /// the settings.
    Work {
        task: Option<&'a Task>,
        minutes: Option<u32>,
    },
    /// A break. Without `long`, the work sessions of the day in the log
    /// choose a short break or a long break. Without `minutes`, the break
    /// has the length of the settings.
    Break { long: bool, minutes: Option<u32> },
}

/// What [`start`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// The phase that was over, which went to the log before the new phase
    /// started.
    pub logged: Option<Session>,
    /// The timer that runs now.
    pub timer: Timer,
}

impl Started {
    /// Returns the lines that tell a person what the start did. The first
    /// line is about the session that went to the log, if there is one. The
    /// last line is the line of the new timer at the time `now`.
    pub fn lines(&self, now: i64) -> Vec<String> {
        let mut lines: Vec<String> = self.logged.iter().map(Session::logged).collect();
        lines.push(self.timer.describe(now));
        lines
    }
}

/// Returns the session that goes to the log before a new phase starts.
///
/// - Without a stored timer, nothing goes to the log.
/// - A timer that still runs blocks a new phase, so the call returns
///   [`Error::TimerRuns`].
/// - A phase that ran to its end goes to the log, so a person who starts
///   the next phase without a stop does not lose the session.
///
/// The caller removes the stored timer after it logged the session.
fn settle(stored: Option<&Timer>, now: i64) -> Result<Option<Session>> {
    match stored {
        None => Ok(None),
        Some(timer) if !timer.is_finished(now) => {
            Err(Error::TimerRuns(timer.phase, timer.remaining(now)))
        }
        Some(timer) => Ok(Some(timer.session())),
    }
}

/// Starts a phase in the vault, as every front end does it.
///
/// A timer that still runs is an error. A phase that is over goes to the
/// log first, so a break that starts after a work session counts that
/// session. Every check runs before the first change, so a failed start
/// leaves the log and the timer as they were. `now` is the time in seconds
/// after 1970-01-01 00:00 UTC, and `local` is the same moment in the time
/// zone of the user.
pub fn start<S: Storage + ?Sized>(
    storage: &mut S,
    lengths: &Lengths,
    start: Start<'_>,
    now: i64,
    local: LocalTime,
) -> Result<Started> {
    let logged = settle(load_timer(storage)?.as_ref(), now)?;
    let timer = match start {
        Start::Work { task, minutes } => {
            let text = task.map(task_text);
            Timer::start(
                Phase::Work,
                minutes.unwrap_or(lengths.work),
                now,
                local,
                text.as_deref(),
            )?
        }
        Start::Break { long, minutes } => {
            // The work sessions of the day in the log choose the break, and
            // the session that this call logs is one of them.
            let mut sessions = read_log(storage)?;
            sessions.extend(logged.clone());
            let phase = if long {
                Phase::LongBreak
            } else {
                lengths.next_break(sessions_on(&sessions, local.date()))
            };
            Timer::start(
                phase,
                minutes.unwrap_or(lengths.minutes(phase)),
                now,
                local,
                None,
            )?
        }
    };
    if let Some(session) = &logged {
        append_session(storage, session)?;
    }
    save_timer(storage, &timer)?;
    Ok(Started { logged, timer })
}

/// Stops the timer of the vault. A phase that ran to its end goes to the
/// log. Returns `None` if no timer is stored.
pub fn stop_timer<S: Storage + ?Sized>(storage: &mut S, now: i64) -> Result<Option<Stopped>> {
    let Some(timer) = load_timer(storage)? else {
        return Ok(None);
    };
    let stopped = timer.stop(now);
    if let Stopped::Finished(session) = &stopped {
        append_session(storage, session)?;
    }
    clear_timer(storage)?;
    Ok(Some(stopped))
}

/// Reads the sessions of the log, in file order. Skips a line in another
/// form.
pub fn read_log<S: Storage + ?Sized>(storage: &S) -> Result<Vec<Session>> {
    let text = storage.read(LOG_FILE)?.unwrap_or_default();
    Ok(text.lines().filter_map(Session::parse).collect())
}

/// Adds a session at the end of the log. Keeps every line that the log
/// already has, including a line in another form. The new line gets the
/// line ending of the first line of the log, so a log with CRLF line
/// endings keeps them.
fn append_session<S: Storage + ?Sized>(storage: &mut S, session: &Session) -> Result<()> {
    let mut text = storage.read(LOG_FILE)?.unwrap_or_default();
    let ending = match text.find(LF) {
        Some(end) if text[..end].ends_with(CR) => CRLF,
        _ => LF,
    };
    if !text.is_empty() && !text.ends_with(LF) {
        text.push_str(ending);
    }
    text.push_str(&session.to_line());
    text.push_str(ending);
    storage.write(LOG_FILE, &text)
}

/// The totals of a group of sessions, such as the sessions of one day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    /// The number of work sessions.
    pub work: usize,
    /// The number of breaks.
    pub breaks: usize,
    /// The minutes of all the sessions. The breaks count too, because a
    /// break is part of the pomodoro cycle.
    pub minutes: u32,
}

/// Adds up a group of sessions. Every front end shows these totals.
pub fn totals<'a>(sessions: impl IntoIterator<Item = &'a Session>) -> Totals {
    let mut totals = Totals::default();
    for session in sessions {
        if session.phase.is_break() {
            totals.breaks += 1;
        } else {
            totals.work += 1;
        }
        totals.minutes = totals.minutes.saturating_add(session.minutes);
    }
    totals
}

/// Returns the number of work sessions that started on a date. Breaks do not
/// count, because this number decides when a long break follows. The count
/// starts again each day. A session that runs past midnight counts for the
/// day that it started, and a long break does not reset the count.
pub fn sessions_on(sessions: &[Session], date: Date) -> usize {
    sessions
        .iter()
        .filter(|session| session.phase == Phase::Work && session.start.date() == date)
        .count()
}

/// Returns the text of a task for a timer and for the log: the body,
/// without the priority and the dates at the start of the line.
fn task_text(task: &Task) -> String {
    task.body().trim().to_string()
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

    #[test]
    fn a_running_timer_blocks_a_new_phase_and_a_finished_one_goes_to_the_log() {
        let timer =
            Timer::start(Phase::Work, 25, START, local(10, 30), Some("Order tiles")).unwrap();
        let minute = MINUTE;
        assert_eq!(settle(None, START), Ok(None));
        let running = Error::TimerRuns(Phase::Work, 24 * minute);
        assert_eq!(settle(Some(&timer), START + minute), Err(running.clone()));
        assert_eq!(
            running.to_string(),
            "a work timer runs, with 24:00 left. Stop it first."
        );
        assert_eq!(
            settle(Some(&timer), START + 25 * minute),
            Ok(Some(timer.session()))
        );
        // A stop before the end leaves the log as it is.
        assert_eq!(
            timer.stop(START + minute),
            Stopped::Early(Phase::Work, minute)
        );
        assert_eq!(
            timer.stop(START + 25 * minute),
            Stopped::Finished(timer.session())
        );
    }

    #[test]
    fn a_break_is_long_after_the_work_sessions_of_the_day() {
        let lengths = Lengths::default();
        let today = Date::new(2026, 11, 27).unwrap();
        let work = |minute| Session {
            phase: Phase::Work,
            start: LocalTime::new(today, 9, minute).unwrap(),
            minutes: 25,
            task: String::new(),
        };
        let sessions: Vec<Session> = (0..4).map(work).collect();
        let after = |sessions: &[Session]| lengths.next_break(sessions_on(sessions, today));
        assert_eq!(after(&sessions[..3]), Phase::ShortBreak);
        assert_eq!(after(&sessions), Phase::LongBreak);

        // A person can ask for a long break at any time.
        let mut storage = MemoryStorage::new();
        let long = Start::Break {
            long: true,
            minutes: None,
        };
        let started = start(&mut storage, &lengths, long, START, local(10, 30)).unwrap();
        assert_eq!(started.timer.phase, Phase::LongBreak);
        assert_eq!(started.lines(START), vec!["long-break 15:00"]);
    }

    #[test]
    fn the_lines_for_a_person_say_what_a_start_and_a_stop_did() {
        let timer = work(Some("Order the tiles"));
        assert_eq!(timer.describe(START), "work 25:00  Order the tiles");
        assert_eq!(
            timer.describe(START + 6 * MINUTE + 18),
            "work 18:42  Order the tiles"
        );
        assert_eq!(
            timer.describe(START + 27 * MINUTE),
            "work is over, 02:00 ago  Order the tiles"
        );
        assert_eq!(work(None).describe(START), "work 25:00");
        assert_eq!(timer.over(), "work is over");

        let started = Started {
            logged: Some(work(None).session()),
            timer: timer.clone(),
        };
        assert_eq!(
            started.lines(START),
            vec![
                "logged  2026-11-27 10:30 25m",
                "work 25:00  Order the tiles"
            ]
        );

        assert_eq!(stop_message(None), "no timer runs");
        let early = Stopped::Early(Phase::ShortBreak, 2 * MINUTE);
        assert_eq!(
            stop_message(Some(&early)),
            "stopped the short-break timer after 02:00. The log does not get a session."
        );
        let finished = Stopped::Finished(timer.session());
        assert_eq!(
            finished.message(),
            "logged  2026-11-27 10:30 25m Order the tiles"
        );
    }

    #[test]
    fn the_text_of_a_task_for_a_timer_has_no_priority_and_no_dates() {
        let task = Task::parse("(A) 2026-11-27 Order tiles +kitchen ");
        assert_eq!(task_text(&task), "Order tiles +kitchen");
    }

    fn local(hour: u32, minute: u32) -> LocalTime {
        LocalTime::new(Date::parse("2026-11-27").unwrap(), hour, minute).unwrap()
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
            assert_eq!(Timer::parse(&timer.to_text().unwrap()).unwrap(), timer);
        }
        // The file is TOML. A text has quotes, and a number has none. The
        // local start stays a text.
        assert_eq!(
            work(Some("a = b")).to_text().unwrap(),
            "phase = \"work\"\nstarted_at = 1795775400\nseconds = 1500\nstarted_local = \"2026-11-27 10:30\"\ntask = \"a = b\"\n"
        );
        assert_eq!(
            work(None).to_text().unwrap(),
            "phase = \"work\"\nstarted_at = 1795775400\nseconds = 1500\nstarted_local = \"2026-11-27 10:30\"\n"
        );
        // A task with a quote and a backslash reads back the same.
        let quoted = work(Some(r#"Say "hi" to C:\temp"#));
        assert_eq!(Timer::parse(&quoted.to_text().unwrap()).unwrap(), quoted);

        let valid = "phase = \"work\"\nstarted_at = 1\nseconds = 60\nstarted_local = \"2026-11-27 10:30\"\n";
        assert!(Timer::parse(valid).is_ok());
        let error = Error::Invalid("pomodoro.state does not hold a valid timer".to_string());
        for broken in [
            "",
            // A phase that Cairn does not have, a start that is not a
            // number, a length of 0, and a time of day that does not exist.
            "phase = \"sleep\"\nstarted_at = 1\nseconds = 60\nstarted_local = \"2026-11-27 10:30\"\n",
            "phase = \"work\"\nstarted_at = \"x\"\nseconds = 60\nstarted_local = \"2026-11-27 10:30\"\n",
            "phase = \"work\"\nstarted_at = 1\nseconds = 0\nstarted_local = \"2026-11-27 10:30\"\n",
            "phase = \"work\"\nstarted_at = 1\nseconds = 60\nstarted_local = \"2026-11-27 25:00\"\n",
            // A start that is a TOML date and time, and not a text.
            "phase = \"work\"\nstarted_at = 1\nseconds = 60\nstarted_local = 2026-11-27 10:30:00\n",
            // A key that the file does not have.
            "phase = \"work\"\nstarted_at = 1\nseconds = 60\nstarted_local = \"2026-11-27 10:30\"\nnote = \"x\"\n",
            // The form of the file before it was TOML.
            "phase=work\nstarted_at=1795775400\nseconds=1500\nstarted_local=2026-11-27 10:30\n",
        ] {
            assert_eq!(Timer::parse(broken), Err(error.clone()), "{broken:?}");
        }
    }

    #[test]
    fn the_vault_stores_one_timer_until_it_is_cleared() {
        let mut storage = MemoryStorage::new();
        assert_eq!(load_timer(&storage).unwrap(), None);
        let timer = work(Some("Order the tiles +kitchen"));
        save_timer(&mut storage, &timer).unwrap();
        assert_eq!(
            storage.read(TIMER_FILE).unwrap().unwrap(),
            "phase = \"work\"\nstarted_at = 1795775400\nseconds = 1500\nstarted_local = \"2026-11-27 10:30\"\ntask = \"Order the tiles +kitchen\"\n"
        );
        assert_eq!(load_timer(&storage).unwrap(), Some(timer));
        // A new timer replaces the stored one.
        let long = Timer::start(Phase::LongBreak, 15, START, local(11, 0), None).unwrap();
        save_timer(&mut storage, &long).unwrap();
        assert_eq!(load_timer(&storage).unwrap(), Some(long));
        clear_timer(&mut storage).unwrap();
        assert_eq!(load_timer(&storage).unwrap(), None);
        // A clear without a stored timer is no error.
        clear_timer(&mut storage).unwrap();
        // A file that a sync tool or an editor broke is an error that names
        // the file.
        let broken = MemoryStorage::with_files(&[(TIMER_FILE, "phase = \"sleep\"\n")]);
        let error = load_timer(&broken).unwrap_err();
        assert!(error.to_string().contains(TIMER_FILE), "{error}");
    }

    #[test]
    fn a_start_logs_the_phase_that_is_over_and_stores_the_new_timer() {
        let mut storage = MemoryStorage::new();
        let lengths = Lengths::default();
        // The timer gets the body of the task, without its priority and its
        // creation date.
        let task = Task::parse("(A) 2026-11-20 Order the tiles ");
        let work = Start::Work {
            task: Some(&task),
            minutes: None,
        };
        let started = start(&mut storage, &lengths, work, START, local(10, 30)).unwrap();
        assert_eq!(started.logged, None);
        assert_eq!(started.timer, work_timer(Some("Order the tiles")));
        assert_eq!(load_timer(&storage).unwrap(), Some(started.timer));

        // A second start while the timer runs changes nothing.
        let running = start(&mut storage, &lengths, work, START + 60, local(10, 31));
        assert!(matches!(running, Err(Error::TimerRuns(Phase::Work, _))));
        assert_eq!(storage.read(LOG_FILE).unwrap(), None);

        // A break after the end logs the work, and counts it.
        let after = START + 25 * MINUTE;
        let started = start(
            &mut storage,
            &lengths,
            Start::Break {
                long: false,
                minutes: None,
            },
            after,
            local(10, 55),
        )
        .unwrap();
        assert_eq!(
            started.logged.map(|session| session.to_line()),
            Some("2026-11-27 10:30 25m Order the tiles".to_string())
        );
        assert_eq!(started.timer.phase, Phase::ShortBreak);
        assert_eq!(
            storage.read(LOG_FILE).unwrap().unwrap(),
            "2026-11-27 10:30 25m Order the tiles\n"
        );
    }

    #[test]
    fn a_start_that_fails_changes_nothing() {
        let mut storage = MemoryStorage::new();
        let lengths = Lengths::default();
        let work = Start::Work {
            task: None,
            minutes: None,
        };
        start(&mut storage, &lengths, work, START, local(10, 30)).unwrap();
        let stored = storage.read(TIMER_FILE).unwrap();
        // The work is over, but a break of 0 minutes cannot start, so the
        // work stays the stored timer and is not in the log yet.
        let zero = Start::Break {
            long: false,
            minutes: Some(0),
        };
        assert!(
            start(
                &mut storage,
                &lengths,
                zero,
                START + 25 * MINUTE,
                local(10, 55)
            )
            .is_err()
        );
        assert_eq!(storage.read(TIMER_FILE).unwrap(), stored);
        assert_eq!(storage.read(LOG_FILE).unwrap(), None);
    }

    #[test]
    fn a_stop_logs_only_a_phase_that_ran_to_its_end() {
        let mut storage = MemoryStorage::new();
        assert_eq!(stop_timer(&mut storage, START).unwrap(), None);

        save_timer(&mut storage, &work_timer(None)).unwrap();
        let early = stop_timer(&mut storage, START + 60).unwrap();
        assert_eq!(early, Some(Stopped::Early(Phase::Work, 60)));
        assert_eq!(load_timer(&storage).unwrap(), None);
        assert_eq!(storage.read(LOG_FILE).unwrap(), None);

        save_timer(&mut storage, &work_timer(None)).unwrap();
        let finished = stop_timer(&mut storage, START + 25 * MINUTE).unwrap();
        assert!(matches!(finished, Some(Stopped::Finished(_))));
        assert_eq!(load_timer(&storage).unwrap(), None);
        assert_eq!(
            storage.read(LOG_FILE).unwrap().unwrap(),
            "2026-11-27 10:30 25m\n"
        );
    }

    /// The work timer of the tests, started at [`START`].
    fn work_timer(task: Option<&str>) -> Timer {
        Timer::start(Phase::Work, 25, START, local(10, 30), task).unwrap()
    }

    #[test]
    fn a_timer_with_crlf_line_endings_still_parses() {
        let text = work(None).to_text().unwrap().replace('\n', "\r\n");
        assert_eq!(Timer::parse(&text).unwrap(), work(None));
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
    fn a_log_with_crlf_line_endings_keeps_them() {
        let mut storage =
            MemoryStorage::with_files(&[(LOG_FILE, "2026-11-26 16:00 25m Old\r\na comment")]);
        append_session(&mut storage, &work(None).session()).unwrap();
        assert_eq!(
            storage.read(LOG_FILE).unwrap().unwrap(),
            "2026-11-26 16:00 25m Old\r\na comment\r\n2026-11-27 10:30 25m\r\n"
        );
    }

    #[test]
    fn the_totals_count_work_sessions_breaks_and_all_minutes() {
        let sessions: Vec<Session> = [
            "2026-11-27 10:30 25m Order the tiles",
            "2026-11-27 10:55 5m phase:short-break",
            "2026-11-27 11:00 25m",
        ]
        .into_iter()
        .filter_map(Session::parse)
        .collect();
        assert_eq!(
            totals(&sessions),
            Totals {
                work: 2,
                breaks: 1,
                minutes: 55,
            }
        );
        assert_eq!(totals(&[]), Totals::default());
    }

    #[test]
    fn a_work_session_cannot_have_the_text_of_a_break() {
        let local = local(10, 30);
        assert!(Timer::start(Phase::Work, 25, START, local, Some("phase:short-break")).is_err());
        assert!(Timer::start(Phase::Work, 25, START, local, Some("phase:work")).is_ok());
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
