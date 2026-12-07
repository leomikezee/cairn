//! The write API makes the small edits of the web app. Each request calls
//! the same `cairn-core` operation as the command of `cairn` that does the
//! same thing, so the rules are the same.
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
    NewNote, Template, TemplateFile, create_folder, create_template, list_templates, read_template,
    remove_note, remove_template, save_note, save_template, template_files,
};
use cairn_core::vault::{archived_message, removed_message};
use cairn_core::{CheckedRef, Error, ListKind, Position, TaskRef};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::api::{ApiError, DateQuery, Loaded, answer, change, date_or};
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
        .route("/api/notes/save", post(save_note_text))
        .route("/api/notes/delete", post(delete_note))
        .route("/api/notes/journal", post(journal))
        .route("/api/templates", get(templates))
        .route("/api/templates/files", get(template_list))
        .route("/api/templates/template", get(template))
        .route("/api/templates/new", post(new_template))
        .route("/api/templates/save", post(save_template_text))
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

impl Changed {
    /// The answer of a change that leaves no task to show.
    fn message(message: String) -> Changed {
        Changed::task(message, None)
    }

    /// The answer of a change with the task after it.
    fn task(message: String, task: Option<TaskView>) -> Changed {
        Changed {
            message,
            task,
            next: None,
        }
    }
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
    /// another text now, the server saves nothing.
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

/// Reads a reference and checks that its line has not changed.
fn checked(loaded: &Loaded, text: &str) -> Result<TaskRef, ApiError> {
    Ok(loaded.vault.check(&text.parse::<CheckedRef>()?)?)
}

/// Returns the task on a line of a list, as the API shows it.
fn view_at(loaded: &Loaded, list: ListKind, index: usize) -> Option<TaskView> {
    let entry = loaded.vault.entry(TaskRef::new(list, index))?;
    Some(TaskView::of(&entry, loaded.today))
}

/// Adds a task, with today as its creation date if the text has none.
async fn add(
    State(state): State<Arc<AppState>>,
    Json(body): Json<AddBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let list = match body.list.as_deref() {
            Some(name) => name.parse::<ListKind>()?,
            None => ListKind::Inbox,
        };
        let position = Position::at_top(body.top);
        let index = loaded
            .vault
            .add(list, &body.text, Some(loaded.today), position)
            .map_err(|error| match error {
                // `cairn-core` refuses the archive. The web app has a
                // button that completes a task, so the hint names it.
                Error::NewTaskInArchive => ApiError::BadRequest(format!(
                    "{} Mark a task done instead.",
                    Error::NewTaskInArchive
                )),
                other => other.into(),
            })?;
        loaded.vault.save(&mut loaded.storage)?;
        Ok(Changed::task(
            format!("added to {}", list.name()),
            view_at(loaded, list, index),
        ))
    })
    .await
}

/// Completes a task and moves it to the archive. A repeating task leaves
/// its next task on its line.
async fn done(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RefBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let task = checked(loaded, &body.reference)?;
        let moved = loaded.vault.complete(task, loaded.today)?;
        loaded.vault.save(&mut loaded.storage)?;
        Ok(Changed {
            message: "done".to_string(),
            task: view_at(loaded, ListKind::Done, moved.index),
            next: moved.next.and_then(|next| view_at(loaded, task.list, next)),
        })
    })
    .await
}

/// Reopens a completed task. A task from the archive goes to the todo list.
async fn reopen(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RefBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let task = checked(loaded, &body.reference)?;
        let now = loaded.vault.uncomplete(task)?;
        loaded.vault.save(&mut loaded.storage)?;
        Ok(Changed::task(
            format!("reopened in {}", now.list.name()),
            view_at(loaded, now.list, now.index),
        ))
    })
    .await
}

/// Replaces the text of a line. The line keeps its place.
async fn edit(
    State(state): State<Arc<AppState>>,
    Json(body): Json<EditBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let task = checked(loaded, &body.reference)?;
        loaded.vault.replace(task, &body.text)?;
        loaded.vault.save(&mut loaded.storage)?;
        Ok(Changed::task(
            "saved".to_string(),
            view_at(loaded, task.list, task.index),
        ))
    })
    .await
}

/// Moves a task to another list. A move to the archive completes the task,
/// and a move out of it reopens the task.
async fn move_task(
    State(state): State<Arc<AppState>>,
    Json(body): Json<MoveBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let task = checked(loaded, &body.reference)?;
        let to: ListKind = body.list.parse()?;
        let position = Position::at_top(body.top);
        let moved = loaded.vault.move_to(task, to, position, loaded.today)?;
        loaded.vault.save(&mut loaded.storage)?;
        Ok(Changed {
            message: format!("moved to {}", to.name()),
            task: view_at(loaded, to, moved.index),
            next: moved.next.and_then(|next| view_at(loaded, task.list, next)),
        })
    })
    .await
}

/// Removes a line from its list.
async fn delete(
    State(state): State<Arc<AppState>>,
    Json(body): Json<RefBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let task = checked(loaded, &body.reference)?;
        let removed = loaded.vault.remove(task)?;
        loaded.vault.save(&mut loaded.storage)?;
        Ok(Changed::message(removed_message(removed)))
    })
    .await
}

/// Moves every completed task of the inbox and the todo list to the end of
/// the archive.
async fn archive(State(state): State<Arc<AppState>>) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let count = loaded.vault.archive();
        loaded.vault.save(&mut loaded.storage)?;
        Ok(Changed::message(archived_message(count)))
    })
    .await
}

/// Moves a task to the place of another task of the same list, as `J` and
/// `K` do in the terminal. The other lines keep their order.
async fn reorder(
    State(state): State<Arc<AppState>>,
    Json(body): Json<ReorderBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let task = checked(loaded, &body.reference)?;
        let target = checked(loaded, &body.to)?;
        if task.list != target.list {
            return Err(ApiError::BadRequest(format!(
                "{task} and {target} are in different lists. Move the task to {} first.",
                target.list.name()
            )));
        }
        loaded.vault.reorder(task, target.index)?;
        loaded.vault.save(&mut loaded.storage)?;
        Ok(Changed::task(
            format!("moved to line {}", target.index + 1),
            view_at(loaded, task.list, target.index),
        ))
    })
    .await
}

/// Creates a folder below `notes/`, with the folders above it.
async fn new_folder(
    State(state): State<Arc<AppState>>,
    Json(body): Json<NewFolderBody>,
) -> Result<Json<FolderCreated>, ApiError> {
    change(state, move |loaded| {
        let path = create_folder(&mut loaded.storage, &body.folder)?;
        Ok(FolderCreated { path })
    })
    .await
}

/// Replaces the whole text of a note. The server does not save a note that
/// another program changed after the browser read it. `cairn-core` checks
/// the path and the text that the browser read.
async fn save_note_text(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SaveNoteBody>,
) -> Result<Json<NoteSummary>, ApiError> {
    change(state, move |loaded| {
        let note = save_note(&mut loaded.storage, &body.path, &body.base, &body.text)?;
        Ok(NoteSummary::of(&note))
    })
    .await
}

/// Removes the file of a note. The server does not remove a note that
/// another program changed after the browser read it.
async fn delete_note(
    State(state): State<Arc<AppState>>,
    Json(body): Json<DeleteNoteBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        remove_note(&mut loaded.storage, &body.path, &body.base)?;
        Ok(Changed::message(removed_message(&body.path)))
    })
    .await
}

/// Creates a note, from a template if the request names one.
async fn new_note(
    State(state): State<Arc<AppState>>,
    Json(body): Json<NewNoteBody>,
) -> Result<Json<NoteSummary>, ApiError> {
    change(state, move |loaded| {
        let mut index = loaded.notes()?;
        let tags: Vec<&str> = body.tags.iter().map(String::as_str).collect();
        let new = NewNote {
            title: body.title.trim(),
            kind: body.kind.as_deref().filter(|kind| !kind.is_empty()),
            tags: &tags,
            folder: body.folder.trim(),
        };
        // A form sends an empty text for no template.
        let template = body.template.as_deref().filter(|name| !name.is_empty());
        let note = index.add(&mut loaded.storage, &new, template, loaded.clock.local)?;
        Ok(NoteSummary::of(&note))
    })
    .await
}

/// Returns the journal note of a day, and creates it if the day has none.
/// The body is `{"date": ...}`, and the day is today by default.
async fn journal(
    State(state): State<Arc<AppState>>,
    Json(body): Json<DateQuery>,
) -> Result<Json<NoteSummary>, ApiError> {
    change(state, move |loaded| {
        let day = date_or(body.date.as_deref(), loaded.today)?;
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

/// The templates in `notes/templates/`, each with its name and its vault
/// path, so that the browser builds no path from a name.
async fn template_list(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<TemplateFile>>, ApiError> {
    answer(state, |loaded| Ok(template_files(&loaded.storage)?)).await
}

/// The name of a template, such as `meeting` or `work/standup`, as a
/// parameter or in a JSON body.
#[derive(Debug, Deserialize)]
struct TemplateName {
    name: String,
}

#[derive(Debug, Deserialize)]
struct SaveTemplateBody {
    name: String,
    /// The text of the file when the browser read it. If the file has
    /// another text now, the server saves nothing.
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

/// One template with its text. The answer is the template of `cairn-core`:
/// its name, its vault path, and its text.
async fn template(
    State(state): State<Arc<AppState>>,
    Query(query): Query<TemplateName>,
) -> Result<Json<Template>, ApiError> {
    answer(state, move |loaded| {
        Ok(read_template(&loaded.storage, &query.name)?)
    })
    .await
}

/// Creates a template with the starter text, as `cairn note template edit`
/// does for a missing template. A template that exists is an error.
async fn new_template(
    State(state): State<Arc<AppState>>,
    Json(body): Json<TemplateName>,
) -> Result<Json<Template>, ApiError> {
    change(state, move |loaded| {
        Ok(create_template(&mut loaded.storage, &body.name)?)
    })
    .await
}

/// Replaces the whole text of a template that did not change since the
/// browser read it.
async fn save_template_text(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SaveTemplateBody>,
) -> Result<Json<Template>, ApiError> {
    change(state, move |loaded| {
        Ok(save_template(
            &mut loaded.storage,
            &body.name,
            &body.base,
            &body.text,
        )?)
    })
    .await
}

/// Removes a template that did not change since the browser read it.
async fn delete_template(
    State(state): State<Arc<AppState>>,
    Json(body): Json<DeleteTemplateBody>,
) -> Result<Json<Changed>, ApiError> {
    change(state, move |loaded| {
        let path = remove_template(&mut loaded.storage, &body.name, &body.base)?;
        Ok(Changed::message(removed_message(path)))
    })
    .await
}

#[cfg(test)]
mod tests;
