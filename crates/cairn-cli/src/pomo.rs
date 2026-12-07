//! The `cairn pomo` commands.
//!
//! No process runs while a timer runs. `start` and `break` write the timer
//! to `pomodoro.state` in the vault, so every device that opens the vault
//! shows the same timer. `status`, `stop`, and `wait` read that file and
//! compare it with the current time. A work session or a break that ran to
//! its end goes to `pomodoro.txt` in the vault. `log` reads `pomodoro.txt`.

use std::thread;
use std::time::Duration;

use cairn_core::pomodoro::{
    self, Phase, Session, Stopped, Timer, append_session, clear_timer, format_clock, load_timer,
    read_log, save_timer,
};
use cairn_core::{CheckedRef, Storage, Vault};

use crate::app::{CliResult, Clock, Ctx, fail, run_command};
use crate::cli::PomoCommand;
use crate::config::ON_FINISH_SETTING;

/// The longest sleep of `cairn pomo wait` before it reads the clock and the
/// timer again.
const WAIT_STEP: Duration = Duration::from_secs(5);
/// The character that makes a terminal ring its bell.
const BELL: char = '\u{7}';
/// The line that the commands show when no timer is stored.
const NO_TIMER: &str = "no timer runs";

pub fn run(command: PomoCommand, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let lines = match command {
        PomoCommand::Start { task, minutes } => {
            let task = task
                .map(|reference| task_text(ctx, reference))
                .transpose()?;
            start_work(ctx, task.as_deref(), minutes)?
        }
        PomoCommand::Break { long, minutes } => start_break(ctx, long, minutes)?,
        PomoCommand::Status { short } => status(ctx, short)?,
        PomoCommand::Stop => stop(ctx)?,
        // `wait` prints its line at the end of the timer, not at once.
        PomoCommand::Wait => return wait(ctx),
        PomoCommand::Log { days } => log(ctx, days)?,
    };
    for line in lines {
        writeln!(ctx.out, "{line}")?;
    }
    Ok(())
}

/// Starts a work session, on a task or on nothing. Without `minutes`, the
/// session has the length from the settings. Returns the lines that tell
/// the person what happened. The functions that change the timer return
/// their lines and do not print, because the full-screen interface shows
/// the lines in its status line.
pub fn start_work(
    ctx: &mut Ctx<'_>,
    task: Option<&str>,
    minutes: Option<u32>,
) -> CliResult<Vec<String>> {
    let mut lines = settle(ctx)?;
    let minutes = minutes.unwrap_or(ctx.settings.pomo.work);
    lines.push(start(ctx, Phase::Work, minutes, task)?);
    Ok(lines)
}

/// Starts a break. Without `long`, the number of work sessions of today
/// selects a short break or a long break. Returns the lines that tell the
/// person what happened.
pub fn start_break(ctx: &mut Ctx<'_>, long: bool, minutes: Option<u32>) -> CliResult<Vec<String>> {
    let mut lines = settle(ctx)?;
    let sessions = read_log(&ctx.storage)?;
    let lengths = &ctx.settings.pomo;
    let phase = pomodoro::next_break(lengths, &sessions, ctx.clock.today(), long);
    let minutes = minutes.unwrap_or(lengths.minutes(phase));
    lines.push(start(ctx, phase, minutes, None)?);
    Ok(lines)
}

/// Returns one line about the timer for the status line of the full-screen
/// interface: the phase, the time that remains, and the task. The phase
/// also comes alone, for the color of the line. Returns `None` if no timer
/// runs or the stored timer cannot be read.
pub fn summary<S: Storage + ?Sized>(storage: &S, now: i64) -> Option<(Phase, String)> {
    let timer = load_timer(storage).ok()??;
    Some((timer.phase, describe(&timer, now)))
}

/// Removes the stored timer before a new timer starts. [`settle`] of
/// `cairn-core` has the rules: a timer that still runs is an error, and a
/// phase that is over goes to the log. Returns the line about the logged
/// session, if there is one.
fn settle(ctx: &mut Ctx<'_>) -> CliResult<Vec<String>> {
    let timer = load_timer(&ctx.storage)?;
    let Some(session) = pomodoro::settle(timer.as_ref(), ctx.clock.now)? else {
        return Ok(Vec::new());
    };
    let line = record(ctx, &session)?;
    clear_timer(&mut ctx.storage)?;
    Ok(vec![line])
}

/// Adds a finished session to the log, and returns the line for the
/// person. A break goes to the log too, so the log shows the whole time of
/// the pomodoro cycle.
fn record(ctx: &mut Ctx<'_>, session: &Session) -> CliResult<String> {
    append_session(&mut ctx.storage, session)?;
    Ok(format!("logged  {}", session.to_line()))
}

/// Returns the text of a task for the timer: the body, without the
/// priority and the dates at the start of the line.
fn task_text(ctx: &Ctx<'_>, reference: CheckedRef) -> CliResult<String> {
    let vault = Vault::load(&ctx.storage)?;
    let (_, task) = vault.task(&reference)?;
    Ok(pomodoro::task_text(task))
}

/// Stores a new timer and returns the line that describes it.
fn start(ctx: &mut Ctx<'_>, phase: Phase, minutes: u32, task: Option<&str>) -> CliResult<String> {
    let timer = Timer::start(phase, minutes, ctx.clock.now, ctx.clock.local, task)?;
    save_timer(&mut ctx.storage, &timer)?;
    Ok(describe(&timer, ctx.clock.now))
}

/// Returns one line that shows the phase, the time, and the task.
fn describe(timer: &Timer, now: i64) -> String {
    let remaining = timer.remaining(now);
    let mut line = if remaining > 0 {
        format!("{} {}", timer.phase.name(), format_clock(remaining))
    } else {
        format!("{}, {} ago", over(timer), format_clock(remaining))
    };
    if let Some(task) = &timer.task {
        line.push_str("  ");
        line.push_str(task);
    }
    line
}

/// Returns the text that says that the phase of a timer is over.
fn over(timer: &Timer) -> String {
    format!("{} is over", timer.phase.name())
}

fn status(ctx: &Ctx<'_>, short: bool) -> CliResult<Vec<String>> {
    let timer = load_timer(&ctx.storage)?;
    let lines = match (timer, short) {
        (None, true) => Vec::new(),
        (None, false) => vec![NO_TIMER.to_string()],
        (Some(timer), true) => {
            let remaining = timer.remaining(ctx.clock.now);
            if remaining > 0 {
                vec![format_clock(remaining)]
            } else {
                vec![over(&timer)]
            }
        }
        (Some(timer), false) => vec![describe(&timer, ctx.clock.now)],
    };
    Ok(lines)
}

/// Stops the timer. A phase that is over goes to the log. Returns the lines
/// that tell the person what happened.
pub fn stop(ctx: &mut Ctx<'_>) -> CliResult<Vec<String>> {
    let Some(timer) = load_timer(&ctx.storage)? else {
        return Ok(vec![NO_TIMER.to_string()]);
    };
    let line = match timer.stop(ctx.clock.now) {
        Stopped::Finished(session) => record(ctx, &session)?,
        Stopped::Early(phase, elapsed) => format!(
            "stopped the {} timer after {}. The log does not get a session.",
            phase.name(),
            format_clock(elapsed)
        ),
    };
    clear_timer(&mut ctx.storage)?;
    Ok(vec![line])
}

/// Sleeps until the end of the timer, then rings the bell of the terminal
/// and runs the `on_finish` command of the config file.
///
/// The command sleeps in short steps, and reads the clock and the timer
/// again after each one. The clock of the system goes on while the
/// computer sleeps, so the bell rings on time after a wake. Another command
/// or another device can stop the timer, and then this command ends without
/// the bell, or start a new one, and then this command waits for the new
/// one.
fn wait(ctx: &mut Ctx<'_>) -> CliResult<()> {
    let Some(mut timer) = load_timer(&ctx.storage)? else {
        return fail("no timer runs. Start one with `cairn pomo start`.");
    };
    loop {
        let remaining = timer.remaining(ctx.clock.now);
        if remaining <= 0 {
            break;
        }
        thread::sleep(Duration::from_secs(remaining.unsigned_abs()).min(WAIT_STEP));
        if let Some(clock) = Clock::read() {
            ctx.clock = clock;
        }
        match load_timer(&ctx.storage)? {
            Some(next) => timer = next,
            None => {
                writeln!(ctx.out, "the timer was stopped before its end")?;
                return Ok(());
            }
        }
    }
    let message = match &timer.task {
        Some(task) => format!("{}: {task}", over(&timer)),
        None => over(&timer),
    };
    writeln!(ctx.out, "{BELL}{message}")?;
    if let Some(command) = ctx.config.on_finish() {
        // The setting can contain arguments, as in `notify-send Cairn`. The
        // message is the last argument.
        run_command(ON_FINISH_SETTING, &command, [message.as_str()])?;
    }
    Ok(())
}

/// Returns the sessions of the last `days` days in the log, and a line with
/// their totals. `days` is at least 1, which is today.
fn log(ctx: &Ctx<'_>, days: u32) -> CliResult<Vec<String>> {
    let Some(first) = ctx.clock.today().add_days(1 - i64::from(days)) else {
        return fail("the number of days is too large");
    };
    let sessions: Vec<Session> = read_log(&ctx.storage)?
        .into_iter()
        .filter(|session| (first..=ctx.clock.today()).contains(&session.start.date()))
        .collect();
    let pomodoro::Totals {
        work,
        breaks,
        minutes,
    } = pomodoro::totals(&sessions);
    let mut lines: Vec<String> = sessions.iter().map(Session::to_line).collect();
    lines.push(format!(
        "work sessions: {work}, breaks: {breaks}, minutes: {minutes}"
    ));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use crate::app::testing::{NOW, cairn, cairn_at, file};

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

        assert_eq!(cairn(dir, &["pomo", "status"]).unwrap(), "no timer runs\n");
        assert_eq!(cairn(dir, &["pomo", "status", "--short"]).unwrap(), "");
        assert_eq!(
            cairn(dir, &["pomo", "start", "todo:1"]).unwrap(),
            "work 25:00  Order the tiles +kitchen\n"
        );

        let later = NOW + minutes(6) + 18;
        assert_eq!(
            cairn_at(dir, &["pomo", "status"], later).unwrap(),
            "work 18:42  Order the tiles +kitchen\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "status", "--short"], later).unwrap(),
            "18:42\n"
        );
        // A second timer cannot start while one runs.
        let error = cairn_at(dir, &["pomo", "start"], later).unwrap_err();
        assert!(error.to_string().contains("18:42 left"), "{error}");

        let after = NOW + minutes(27);
        assert_eq!(
            cairn_at(dir, &["pomo", "status"], after).unwrap(),
            "work is over, 02:00 ago  Order the tiles +kitchen\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "status", "--short"], after).unwrap(),
            "work is over\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], after).unwrap(),
            "logged  2026-11-27 10:30 25m Order the tiles +kitchen\n"
        );
        assert_eq!(
            file(dir, "pomodoro.txt"),
            "2026-11-27 10:30 25m Order the tiles +kitchen\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "status"], after).unwrap(),
            "no timer runs\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], after).unwrap(),
            "no timer runs\n"
        );
    }

    #[test]
    fn a_session_that_stops_early_is_not_in_the_log() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        assert_eq!(
            cairn(dir, &["pomo", "start", "--minutes", "50"]).unwrap(),
            "work 50:00\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], NOW + minutes(12) + 3).unwrap(),
            "stopped the work timer after 12:03. The log does not get a session.\n"
        );
        assert_eq!(file(dir, "pomodoro.txt"), "");
        assert_eq!(cairn(dir, &["pomo", "status"]).unwrap(), "no timer runs\n");
    }

    #[test]
    fn a_length_of_zero_minutes_changes_nothing() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        cairn(dir, &["pomo", "start"]).unwrap();
        // The work session is over. The command fails before it logs the
        // session, so the next command still logs it.
        let later = NOW + minutes(25);
        assert!(cairn_at(dir, &["pomo", "break", "--minutes", "0"], later).is_err());
        assert!(cairn_at(dir, &["pomo", "start", "--minutes", "0"], later).is_err());
        assert!(!dir.join("pomodoro.txt").exists());
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], later).unwrap(),
            "logged  2026-11-27 10:30 25m\n"
        );
    }

    #[test]
    fn the_next_phase_logs_the_session_that_is_over() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        cairn(dir, &["pomo", "start"]).unwrap();
        // A break that starts after the end of the work logs the work.
        assert_eq!(
            cairn_at(dir, &["pomo", "break"], NOW + minutes(25)).unwrap(),
            "logged  2026-11-27 10:30 25m\nshort-break 05:00\n"
        );
        // The break is over, so the next work session can start. The break
        // goes to the log too.
        assert_eq!(
            cairn_at(dir, &["pomo", "start"], NOW + minutes(31)).unwrap(),
            "logged  2026-11-27 10:30 5m phase:short-break\nwork 25:00\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], NOW + minutes(60)).unwrap(),
            "logged  2026-11-27 10:30 25m\n"
        );
        assert_eq!(
            cairn(dir, &["pomo", "break", "--long"]).unwrap(),
            "long-break 15:00\n"
        );
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], NOW + minutes(20)).unwrap(),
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
            cairn(dir, &["pomo", "log"]).unwrap(),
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
        cairn(dir, &["pomo", "break"]).unwrap();
        assert_eq!(
            cairn_at(dir, &["pomo", "stop"], NOW + minutes(2)).unwrap(),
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
        cairn(dir, &["pomo", "start"]).unwrap();
        assert_eq!(
            cairn_at(dir, &["pomo", "break"], NOW + minutes(25)).unwrap(),
            "logged  2026-11-27 10:30 25m\nlong-break 15:00\n"
        );
        assert_eq!(
            cairn(dir, &["pomo", "log"]).unwrap(),
            "2026-11-27 08:00 25m One\n\
             2026-11-27 08:30 25m Two\n\
             2026-11-27 09:00 25m Three\n\
             2026-11-27 10:30 25m\n\
             work sessions: 4, breaks: 0, minutes: 100\n"
        );
        let two_days = cairn(dir, &["pomo", "log", "--days", "2"]).unwrap();
        assert!(
            two_days.ends_with("work sessions: 5, breaks: 0, minutes: 125\n"),
            "{two_days}"
        );

        // A break in the log does not count toward the next long break.
        cairn_at(dir, &["pomo", "stop"], NOW + minutes(45)).unwrap();
        cairn(dir, &["pomo", "start"]).unwrap();
        assert_eq!(
            cairn_at(dir, &["pomo", "break"], NOW + minutes(25)).unwrap(),
            "logged  2026-11-27 10:30 25m\nshort-break 05:00\n"
        );
    }

    #[test]
    fn wait_returns_when_the_timer_is_over() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        assert!(cairn(dir, &["pomo", "wait"]).is_err());
        cairn(dir, &["pomo", "start"]).unwrap();
        assert_eq!(
            cairn_at(dir, &["pomo", "wait"], NOW + minutes(25)).unwrap(),
            "\u{7}work is over\n"
        );
    }

    #[test]
    fn the_timer_is_a_file_in_its_vault() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let (first, second) = (first.path(), second.path());
        cairn(first, &["pomo", "start", "--minutes", "50"]).unwrap();
        assert_eq!(
            file(first, "pomodoro.state"),
            "phase=work\nstarted_at=1795775400\nseconds=3000\nstarted_local=2026-11-27 10:30\n"
        );
        // Another vault has its own timer.
        assert_eq!(
            cairn(second, &["pomo", "status"]).unwrap(),
            "no timer runs\n"
        );
        cairn(second, &["pomo", "start"]).unwrap();

        // A copy of the file, as a sync tool makes it on another device,
        // gives the same timer there.
        let other = tempfile::tempdir().unwrap();
        let other = other.path();
        std::fs::copy(first.join("pomodoro.state"), other.join("pomodoro.state")).unwrap();
        let later = NOW + minutes(6) + 18;
        assert_eq!(
            cairn_at(other, &["pomo", "status"], later).unwrap(),
            "work 43:42\n"
        );
        // The device that ends the timer logs the session and removes the
        // file.
        assert_eq!(
            cairn_at(other, &["pomo", "stop"], NOW + minutes(50)).unwrap(),
            "logged  2026-11-27 10:30 50m\n"
        );
        assert_eq!(file(other, "pomodoro.txt"), "2026-11-27 10:30 50m\n");
        assert!(!other.join("pomodoro.state").exists());
        // The timer of the other vault still runs.
        assert_eq!(
            cairn_at(second, &["pomo", "status", "--short"], NOW + minutes(5)).unwrap(),
            "20:00\n"
        );
    }

    #[test]
    fn a_broken_timer_file_is_an_error_that_names_the_file() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("pomodoro.state"), "phase=nap\n").unwrap();
        let error = cairn(dir, &["pomo", "status"]).unwrap_err();
        assert!(error.to_string().contains("pomodoro.state"), "{error}");
        // The file stays as it is, so the person can repair it.
        assert_eq!(file(dir, "pomodoro.state"), "phase=nap\n");
    }

    #[test]
    fn a_missing_task_is_an_error_and_starts_nothing() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        assert!(cairn(dir, &["pomo", "start", "todo:9"]).is_err());
        assert_eq!(cairn(dir, &["pomo", "status"]).unwrap(), "no timer runs\n");
    }
}
