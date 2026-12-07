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

use axum::extract::{Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use cairn_core::note::{
    NOTE_EXTENSION, NewNote, TEMPLATES_DIR, create_folder, create_template, list_templates,
    read_template, remove_template,
};
use cairn_core::storage::SEPARATOR;
use cairn_core::vault::{DONE_NAME, INBOX_NAME, TODO_NAME};
use cairn_core::{CheckedRef, Entry, Error, ListKind, Note, Position, Storage, TaskRef, Vault};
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
        .route("/api/tasks/reorder", post(reorder))
        .route("/api/notes/new", post(new_note))
        .route("/api/notes/folders/new", post(new_folder))
        .route("/api/notes/save", post(save_note))
        .route("/api/notes/delete", post(delete_note))
        .route("/api/notes/journal", post(journal))
        .route("/api/templates", get(templates))
        .route("/api/templates/template", get(template))
        .route("/api/templates/new", post(new_template))
        .route("/api/templates/save", post(save_template))
        .route("/api/templates/delete", post(delete_template))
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
struct ReorderBody {
    #[serde(rename = "ref")]
    reference: String,
    /// The task whose place the task takes, in the same list. The task
    /// goes before it when it moves up, and after it when it moves down.
    to: String,
}

#[derive(Debug, Deserialize)]
struct NewFolderBody {
    /// The folder below `notes/`, such as `projects/kitchen`.
    folder: String,
}

/// The answer of a new folder.
#[derive(Debug, Serialize)]
struct FolderCreated {
    /// The vault path of the folder, such as `notes/projects/kitchen`.
    path: String,
}

#[derive(Debug, Deserialize)]
struct SaveNoteBody {
    /// The vault path of the note, such as `notes/202611271030-tiles.md`.
    path: String,
    /// The text of the file when the browser read it. If the file has
    /// another text now, nothing is saved.
    base: String,
    /// The new text of the whole file.
    text: String,
}

#[derive(Debug, Deserialize)]
struct DeleteNoteBody {
    path: String,
    /// The text of the file when the browser read it.
    base: String,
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

/// Moves a task to the place of another task of the same list, as `J` and
/// `K` do in the terminal. The other lines keep their order.
async fn reorder(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ReorderBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        let task = checked(&loaded.vault, &body.reference)?;
        let target = checked(&loaded.vault, &body.to)?;
        if task.list != target.list {
            return Err(ApiError::BadRequest(format!(
                "{task} and {target} are in different lists. Move the task to {} first.",
                target.list.name()
            )));
        }
        loaded.vault.reorder(task.list, task.index, target.index)?;
        save(loaded)?;
        Ok(Changed {
            message: format!("moved to line {}", target.index + 1),
            task: view_at(&loaded.vault, task.list, target.index),
            next: None,
        })
    })
    .await
}

/// Creates a folder below `notes/`, with the folders above it.
async fn new_folder(
    State(state): State<Arc<AppState>>,
    Json(body): Json<NewFolderBody>,
) -> Result<Json<FolderCreated>, ApiError> {
    change(state, move |loaded, _| {
        let path = create_folder(&mut loaded.storage, &body.folder)?;
        Ok(FolderCreated { path })
    })
    .await
}

/// Checks that the path is a note of the vault and that the file still has
/// the text that the browser read.
fn check_note(loaded: &Loaded, path: &str, base: &str) -> Result<(), ApiError> {
    let index = loaded.notes()?;
    if !index.notes().iter().any(|note| note.path == path) {
        return Err(ApiError::NotFound(format!("no note at {path}")));
    }
    let text = loaded
        .storage
        .read(path)?
        .ok_or_else(|| ApiError::NotFound(format!("no note at {path}")))?;
    if text != base {
        return Err(Error::Changed(path.to_string()).into());
    }
    Ok(())
}

/// Replaces the whole text of a note. A note that another program changed
/// after the browser read it is not saved.
async fn save_note(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SaveNoteBody>,
) -> Result<Json<NoteSummary>, ApiError> {
    change(state, move |loaded, _| {
        check_note(loaded, &body.path, &body.base)?;
        loaded.storage.write(&body.path, &body.text)?;
        Ok(NoteSummary::of(&Note::parse(&body.path, &body.text)))
    })
    .await
}

/// Removes the file of a note. A note that another program changed after
/// the browser read it is not removed.
async fn delete_note(
    State(state): State<Arc<AppState>>,
    Json(body): Json<DeleteNoteBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        check_note(loaded, &body.path, &body.base)?;
        loaded.storage.remove(&body.path)?;
        Ok(Changed {
            message: format!("removed  {}", body.path),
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

#[derive(Debug, Deserialize)]
struct TemplateQuery {
    /// The name of the template, such as `meeting` or `work/standup`.
    name: String,
}

#[derive(Debug, Deserialize)]
struct TemplateBody {
    name: String,
}

#[derive(Debug, Deserialize)]
struct SaveTemplateBody {
    name: String,
    /// The text of the file when the browser read it. If the file has
    /// another text now, nothing is saved.
    base: String,
    /// The new text of the whole file.
    text: String,
}

#[derive(Debug, Deserialize)]
struct DeleteTemplateBody {
    name: String,
    /// The text of the file when the browser read it.
    base: String,
}

/// A template with its text, as the web app edits it.
#[derive(Debug, Serialize)]
struct TemplateView {
    name: String,
    /// The vault path, such as `notes/templates/meeting.md`.
    path: String,
    text: String,
}

impl TemplateView {
    /// The template at a vault path, with its name from the path: the part
    /// below `notes/templates/` without `.md`.
    fn of(path: String, text: String) -> TemplateView {
        let below = path
            .strip_prefix(TEMPLATES_DIR)
            .and_then(|rest| rest.strip_prefix(SEPARATOR))
            .unwrap_or(&path);
        let name = below
            .strip_suffix(NOTE_EXTENSION)
            .unwrap_or(below)
            .to_string();
        TemplateView { name, path, text }
    }
}

/// Reads a template and checks that it still has the text that the
/// browser read. Returns its vault path.
fn check_template(loaded: &Loaded, name: &str, base: &str) -> Result<String, ApiError> {
    let (path, text) = read_template(&loaded.storage, name)?;
    if text != base {
        return Err(Error::Changed(path).into());
    }
    Ok(path)
}

/// One template with its text.
async fn template(
    State(state): State<Arc<AppState>>,
    Query(query): Query<TemplateQuery>,
) -> Result<Json<TemplateView>, ApiError> {
    answer(state, move |loaded| {
        let (path, text) = read_template(&loaded.storage, &query.name)?;
        Ok(TemplateView::of(path, text))
    })
    .await
}

/// Creates a template with the starter text, as `cairn note template edit`
/// does for a missing template. A template that exists is an error.
async fn new_template(
    State(state): State<Arc<AppState>>,
    Json(body): Json<TemplateBody>,
) -> Result<Json<TemplateView>, ApiError> {
    change(state, move |loaded, _| {
        create_template(&mut loaded.storage, &body.name)?;
        let (path, text) = read_template(&loaded.storage, &body.name)?;
        Ok(TemplateView::of(path, text))
    })
    .await
}

/// Replaces the whole text of a template that did not change since the
/// browser read it.
async fn save_template(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SaveTemplateBody>,
) -> Result<Json<TemplateView>, ApiError> {
    change(state, move |loaded, _| {
        let path = check_template(loaded, &body.name, &body.base)?;
        loaded.storage.write(&path, &body.text)?;
        Ok(TemplateView::of(path, body.text))
    })
    .await
}

/// Removes a template that did not change since the browser read it.
async fn delete_template(
    State(state): State<Arc<AppState>>,
    Json(body): Json<DeleteTemplateBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded, _| {
        check_template(loaded, &body.name, &body.base)?;
        let path = remove_template(&mut loaded.storage, &body.name)?;
        Ok(Changed {
            message: format!("removed  {path}"),
            task: None,
            next: None,
        })
    })
    .await
}

#[cfg(test)]
mod tests;
