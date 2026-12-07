//! The write API: the small edits of the web app. Each request calls the
//! same `cairn-core` operation as the command of `cairn` that does the same
//! thing, so the rules are the same.
//!
//! A request names a task by its reference with the code of its line, such
//! as `todo:3:k7q`, from the answer that the browser shows. If the line
//! changed after the browser read it, the request fails with 409 and changes
//! nothing, so a browser never changes a task that it does not show.
//!
//! A request sends JSON. A form of another web site cannot send JSON
//! without the permission of this server, so another site cannot change the
//! vault through the browser of the person.

use std::sync::Arc;

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use cairn_core::note::{NewNote, list_templates};
use cairn_core::vault::{DONE_NAME, INBOX_NAME, TODO_NAME};
use cairn_core::{CheckedRef, Entry, Error, ListKind, Position, TaskRef, Vault};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::api::{ApiError, Loaded, answer, change, parse_date};
use crate::model::{NoteSummary, TaskView};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/tasks/add", post(add))
        .route("/api/tasks/done", post(done))
        .route("/api/tasks/reopen", post(reopen))
        .route("/api/tasks/edit", post(edit))
        .route("/api/tasks/move", post(move_task))
        .route("/api/tasks/delete", post(delete))
        .route("/api/tasks/archive", post(archive))
        .route("/api/notes/new", post(new_note))
        .route("/api/notes/journal", post(journal))
        .route("/api/templates", get(templates))
}

/// The answer of a change of the tasks.
#[derive(Debug, Serialize)]
pub struct Changed {
    /// A line for the person, such as `done`.
    pub message: String,
    /// The task after the change, in its list now.
    pub task: Option<TaskView>,
    /// The next task of a repeating task that was completed.
    pub next: Option<TaskView>,
}

#[derive(Debug, Deserialize)]
struct AddBody {
    text: String,
    /// `inbox` or `todo`. The default is the inbox.
    list: Option<String>,
    /// True to put the task at the top of the list.
    #[serde(default)]
    top: bool,
}

#[derive(Debug, Deserialize)]
struct RefBody {
    #[serde(rename = "ref")]
    reference: String,
}

#[derive(Debug, Deserialize)]
struct EditBody {
    #[serde(rename = "ref")]
    reference: String,
    /// The new text of the whole line.
    text: String,
}

#[derive(Debug, Deserialize)]
struct MoveBody {
    #[serde(rename = "ref")]
    reference: String,
    list: String,
    #[serde(default)]
    top: bool,
}

#[derive(Debug, Deserialize)]
struct NewNoteBody {
    title: String,
    /// The folder below `notes/`, such as `projects/kitchen`. Empty is
    /// `notes/` itself.
    #[serde(default)]
    folder: String,
    /// The name of a template in `notes/templates/`.
    template: Option<String>,
    /// The `type` field, such as `fleeting`.
    kind: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct JournalBody {
    /// The day. The default is today.
    date: Option<String>,
}

fn parse_list(name: &str) -> Result<ListKind, ApiError> {
    name.parse()
        .map_err(|error: Error| ApiError::BadRequest(error.to_string()))
}

/// Reads a reference and checks that its line has not changed.
fn checked(vault: &Vault, text: &str) -> Result<TaskRef, ApiError> {
    let reference: CheckedRef = text
        .parse()
        .map_err(|error: Error| ApiError::BadRequest(error.to_string()))?;
    Ok(vault.check(&reference)?)
}

fn position(top: bool) -> Position {
    if top { Position::Top } else { Position::Bottom }
}

/// Returns the task on a line of a list, as the API shows it.
fn view_at(vault: &Vault, list: ListKind, index: usize) -> Option<TaskView> {
    vault
        .list(list)
        .file()
        .get(index)
        .filter(|task| !task.is_blank())
        .map(|task| TaskView::of(&Entry { list, index, task }))
}

/// Writes the lists that changed.
fn save(loaded: &mut Loaded) -> Result<(), ApiError> {
    loaded.vault.save(&mut loaded.storage)?;
    Ok(())
}

/// Adds a task, with today as its creation date if the text has none.
async fn add(
    State(state): State<Arc<AppState>>,
    Json(body): Json<AddBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        let list = match body.list.as_deref() {
            Some(name) => parse_list(name)?,
            None => ListKind::Inbox,
        };
        if list == ListKind::Done {
            return Err(ApiError::BadRequest(format!(
                "a new task goes to {INBOX_NAME} or {TODO_NAME}, not to {DONE_NAME}. Mark a task done instead."
            )));
        }
        let index = loaded
            .vault
            .add(list, &body.text, Some(loaded.today), position(body.top))?;
        save(loaded)?;
        Ok(Changed {
            message: format!("added to {}", list.name()),
            task: view_at(&loaded.vault, list, index),
            next: None,
        })
    })
    .await
}

/// Completes a task and moves it to the archive. A repeating task leaves
/// its next task on its line.
async fn done(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RefBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        let task = checked(&loaded.vault, &body.reference)?;
        let moved = loaded.vault.complete(task.list, task.index, loaded.today)?;
        save(loaded)?;
        Ok(Changed {
            message: "done".to_string(),
            task: view_at(&loaded.vault, ListKind::Done, moved.index),
            next: moved
                .next
                .and_then(|next| view_at(&loaded.vault, task.list, next)),
        })
    })
    .await
}

/// Reopens a completed task. A task from the archive goes to the todo list.
async fn reopen(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RefBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        let task = checked(&loaded.vault, &body.reference)?;
        let now = loaded.vault.uncomplete(task.list, task.index)?;
        save(loaded)?;
        Ok(Changed {
            message: format!("reopened in {}", now.list.name()),
            task: view_at(&loaded.vault, now.list, now.index),
            next: None,
        })
    })
    .await
}

/// Replaces the text of a line. The line keeps its place.
async fn edit(
    State(state): State<Arc<AppState>>,
    Json(body): Json<EditBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        let task = checked(&loaded.vault, &body.reference)?;
        loaded.vault.replace(task.list, task.index, &body.text)?;
        save(loaded)?;
        Ok(Changed {
            message: "saved".to_string(),
            task: view_at(&loaded.vault, task.list, task.index),
            next: None,
        })
    })
    .await
}

/// Moves a task to another list. A move to the archive completes the task,
/// and a move out of it reopens the task.
async fn move_task(
    State(state): State<Arc<AppState>>,
    Json(body): Json<MoveBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        let task = checked(&loaded.vault, &body.reference)?;
        let to = parse_list(&body.list)?;
        let moved =
            loaded
                .vault
                .move_to(task.list, task.index, to, position(body.top), loaded.today)?;
        save(loaded)?;
        Ok(Changed {
            message: format!("moved to {}", to.name()),
            task: view_at(&loaded.vault, to, moved.index),
            next: moved
                .next
                .and_then(|next| view_at(&loaded.vault, task.list, next)),
        })
    })
    .await
}

/// Removes a line from its list.
async fn delete(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RefBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        let task = checked(&loaded.vault, &body.reference)?;
        let removed = loaded.vault.remove(task.list, task.index)?;
        save(loaded)?;
        Ok(Changed {
            message: format!("removed  {removed}"),
            task: None,
            next: None,
        })
    })
    .await
}

/// Moves every completed task of the inbox and the todo list to the end of
/// the archive.
async fn archive(State(state): State<Arc<AppState>>) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        let count = loaded.vault.archive();
        save(loaded)?;
        Ok(Changed {
            message: format!("archived {count} completed tasks"),
            task: None,
            next: None,
        })
    })
    .await
}

/// Creates a note, from a template if the request names one.
async fn new_note(
    State(state): State<Arc<AppState>>,
    Json(body): Json<NewNoteBody>,
) -> Result<Json<NoteSummary>, ApiError> {
    change(state, move |loaded, now| {
        let mut index = loaded.notes()?;
        let id = index.free_id(now)?;
        let tags: Vec<&str> = body.tags.iter().map(String::as_str).collect();
        let new = NewNote {
            title: body.title.trim(),
            kind: body.kind.as_deref().filter(|kind| !kind.is_empty()),
            tags: &tags,
            folder: body.folder.trim(),
        };
        let note = match body.template.as_deref().filter(|name| !name.is_empty()) {
            Some(name) => index.create_from_template(&mut loaded.storage, &id, &new, name, now)?,
            None => index.create(&mut loaded.storage, &id, &new)?,
        };
        Ok(NoteSummary::of(&note))
    })
    .await
}

/// Returns the journal note of a day, and creates it if the day has none.
async fn journal(
    State(state): State<Arc<AppState>>,
    Json(body): Json<JournalBody>,
) -> Result<Json<NoteSummary>, ApiError> {
    change(state, move |loaded, _| {
        let day = match body.date.as_deref() {
            Some(text) => parse_date(text)?,
            None => loaded.today,
        };
        let mut index = loaded.notes()?;
        let note = index.journal(&mut loaded.storage, day)?;
        Ok(NoteSummary::of(&note))
    })
    .await
}

/// The names of the templates in `notes/templates/`.
async fn templates(State(state): State<Arc<AppState>>) -> Result<Json<Vec<String>>, ApiError> {
    answer(state, |loaded| Ok(list_templates(&loaded.storage)?)).await
}

#[cfg(test)]
mod tests;
