//! The read API gives the data of every view of the web UI as JSON.
//!
//! Each request reads the vault again, as a command of `cairn` does, so an
//! answer always shows the files as they are now. A request reads the notes
//! only for a view that shows them. The reads run on a thread for blocking
//! work, so a large vault does not stop the server.
//!
//! [`crate::model`] has the JSON types.

use std::sync::{Arc, PoisonError};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cairn_core::note::NOTE_DIRS;
use cairn_core::vault::Counts;
use cairn_core::{
    Clock, Date, DirStorage, Error, Filter, ListKind, NoteIndex, ProjectSummary, Settings, Show,
    Vault, agenda, browse, calendar, pomodoro,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::AppState;
use crate::model::{
    BodyPartView, DayCounts, DayView, DueTask, FolderView, MonthDetail, MonthView, NoteSummary,
    NoteView, ProjectDetail, ReviewView, SettingsView, TaskList, TaskView, YearView, body_lines,
};

/// How far the agenda looks ahead when the request names no last day.
const AGENDA_DAYS: i64 = 366;

/// The name of the list of the next actions in [`TaskList`].
const NEXT_NAME: &str = "next";

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/settings", get(settings))
        .route("/api/counts", get(counts))
        .route("/api/lists/{list}", get(list))
        .route("/api/next", get(next))
        .route("/api/tasks", get(tasks))
        .route("/api/projects", get(projects))
        .route("/api/projects/{name}", get(project))
        .route("/api/agenda", get(agenda_list))
        .route("/api/days/{date}", get(day))
        .route("/api/week", get(week))
        .route("/api/month", get(month))
        .route("/api/year", get(year))
        .route("/api/review", get(review))
        .route("/api/notes/folder", get(folder))
        .route("/api/notes/note", get(note))
        .route("/api/notes/search", get(search))
        .route("/api/notes/preview", post(preview))
}

/// An answer that is not a success. The body is `{"error": "<message>"}`.
///
/// An error of `cairn-core` gets its status here and nowhere else, so a
/// handler passes it on with `?`.
#[derive(Debug)]
pub enum ApiError {
    /// The request has a value that the server cannot read, and
    /// `cairn-core` has no error for it.
    BadRequest(String),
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
            ApiError::Internal(message) => (StatusCode::INTERNAL_SERVER_ERROR, message),
            ApiError::Core(error) => {
                let status = match &error {
                    // The request names a list, a task, a note, or a
                    // template that does not exist.
                    Error::NoList(_)
                    | Error::NoTask(_)
                    | Error::NoNote(_)
                    | Error::NoTemplate(_) => StatusCode::NOT_FOUND,
                    // Another program changed a file after the browser read
                    // it. The browser reads it again.
                    // A timer runs. Another device may have started it.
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
    /// The one reading of the clock for the request. It gives the time of a
    /// new note and of the timer.
    pub(crate) clock: Clock,
    /// The date of that reading, which decides what the views hide.
    pub(crate) today: Date,
}

impl Loaded {
    pub(crate) fn read(state: &AppState) -> Result<Loaded, ApiError> {
        let storage = DirStorage::new(&state.vault);
        let settings = Settings::load(&storage)?;
        let vault = Vault::load(&storage)?.with_rules(settings.rules());
        let clock = state.clock().ok_or_else(|| {
            ApiError::Internal(
                "the clock of the server has a date that Cairn does not support".into(),
            )
        })?;
        Ok(Loaded {
            storage,
            settings,
            vault,
            clock,
            today: clock.today(),
        })
    }

    pub(crate) fn notes(&self) -> Result<NoteIndex, ApiError> {
        Ok(NoteIndex::load(&self.storage)?)
    }

    fn sessions(&self) -> Result<Vec<pomodoro::Session>, ApiError> {
        Ok(pomodoro::read_log(&self.storage)?)
    }

    /// Returns the tasks as the API shows them, on the date of the request.
    pub(crate) fn tasks(&self, entries: &[cairn_core::Entry<'_>]) -> Vec<TaskView> {
        TaskView::all(entries, self.today)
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
/// `build` returns. `build` gets the vault as it is now, with the clock of
/// the request. One change runs at a time, so a change always reads the
/// files that the change before it wrote.
pub(crate) async fn change<T, F>(state: Arc<AppState>, build: F) -> Result<Json<T>, ApiError>
where
    T: Serialize + Send + 'static,
    F: FnOnce(&mut Loaded) -> Result<T, ApiError> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        // A change that panicked leaves the files as they were, so the next
        // change can still run.
        let _turn = state.writes.lock().unwrap_or_else(PoisonError::into_inner);
        build(&mut Loaded::read(&state)?)
    })
    .await
    .map_err(|error| ApiError::Internal(error.to_string()))?
    .map(Json)
}

/// Reads an optional date in the form `YYYY-MM-DD`. Without one, the date
/// is `default`. `cairn-core` has the message for a text that is not a
/// date.
pub(crate) fn date_or(text: Option<&str>, default: Date) -> Result<Date, ApiError> {
    Ok(text.map(str::parse::<Date>).transpose()?.unwrap_or(default))
}

/// Reads the `show` parameter: `open`, `completed`, or `all`. Without one,
/// the value is `default`.
fn show_or(text: Option<&str>, default: Show) -> Result<Show, ApiError> {
    Ok(text.map(str::parse::<Show>).transpose()?.unwrap_or(default))
}

/// The parameters of a request for tasks or for notes: the words to find,
/// and the tasks to show. A request reads the ones that it has a use for.
#[derive(Debug, Deserialize)]
struct FindQuery {
    #[serde(default)]
    q: String,
    show: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UntilQuery {
    until: Option<String>,
}

/// A day. Without one, the day is today. A request sends it as a parameter
/// or in a JSON body.
#[derive(Debug, Deserialize)]
pub(crate) struct DateQuery {
    pub(crate) date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PathQuery {
    path: Option<String>,
}

/// The date of the server and the settings of the vault.
async fn settings(State(state): State<Arc<AppState>>) -> Result<Json<SettingsView>, ApiError> {
    answer(state, |loaded| {
        Ok(SettingsView {
            today: loaded.today,
            ganzhi: loaded.settings.ganzhi(),
            pomo: loaded.settings.pomo,
        })
    })
    .await
}

/// The counts that the navigation shows, as `cairn-core` counts them: the
/// open tasks of the inbox, the next actions, the projects, and the
/// contexts of the next actions.
async fn counts(State(state): State<Arc<AppState>>) -> Result<Json<Counts>, ApiError> {
    answer(state, |loaded| Ok(loaded.vault.counts(loaded.today))).await
}

/// The tasks of one list, in file order, as the list rules show them. The
/// inbox and the todo list show their open tasks by default, and the
/// archive shows every task.
async fn list(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Query(query): Query<FindQuery>,
) -> Result<Json<TaskList>, ApiError> {
    answer(state, move |loaded| {
        let kind: ListKind = name.parse()?;
        let default = if kind == ListKind::Done {
            Show::All
        } else {
            Show::Open
        };
        let filter = Filter {
            lists: vec![kind],
            show: show_or(query.show.as_deref(), default)?,
            ..Filter::default()
        };
        Ok(TaskList {
            name: kind.name().to_string(),
            tasks: loaded.tasks(&loaded.vault.listed(&filter, loaded.today)),
        })
    })
    .await
}

/// The next actions.
async fn next(State(state): State<Arc<AppState>>) -> Result<Json<TaskList>, ApiError> {
    answer(state, |loaded| {
        Ok(TaskList {
            name: NEXT_NAME.to_string(),
            tasks: loaded.tasks(&loaded.vault.next_actions(loaded.today)),
        })
    })
    .await
}

/// The tasks that a query matches, such as `@home +kitchen tiles`, from
/// every list.
async fn tasks(
    State(state): State<Arc<AppState>>,
    Query(query): Query<FindQuery>,
) -> Result<Json<Vec<TaskView>>, ApiError> {
    answer(state, move |loaded| {
        let filter = Filter {
            show: show_or(query.show.as_deref(), Show::Open)?,
            ..Filter::from_query(&query.q)
        };
        Ok(loaded.tasks(&loaded.vault.listed(&filter, loaded.today)))
    })
    .await
}

/// The projects with their counts: the name, the open tasks, and the next
/// actions of each one, as `cairn-core` counts them.
async fn projects(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<ProjectSummary>>, ApiError> {
    answer(state, |loaded| {
        Ok(loaded.vault.project_summaries(loaded.today))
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
            tasks: loaded.tasks(&loaded.vault.open_in_project(&name)),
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
        let ahead = today.add_days(AGENDA_DAYS).unwrap_or(today);
        let until = date_or(query.until.as_deref(), ahead)?;
        Ok(loaded
            .vault
            .agenda(today, until)
            .iter()
            .map(|(date, entry)| DueTask {
                date: *date,
                task: TaskView::of(entry, today),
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
        let date: Date = date.parse()?;
        let notes = loaded.notes()?;
        let sessions = loaded.sessions()?;
        let day = agenda::day(&loaded.vault, &notes, &sessions, loaded.today, date);
        Ok(DayView::of(&day, loaded.today))
    })
    .await
}

/// The days of the week of a date, from Monday to Sunday. `cairn-core`
/// decides where a week starts. Each day is as `GET /api/days/DATE` answers
/// it. Without a date, the week of today.
async fn week(
    State(state): State<Arc<AppState>>,
    Query(query): Query<DateQuery>,
) -> Result<Json<Vec<DayView>>, ApiError> {
    answer(state, move |loaded| {
        let today = loaded.today;
        let date = date_or(query.date.as_deref(), today)?;
        let notes = loaded.notes()?;
        let sessions = loaded.sessions()?;
        Ok(agenda::week(&loaded.vault, &notes, &sessions, today, date)
            .iter()
            .map(|day| DayView::of(day, today))
            .collect())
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
        Ok(ReviewView::of(&review, loaded.today))
    })
    .await
}

/// The folders and the notes in a folder. Without a path, the folder of
/// the notes. `cairn-core` says which folders hold notes, which of them
/// hold journal notes, and where a new note goes.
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
        let on_disk = browse::folders_in(&loaded.storage, &path)?;
        for item in browse::items(notes.notes(), &path, &on_disk) {
            match item {
                browse::Item::Folder(folder) => folders.push(folder),
                browse::Item::Note(index) => {
                    if let Some(note) = notes.notes().get(index) {
                        summaries.push(NoteSummary::of(note));
                    }
                }
            }
        }
        Ok(FolderView {
            roots: NOTE_DIRS,
            journal: browse::in_journal(&path),
            new_in: browse::below_notes(&path).map(str::to_string),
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
            .ok_or_else(|| Error::NoNote(path.clone()))?;
        let related = notes.related(&loaded.vault, note);
        Ok(NoteView::of(note, &related, &notes, loaded.today))
    })
    .await
}

/// The notes that contain every word of a query.
async fn search(
    State(state): State<Arc<AppState>>,
    Query(query): Query<FindQuery>,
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

#[derive(Debug, Deserialize)]
struct PreviewBody {
    /// The whole text of a note, with its front matter, as the editor has
    /// it.
    text: String,
}

/// The answer of a preview is the lines of the text as a note has them.
#[derive(Debug, Serialize)]
struct Preview {
    lines: Vec<Vec<BodyPartView>>,
}

/// The lines of a text that the editor has not saved, as the note would
/// show them. The lines leave out the front matter, and each wikilink is a
/// link to its note or a broken link. The request changes nothing. It is a
/// `POST` because the text is too long for a parameter.
async fn preview(
    State(state): State<Arc<AppState>>,
    Json(body): Json<PreviewBody>,
) -> Result<Json<Preview>, ApiError> {
    answer(state, move |loaded| {
        Ok(Preview {
            lines: body_lines(&body.text, &loaded.notes()?),
        })
    })
    .await
}

#[cfg(test)]
mod tests;
