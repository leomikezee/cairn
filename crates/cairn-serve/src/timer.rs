//! The timer API: the pomodoro timer of the vault. The timer is
//! `pomodoro.state` in the vault, so the web app, the terminal, and every
//! other browser share one timer. The start and the stop follow the rules
//! of [`pomodoro::start`] and [`pomodoro::stop_timer`], the same functions
//! as `cairn pomo`.
//!
//! The server sends the seconds that remain at the time of the answer, and
//! the browser counts down from there. A change of the file reaches the
//! browser as a live update, and the browser reads the timer again.

use std::sync::Arc;

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use cairn_core::date::LocalTime;
use cairn_core::pomodoro::{
    self, Lengths, Start, Stopped, Timer, format_clock, load_timer, read_log, sessions_on,
};
use cairn_core::{CheckedRef, Error};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::api::{ApiError, Loaded, answer, change};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/timer", get(timer))
        .route("/api/timer/start", post(start_work))
        .route("/api/timer/break", post(start_break))
        .route("/api/timer/stop", post(stop))
}

/// The timer that runs, as the browser shows it.
#[derive(Debug, Clone, Serialize)]
pub struct TimerView {
    /// `work`, `short-break`, or `long-break`.
    pub phase: &'static str,
    /// The length of the phase in seconds.
    pub seconds: i64,
    /// The seconds that remain at the time of the answer. The value is 0 or
    /// less after the end of the phase.
    pub remaining: i64,
    /// The start as `YYYY-MM-DD HH:MM` in the time zone of the person.
    pub started: String,
    /// The text of the task of a work session.
    pub task: Option<String>,
}

impl TimerView {
    fn of(timer: &Timer, now: i64) -> TimerView {
        TimerView {
            phase: timer.phase.name(),
            seconds: timer.seconds,
            remaining: timer.remaining(now),
            started: format!(
                "{} {}",
                timer.started_local.date(),
                timer.started_local.time()
            ),
            task: timer.task.clone(),
        }
    }
}

/// The answer of every request of the timer.
#[derive(Debug, Clone, Serialize)]
pub struct TimerAnswer {
    /// The timer of the vault, or `null`.
    pub timer: Option<TimerView>,
    /// The work sessions of today in the log.
    pub work_today: usize,
    /// The lengths of the phases, from the settings of the vault.
    pub lengths: Lengths,
    /// The lines for the person about a change, such as `logged  ...`.
    pub messages: Vec<String>,
}

/// Builds the answer from the vault as it is now.
fn timer_answer(loaded: &Loaded, now: i64, messages: Vec<String>) -> Result<TimerAnswer, ApiError> {
    let sessions = read_log(&loaded.storage)?;
    Ok(TimerAnswer {
        timer: load_timer(&loaded.storage)?.map(|timer| TimerView::of(&timer, now)),
        work_today: sessions_on(&sessions, loaded.today),
        lengths: loaded.settings.pomo,
        messages,
    })
}

#[derive(Debug, Default, Deserialize)]
struct WorkBody {
    /// The task that the work is for, by its reference with the code of its
    /// line.
    #[serde(rename = "ref")]
    reference: Option<String>,
    minutes: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
struct BreakBody {
    #[serde(default)]
    long: bool,
    minutes: Option<u32>,
}

/// Returns the line that describes a timer that starts, such as
/// `work 25:00  Order the tiles`.
fn describe(timer: &Timer) -> String {
    match &timer.task {
        Some(task) => format!(
            "{} {}  {task}",
            timer.phase.name(),
            format_clock(timer.seconds)
        ),
        None => format!("{} {}", timer.phase.name(), format_clock(timer.seconds)),
    }
}

/// Starts a phase and answers with the timer and the lines for the person.
fn begin(
    loaded: &mut Loaded,
    now: i64,
    local: LocalTime,
    start: Start<'_>,
) -> Result<TimerAnswer, ApiError> {
    let lengths = loaded.settings.pomo;
    let started = pomodoro::start(&mut loaded.storage, &lengths, start, now, local)?;
    let mut messages: Vec<String> = started
        .logged
        .iter()
        .map(|session| format!("logged  {}", session.to_line()))
        .collect();
    messages.push(describe(&started.timer));
    timer_answer(loaded, now, messages)
}

/// The timer of the vault.
async fn timer(State(state): State<Arc<AppState>>) -> Result<Json<TimerAnswer>, ApiError> {
    let now = state.seconds();
    answer(state, move |loaded| timer_answer(&loaded, now, Vec::new())).await
}

/// Starts a work session, on a task or on nothing.
async fn start_work(
    State(state): State<Arc<AppState>>,
    Json(body): Json<WorkBody>,
) -> Result<Json<TimerAnswer>, ApiError> {
    let now = state.seconds();
    change(state, move |loaded, local| {
        let task = match body.reference.as_deref() {
            Some(text) => {
                let reference: CheckedRef = text
                    .parse()
                    .map_err(|error: Error| ApiError::BadRequest(error.to_string()))?;
                let (_, task) = loaded.vault.task(&reference)?;
                Some(pomodoro::task_text(task))
            }
            None => None,
        };
        let start = Start::Work {
            task: task.as_deref(),
            minutes: body.minutes,
        };
        begin(loaded, now, local, start)
    })
    .await
}

/// Starts a break. Without `long`, the work sessions of today choose a
/// short break or a long break.
async fn start_break(
    State(state): State<Arc<AppState>>,
    Json(body): Json<BreakBody>,
) -> Result<Json<TimerAnswer>, ApiError> {
    let now = state.seconds();
    change(state, move |loaded, local| {
        let start = Start::Break {
            long: body.long,
            minutes: body.minutes,
        };
        begin(loaded, now, local, start)
    })
    .await
}

/// Stops the timer. A phase that ran to its end goes to the log.
async fn stop(State(state): State<Arc<AppState>>) -> Result<Json<TimerAnswer>, ApiError> {
    let now = state.seconds();
    change(state, move |loaded, _| {
        let message = match pomodoro::stop_timer(&mut loaded.storage, now)? {
            None => "no timer runs".to_string(),
            Some(Stopped::Finished(session)) => format!("logged  {}", session.to_line()),
            Some(Stopped::Early(phase, elapsed)) => format!(
                "stopped the {} timer after {}. The log does not get a session.",
                phase.name(),
                format_clock(elapsed)
            ),
        };
        timer_answer(loaded, now, vec![message])
    })
    .await
}

#[cfg(test)]
mod tests;
