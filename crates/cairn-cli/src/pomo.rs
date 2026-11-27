//! The `cairn pomo` commands.
//!
//! No process runs while a timer runs. `start` writes the timer to a state
//! file outside the vault, and every other command reads that file and
//! compares it with the current time. A work session or a break that ran to
//! its end goes to `pomodoro.txt` in the vault.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use cairn_core::pomodoro::{
    append_session, format_clock, read_log, sessions_on, LocalTime, Phase, Session, Timer,
};
use cairn_core::Vault;

use crate::app::{fail, parse_task_ref, CliResult, Ctx};
use crate::cli::PomoCommand;

/// The name of the state file in the state directory of Cairn.
const STATE_FILE: &str = "pomo.state";
/// The character that makes a terminal ring its bell.
const BELL: char = '\u{7}';

pub fn run(command: PomoCommand, ctx: &mut Ctx<'_>) -> CliResult<()> {
    match command {
        PomoCommand::Start { task, minutes } => {
            settle(ctx)?;
            let task = match task {
                Some(reference) => Some(task_text(ctx, &reference)?),
                None => None,
            };
            let minutes = minutes.unwrap_or(ctx.lengths.work);
            start(ctx, Phase::Work, minutes, task.as_deref())
        }
        PomoCommand::Break { long, minutes } => {
            settle(ctx)?;
            let phase = if long {
                Phase::LongBreak
            } else {
                let done = sessions_on(&read_log(&ctx.storage)?, ctx.today);
                ctx.lengths.next_break(done)
            };
            let minutes = minutes.unwrap_or(ctx.lengths.minutes(phase));
            start(ctx, phase, minutes, None)
        }
        PomoCommand::Status { short } => status(ctx, short),
        PomoCommand::Stop => stop(ctx),
        PomoCommand::Wait => wait(ctx),
        PomoCommand::Log { days } => log(ctx, days),
    }
}

fn state_file(ctx: &Ctx<'_>) -> PathBuf {
    ctx.state_dir.join(STATE_FILE)
}

/// Returns one line about the timer for the status line of the full-screen
/// interface: the phase, the time that remains, and the task. Returns `None`
/// if no timer runs or the stored timer cannot be read.
pub fn summary(state_dir: &Path, now: i64) -> Option<String> {
    let text = fs::read_to_string(state_dir.join(STATE_FILE)).ok()?;
    let timer = Timer::parse(&text).ok()?;
    Some(describe(&timer, now))
}

/// Reads the stored timer. Returns `None` if no timer is stored.
fn load(ctx: &Ctx<'_>) -> CliResult<Option<Timer>> {
    match fs::read_to_string(state_file(ctx)) {
        Ok(text) => Ok(Some(Timer::parse(&text)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn save(ctx: &Ctx<'_>, timer: &Timer) -> CliResult<()> {
    fs::create_dir_all(&ctx.state_dir)?;
    fs::write(state_file(ctx), timer.to_text())?;
    Ok(())
}

fn clear(ctx: &Ctx<'_>) -> CliResult<()> {
    match fs::remove_file(state_file(ctx)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Makes room for a new timer. A timer that still runs is an error. A phase
/// that is over goes to the log, so a person who starts the next phase
/// without `stop` does not lose the session.
fn settle(ctx: &mut Ctx<'_>) -> CliResult<()> {
    let Some(timer) = load(ctx)? else {
        return Ok(());
    };
    if !timer.is_finished(ctx.now) {
        return fail(format!(
            "a {} timer runs, with {} left. Run `cairn pomo stop` first.",
            timer.phase.name(),
            format_clock(timer.remaining(ctx.now))
        ));
    }
    record(ctx, &timer)?;
    clear(ctx)
}

/// Adds the session of a timer that is over to the log, and prints the
/// line. A break goes to the log too, so the log shows the whole time of
/// the pomodoro cycle.
fn record(ctx: &mut Ctx<'_>, timer: &Timer) -> CliResult<()> {
    let session = timer.session();
    append_session(&mut ctx.storage, &session)?;
    writeln!(ctx.out, "logged  {}", session.to_line())?;
    Ok(())
}

/// Returns the text of a task for the timer: the body, without the
/// priority and the dates at the start of the line.
fn task_text(ctx: &Ctx<'_>, reference: &str) -> CliResult<String> {
    let (kind, index) = parse_task_ref(reference)?;
    let vault = Vault::load(&ctx.storage)?;
    match vault.list(&kind).file().get(index) {
        Some(task) if !task.is_blank() => Ok(task.body().trim().to_string()),
        _ => fail(format!("no task at {reference}")),
    }
}

fn start(ctx: &mut Ctx<'_>, phase: Phase, minutes: u32, task: Option<&str>) -> CliResult<()> {
    let local = LocalTime {
        date: ctx.today,
        hour: ctx.hour,
        minute: ctx.minute,
    };
    let timer = Timer::start(phase, minutes, ctx.now, local, task)?;
    save(ctx, &timer)?;
    writeln!(ctx.out, "{}", describe(&timer, ctx.now))?;
    Ok(())
}

/// Returns one line that shows the phase, the time, and the task.
fn describe(timer: &Timer, now: i64) -> String {
    let remaining = timer.remaining(now);
    let mut line = if remaining > 0 {
        format!("{} {}", timer.phase.name(), format_clock(remaining))
    } else {
        format!(
            "{} is over, {} ago",
            timer.phase.name(),
            format_clock(remaining)
        )
    };
    if let Some(task) = &timer.task {
        line.push_str("  ");
        line.push_str(task);
    }
    line
}

fn status(ctx: &mut Ctx<'_>, short: bool) -> CliResult<()> {
    let timer = load(ctx)?;
    match (timer, short) {
        (None, true) => {}
        (None, false) => writeln!(ctx.out, "no timer runs")?,
        (Some(timer), true) => {
            let remaining = timer.remaining(ctx.now);
            if remaining > 0 {
                writeln!(ctx.out, "{}", format_clock(remaining))?;
            } else {
                writeln!(ctx.out, "{} is over", timer.phase.name())?;
            }
        }
        (Some(timer), false) => writeln!(ctx.out, "{}", describe(&timer, ctx.now))?,
    }
    Ok(())
}

fn stop(ctx: &mut Ctx<'_>) -> CliResult<()> {
    let Some(timer) = load(ctx)? else {
        writeln!(ctx.out, "no timer runs")?;
        return Ok(());
    };
    if timer.is_finished(ctx.now) {
        record(ctx, &timer)?;
    } else {
        // A phase that a person stops early is not in the log.
        writeln!(
            ctx.out,
            "stopped the {} timer after {}. The log does not get a session.",
            timer.phase.name(),
            format_clock(timer.elapsed(ctx.now))
        )?;
    }
    clear(ctx)
}

/// Sleeps until the end of the timer, then rings the bell of the terminal
/// and runs the `on_finish` command of the config file.
fn wait(ctx: &mut Ctx<'_>) -> CliResult<()> {
    let Some(timer) = load(ctx)? else {
        return fail("no timer runs. Start one with `cairn pomo start`.");
    };
    let remaining = timer.remaining(ctx.now);
    if remaining > 0 {
        thread::sleep(Duration::from_secs(remaining.unsigned_abs()));
    }
    let message = match &timer.task {
        Some(task) => format!("{} is over: {task}", timer.phase.name()),
        None => format!("{} is over", timer.phase.name()),
    };
    writeln!(ctx.out, "{BELL}{message}")?;
    if let Some(command) = &ctx.on_finish {
        // The setting can contain arguments, as in `notify-send Cairn`. The
        // message is the last argument.
        let mut words = command.split_whitespace();
        if let Some(program) = words.next() {
            Command::new(program).args(words).arg(&message).status()?;
        }
    }
    Ok(())
}

fn log(ctx: &mut Ctx<'_>, days: u32) -> CliResult<()> {
    let Some(first) = ctx.today.add_days(1 - i64::from(days.max(1))) else {
        return fail("the number of days is too large");
    };
    let sessions: Vec<Session> = read_log(&ctx.storage)?
        .into_iter()
        .filter(|session| session.start.date >= first && session.start.date <= ctx.today)
        .collect();
    for session in &sessions {
        writeln!(ctx.out, "{}", session.to_line())?;
    }
    // The total counts the breaks as working time, because a break is part
    // of the pomodoro cycle.
    let minutes: u32 = sessions.iter().map(|session| session.minutes).sum();
    let breaks = sessions
        .iter()
        .filter(|session| session.phase.is_break())
        .count();
    let work = sessions.len() - breaks;
    writeln!(
        ctx.out,
        "work sessions: {work}, breaks: {breaks}, minutes: {minutes}"
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::app::testing::{cairn, cairn_at, file, NOW};

    /// A number of minutes in seconds.
    const fn minutes(count: i64) -> i64 {
        count * 60
    }

    #[test]
    fn a_work_session_that_is_over_goes_to_the_log() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(
            dir.join("todo.txt"),
            "(A) 2026-11-20 Order the tiles +kitchen\n",
        )
        .unwrap();

        assert_eq!(
            cairn(dir, &["pomo", "status"], "").unwrap(),
            "no timer runs\n"
        );
        assert_eq!(cairn(dir, &["pomo", "status", "--short"], "").unwrap(), "");
        assert_eq!(
            cairn(dir, &["pomo", "start", "todo:1"], "").unwrap(),
            "work 25:00  Order the tiles +kitchen\n"
        );

        let later = NOW + minutes(6) + 18;
        assert_eq!(
            cairn_at(dir, &["pomo", "status"], "", later).unwrap(),
            "work 18:42  Order the tiles +kitchen\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "status", "--short"], "", later).unwrap(),
            "18:42\n"
        );
        // A second timer cannot start while one runs.
        let error = cairn_at(dir, &["pomo", "start"], "", later).unwrap_err();
        assert!(error.to_string().contains("18:42 left"), "{error}");

        let after = NOW + minutes(27);
        assert_eq!(
            cairn_at(dir, &["pomo", "status"], "", after).unwrap(),
            "work is over, 02:00 ago  Order the tiles +kitchen\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "status", "--short"], "", after).unwrap(),
            "work is over\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], "", after).unwrap(),
            "logged  2026-11-27 10:30 25m Order the tiles +kitchen\n"
        );
        assert_eq!(
            file(dir, "pomodoro.txt"),
            "2026-11-27 10:30 25m Order the tiles +kitchen\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "status"], "", after).unwrap(),
            "no timer runs\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], "", after).unwrap(),
            "no timer runs\n"
        );
    }

    #[test]
    fn a_session_that_stops_early_is_not_in_the_log() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        assert_eq!(
            cairn(dir, &["pomo", "start", "--minutes", "50"], "").unwrap(),
            "work 50:00\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], "", NOW + minutes(12) + 3).unwrap(),
            "stopped the work timer after 12:03. The log does not get a session.\n"
        );
        assert_eq!(file(dir, "pomodoro.txt"), "");
        assert_eq!(
            cairn(dir, &["pomo", "status"], "").unwrap(),
            "no timer runs\n"
        );
    }

    #[test]
    fn the_next_phase_logs_the_session_that_is_over() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        cairn(dir, &["pomo", "start"], "").unwrap();
        // A break that starts after the end of the work logs the work.
        assert_eq!(
            cairn_at(dir, &["pomo", "break"], "", NOW + minutes(25)).unwrap(),
            "logged  2026-11-27 10:30 25m\nshort-break 05:00\n"
        );
        // The break is over, so the next work session can start. The break
        // goes to the log too.
        assert_eq!(
            cairn_at(dir, &["pomo", "start"], "", NOW + minutes(31)).unwrap(),
            "logged  2026-11-27 10:30 5m phase:short-break\nwork 25:00\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], "", NOW + minutes(60)).unwrap(),
            "logged  2026-11-27 10:30 25m\n"
        );
        assert_eq!(
            cairn(dir, &["pomo", "break", "--long"], "").unwrap(),
            "long-break 15:00\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], "", NOW + minutes(20)).unwrap(),
            "logged  2026-11-27 10:30 15m phase:long-break\n"
        );
        assert_eq!(
            file(dir, "pomodoro.txt"),
            "2026-11-27 10:30 25m\n\
             2026-11-27 10:30 5m phase:short-break\n\
             2026-11-27 10:30 25m\n\
             2026-11-27 10:30 15m phase:long-break\n"
        );
        // The total counts the breaks as working time.
        assert_eq!(
            cairn(dir, &["pomo", "log"], "").unwrap(),
            "2026-11-27 10:30 25m\n\
             2026-11-27 10:30 5m phase:short-break\n\
             2026-11-27 10:30 25m\n\
             2026-11-27 10:30 15m phase:long-break\n\
             work sessions: 2, breaks: 2, minutes: 70\n"
        );
    }

    #[test]
    fn a_break_that_stops_early_is_not_in_the_log() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        cairn(dir, &["pomo", "break"], "").unwrap();
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], "", NOW + minutes(2)).unwrap(),
            "stopped the short-break timer after 02:00. The log does not get a session.\n"
        );
        assert_eq!(file(dir, "pomodoro.txt"), "");
    }

    #[test]
    fn a_long_break_follows_four_sessions_of_today() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(
            dir.join("pomodoro.txt"),
            "2026-11-26 09:00 25m Yesterday\n\
             2026-11-27 08:00 25m One\n\
             2026-11-27 08:30 25m Two\n\
             2026-11-27 09:00 25m Three\n",
        )
        .unwrap();
        cairn(dir, &["pomo", "start"], "").unwrap();
        assert_eq!(
            cairn_at(dir, &["pomo", "break"], "", NOW + minutes(25)).unwrap(),
            "logged  2026-11-27 10:30 25m\nlong-break 15:00\n"
        );
        assert_eq!(
            cairn(dir, &["pomo", "log"], "").unwrap(),
            "2026-11-27 08:00 25m One\n\
             2026-11-27 08:30 25m Two\n\
             2026-11-27 09:00 25m Three\n\
             2026-11-27 10:30 25m\n\
             work sessions: 4, breaks: 0, minutes: 100\n"
        );
        let two_days = cairn(dir, &["pomo", "log", "--days", "2"], "").unwrap();
        assert!(
            two_days.ends_with("work sessions: 5, breaks: 0, minutes: 125\n"),
            "{two_days}"
        );

        // A break in the log does not count toward the next long break.
        cairn_at(dir, &["pomo", "stop"], "", NOW + minutes(45)).unwrap();
        cairn(dir, &["pomo", "start"], "").unwrap();
        assert_eq!(
            cairn_at(dir, &["pomo", "break"], "", NOW + minutes(25)).unwrap(),
            "logged  2026-11-27 10:30 25m\nshort-break 05:00\n"
        );
    }

    #[test]
    fn wait_returns_when_the_timer_is_over() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        assert!(cairn(dir, &["pomo", "wait"], "").is_err());
        cairn(dir, &["pomo", "start"], "").unwrap();
        assert_eq!(
            cairn_at(dir, &["pomo", "wait"], "", NOW + minutes(25)).unwrap(),
            "\u{7}work is over\n"
        );
    }

    #[test]
    fn a_missing_task_is_an_error_and_starts_nothing() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        assert!(cairn(dir, &["pomo", "start", "todo:9"], "").is_err());
        assert_eq!(
            cairn(dir, &["pomo", "status"], "").unwrap(),
            "no timer runs\n"
        );
    }
}
