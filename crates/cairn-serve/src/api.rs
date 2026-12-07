//! The read API: the data of every view of the web UI, as JSON.
//!
//! Each request reads the vault again, as a command of `cairn` does, so an
//! answer always shows the files as they are now. The notes are read only
//! for the views that show them. The reads run on a thread for blocking
//! work, so a large vault does not stop the server.
//!
//! [`crate::model`] has the JSON types.

use std::sync::{Arc, PoisonError};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use cairn_core::date::LocalTime;
use cairn_core::{
    Date, DirStorage, Error, Filter, ListKind, NoteIndex, Settings, Show, Vault, agenda, browse,
    calendar, pomodoro,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::AppState;
use crate::model::{
    DayCounts, DayView, DueTask, FolderItem, FolderView, MonthDetail, MonthView, NoteSummary,
    NoteView, ProjectDetail, ProjectView, ReviewView, SettingsView, TaskList, TaskView, YearView,
};

/// How far the agenda looks ahead when the request names no last day.
const AGENDA_DAYS: i64 = 366;

/// The words of the `show` parameter.
const SHOW_OPEN: &str = "open";
const SHOW_COMPLETED: &str = "completed";
const SHOW_ALL: &str = "all";

/// The name of the list of the next actions in [`TaskList`].
const NEXT_NAME: &str = "next";

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/settings", get(settings))
        .route("/api/lists/{list}", get(list))
        .route("/api/next", get(next))
        .route("/api/tasks", get(tasks))
        .route("/api/projects", get(projects))
        .route("/api/projects/{name}", get(project))
        .route("/api/agenda", get(agenda_list))
        .route("/api/days/{date}", get(day))
        .route("/api/month", get(month))
        .route("/api/year", get(year))
        .route("/api/review", get(review))
        .route("/api/notes/folder", get(folder))
        .route("/api/notes/note", get(note))
        .route("/api/notes/search", get(search))
}

/// An answer that is not a success. The body is `{"error": "<message>"}`.
#[derive(Debug)]
pub enum ApiError {
    /// The request has a value that the server cannot read.
    BadRequest(String),
    /// The request names a list, a note, or a task that does not exist.
    NotFound(String),
    /// An error of `cairn-core`.
    Core(Error),
    /// The server cannot answer, for example without a date from the clock.
    Internal(String),
}

impl From<Error> for ApiError {
    fn from(error: Error) -> ApiError {
        ApiError::Core(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            ApiError::NotFound(message) => (StatusCode::NOT_FOUND, message),
            ApiError::Internal(message) => (StatusCode::INTERNAL_SERVER_ERROR, message),
            ApiError::Core(error) => {
                let status = match &error {
                    Error::NoList(_) | Error::NoTask(_) | Error::NoTemplate(_) => {
                        StatusCode::NOT_FOUND
                    }
                    // Another program changed a file after the browser read
                    // it. The browser reads it again.
                    // A timer runs, maybe started on another device.
                    Error::Changed(_) | Error::LineChanged(_) | Error::TimerRuns(..) => {
                        StatusCode::CONFLICT
                    }
                    Error::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
                    _ => StatusCode::BAD_REQUEST,
                };
                (status, error.to_string())
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// The vault as one request reads it.
pub(crate) struct Loaded {
    pub(crate) storage: DirStorage,
    pub(crate) settings: Settings,
    /// The todo lists, with the rules of the settings file.
    pub(crate) vault: Vault,
    /// The date that decides what the views hide.
    pub(crate) today: Date,
}

impl Loaded {
    pub(crate) fn read(state: &AppState) -> Result<Loaded, ApiError> {
        let storage = DirStorage::new(&state.vault);
        let settings = Settings::load(&storage)?;
        let vault = Vault::load(&storage)?.with_rules(settings.rules());
        let today = state.today().ok_or_else(|| {
            ApiError::Internal(
                "the clock of the server has a date that Cairn does not support".into(),
            )
        })?;
        Ok(Loaded {
            storage,
            settings,
            vault,
            today,
        })
    }

    pub(crate) fn notes(&self) -> Result<NoteIndex, ApiError> {
        Ok(NoteIndex::load(&self.storage)?)
    }

    fn sessions(&self) -> Result<Vec<pomodoro::Session>, ApiError> {
        Ok(pomodoro::read_log(&self.storage)?)
    }
}

/// Reads the vault on a thread for blocking work, and answers with what
/// `build` makes of it.
pub(crate) async fn answer<T, F>(state: Arc<AppState>, build: F) -> Result<Json<T>, ApiError>
where
    T: Serialize + Send + 'static,
    F: FnOnce(Loaded) -> Result<T, ApiError> + Send + 'static,
{
    tokio::task::spawn_blocking(move || build(Loaded::read(&state)?))
        .await
        .map_err(|error| ApiError::Internal(error.to_string()))?
        .map(Json)
}

/// Changes the vault on a thread for blocking work, and answers with what
/// `build` returns. `build` gets the vault as it is now and the time of the
/// request. One change runs at a time, so a change always reads the files
/// that the change before it wrote.
pub(crate) async fn change<T, F>(state: Arc<AppState>, build: F) -> Result<Json<T>, ApiError>
where
    T: Serialize + Send + 'static,
    F: FnOnce(&mut Loaded, LocalTime) -> Result<T, ApiError> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        // A change that panicked leaves the files as they were, so the next
        // change can still run.
        let _turn = state.writes.lock().unwrap_or_else(PoisonError::into_inner);
        let mut loaded = Loaded::read(&state)?;
        let now = state.now().ok_or_else(|| {
            ApiError::Internal(
                "the clock of the server has a date that Cairn does not support".into(),
            )
        })?;
        build(&mut loaded, now)
    })
    .await
    .map_err(|error| ApiError::Internal(error.to_string()))?
    .map(Json)
}

/// Reads a date in the form `YYYY-MM-DD`.
pub(crate) fn parse_date(text: &str) -> Result<Date, ApiError> {
    Date::parse(text).ok_or_else(|| {
        ApiError::BadRequest(format!(
            "{text:?} is not a date. Write YYYY-MM-DD, such as 2026-11-27."
        ))
    })
}

/// Reads an optional date. Without one, the date is `today`.
fn date_or(text: Option<&str>, today: Date) -> Result<Date, ApiError> {
    text.map_or(Ok(today), parse_date)
}

/// Reads the `show` parameter. Without one, the value is `default`.
fn parse_show(text: Option<&str>, default: Show) -> Result<Show, ApiError> {
    match text {
        None => Ok(default),
        Some(SHOW_OPEN) => Ok(Show::Open),
        Some(SHOW_COMPLETED) => Ok(Show::Completed),
        Some(SHOW_ALL) => Ok(Show::All),
        Some(other) => Err(ApiError::BadRequest(format!(
            "show is {other:?}. Write {SHOW_OPEN}, {SHOW_COMPLETED}, or {SHOW_ALL}."
        ))),
    }
}

#[derive(Debug, Deserialize)]
struct ShowQuery {
    show: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TasksQuery {
    #[serde(default)]
    q: String,
    show: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UntilQuery {
    until: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DateQuery {
    date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PathQuery {
    path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
}

/// The date of the server and the settings of the vault.
async fn settings(State(state): State<Arc<AppState>>) -> Result<Json<SettingsView>, ApiError> {
    answer(state, |loaded| {
        Ok(SettingsView {
            today: loaded.today.to_string(),
            ganzhi: loaded.settings.ganzhi(),
            pomo: loaded.settings.pomo,
        })
    })
    .await
}

/// The tasks of one list, in file order, as the list rules show them. The
/// inbox and the todo list show their open tasks by default, and the
/// archive shows every task.
async fn list(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(query): Query<ShowQuery>,
) -> Result<Json<TaskList>, ApiError> {
    answer(state, move |loaded| {
        let kind: ListKind = name
            .parse()
            .map_err(|error: Error| ApiError::NotFound(error.to_string()))?;
        let default = if kind == ListKind::Done {
            Show::All
        } else {
            Show::Open
        };
        let filter = Filter {
            lists: vec![kind],
            show: parse_show(query.show.as_deref(), default)?,
            ..Filter::default()
        };
        Ok(TaskList {
            name: kind.name().to_string(),
            tasks: TaskView::all(&loaded.vault.listed(&filter, loaded.today)),
        })
    })
    .await
}

/// The next actions.
async fn next(State(state): State<Arc<AppState>>) -> Result<Json<TaskList>, ApiError> {
    answer(state, |loaded| {
        Ok(TaskList {
            name: NEXT_NAME.to_string(),
            tasks: TaskView::all(&loaded.vault.next_actions(loaded.today)),
        })
    })
    .await
}

/// The tasks that a query matches, such as `@home +kitchen tiles`, from
/// every list.
async fn tasks(
    State(state): State<Arc<AppState>>,
    Query(query): Query<TasksQuery>,
) -> Result<Json<Vec<TaskView>>, ApiError> {
    answer(state, move |loaded| {
        let filter = Filter {
            show: parse_show(query.show.as_deref(), Show::Open)?,
            ..Filter::from_query(&query.q)
        };
        Ok(TaskView::all(&loaded.vault.listed(&filter, loaded.today)))
    })
    .await
}

/// The projects with their counts.
async fn projects(State(state): State<Arc<AppState>>) -> Result<Json<Vec<ProjectView>>, ApiError> {
    answer(state, |loaded| {
        Ok(loaded
            .vault
            .project_summaries(loaded.today)
            .iter()
            .map(ProjectView::of)
            .collect())
    })
    .await
}

/// One project, by its name without the `+`: its open tasks and its notes.
async fn project(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<ProjectDetail>, ApiError> {
    answer(state, move |loaded| {
        let notes = loaded.notes()?;
        Ok(ProjectDetail {
            tasks: TaskView::all(&loaded.vault.open_in_project(&name)),
            notes: notes
                .of_project(&loaded.vault, &name)
                .into_iter()
                .map(NoteSummary::of)
                .collect(),
            name,
        })
    })
    .await
}

/// The open tasks with a due date up to `until`, overdue tasks included,
/// the earliest first.
async fn agenda_list(
    State(state): State<Arc<AppState>>,
    Query(query): Query<UntilQuery>,
) -> Result<Json<Vec<DueTask>>, ApiError> {
    answer(state, move |loaded| {
        let today = loaded.today;
        let until = match query.until.as_deref() {
            Some(text) => parse_date(text)?,
            None => today.add_days(AGENDA_DAYS).unwrap_or(today),
        };
        Ok(loaded
            .vault
            .agenda(today, until)
            .iter()
            .map(|(date, entry)| DueTask {
                date: date.to_string(),
                task: TaskView::of(entry),
            })
            .collect())
    })
    .await
}

/// One day: the tasks due and done, the journal note, and the pomodoro
/// sessions.
async fn day(
    State(state): State<Arc<AppState>>,
    Path(date): Path<String>,
) -> Result<Json<DayView>, ApiError> {
    answer(state, move |loaded| {
        let date = parse_date(&date)?;
        let notes = loaded.notes()?;
        let sessions = loaded.sessions()?;
        let day = agenda::day(&loaded.vault, &notes, &sessions, loaded.today, date);
        Ok(DayView::of(&day))
    })
    .await
}

/// The month of a date, Gregorian or 干支 as the settings say, with the
/// counts of its days. Without a date, the month of today.
async fn month(
    State(state): State<Arc<AppState>>,
    Query(query): Query<DateQuery>,
) -> Result<Json<MonthDetail>, ApiError> {
    answer(state, move |loaded| {
        let date = date_or(query.date.as_deref(), loaded.today)?;
        let month = calendar::month(loaded.settings.ganzhi(), date)
            .ok_or_else(|| ApiError::BadRequest(format!("Cairn has no calendar for {date}")))?;
        let notes = loaded.notes()?;
        let sessions = loaded.sessions()?;
        let summaries = agenda::day_summaries(
            &loaded.vault,
            &notes,
            &sessions,
            loaded.today,
            month.first(),
            month.last(),
        );
        Ok(MonthDetail {
            month: MonthView::of(&month),
            days: DayCounts::all(&summaries),
        })
    })
    .await
}

/// The year of a date, Gregorian or 干支 as the settings say, with the
/// counts of its days. Without a date, the year of today.
async fn year(
    State(state): State<Arc<AppState>>,
    Query(query): Query<DateQuery>,
) -> Result<Json<YearView>, ApiError> {
    answer(state, move |loaded| {
        let date = date_or(query.date.as_deref(), loaded.today)?;
        let no_year = || ApiError::BadRequest(format!("Cairn has no calendar for {date}"));
        let year = calendar::year(loaded.settings.ganzhi(), date).ok_or_else(no_year)?;
        let (first, last) = year.first().zip(year.last()).ok_or_else(no_year)?;
        let notes = loaded.notes()?;
        let sessions = loaded.sessions()?;
        let summaries =
            agenda::day_summaries(&loaded.vault, &notes, &sessions, loaded.today, first, last);
        Ok(YearView {
            months: year.months().iter().map(MonthView::of).collect(),
            days: DayCounts::all(&summaries),
        })
    })
    .await
}

/// The weekly review.
async fn review(State(state): State<Arc<AppState>>) -> Result<Json<ReviewView>, ApiError> {
    answer(state, |loaded| {
        let review = loaded.vault.review(loaded.today).ok_or_else(|| {
            ApiError::Internal(
                "the date of the server is too close to the end of the calendar".into(),
            )
        })?;
        Ok(ReviewView::of(&review))
    })
    .await
}

/// The folders and the notes in a folder. Without a path, the folder of
/// the notes.
async fn folder(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PathQuery>,
) -> Result<Json<FolderView>, ApiError> {
    answer(state, move |loaded| {
        let notes = loaded.notes()?;
        let path = query.path.unwrap_or_else(|| browse::HOME.to_string());
        let mut folders = Vec::new();
        let mut summaries = Vec::new();
        // A folder without a note yet shows too, so a new folder is there
        // to open and to fill.
        for item in browse::items_with_empty_folders(&loaded.storage, notes.notes(), &path)? {
            match item {
                browse::Item::Folder {
                    name,
                    path,
                    notes: count,
                } => {
                    folders.push(FolderItem {
                        name,
                        path,
                        notes: count,
                    });
                }
                browse::Item::Note(index) => {
                    if let Some(note) = notes.notes().get(index) {
                        summaries.push(NoteSummary::of(note));
                    }
                }
            }
        }
        Ok(FolderView {
            parent: browse::parent(&path).map(str::to_string),
            path,
            folders,
            notes: summaries,
        })
    })
    .await
}

/// One note by its vault path, with its links, its backlinks, its
/// projects, and the open tasks that refer to it.
async fn note(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PathQuery>,
) -> Result<Json<NoteView>, ApiError> {
    answer(state, move |loaded| {
        let path = query
            .path
            .ok_or_else(|| ApiError::BadRequest("the request names no note. Add ?path=".into()))?;
        let notes = loaded.notes()?;
        let note = notes
            .notes()
            .iter()
            .find(|note| note.path == path)
            .ok_or_else(|| ApiError::NotFound(format!("no note at {path}")))?;
        let related = notes.related(&loaded.vault, note);
        Ok(NoteView::of(note, &related, &notes))
    })
    .await
}

/// The notes that contain every word of a query.
async fn search(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<NoteSummary>>, ApiError> {
    answer(state, move |loaded| {
        let notes = loaded.notes()?;
        Ok(notes
            .search(&query.q)
            .into_iter()
            .map(NoteSummary::of)
            .collect())
    })
    .await
}

#[cfg(test)]
mod tests;
