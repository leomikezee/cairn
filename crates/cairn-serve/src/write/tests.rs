use std::path::Path;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::testing::{FILES, file, get, post, vault};

/// Returns the reference of the task with this text in a list.
async fn ref_of(vault: &Path, list: &str, text: &str) -> String {
    let (_, answer) = get(vault, &format!("/api/lists/{list}?show=all")).await;
    answer["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["text"] == text)
        .unwrap_or_else(|| panic!("no task {text:?} in {list}: {answer}"))["ref"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Returns the text of a file of the test vault before any change.
fn original(path: &str) -> &'static str {
    FILES
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(_, text)| *text)
        .unwrap()
}

#[tokio::test]
async fn a_capture_goes_to_the_end_of_the_inbox_with_the_date_of_today() {
    let dir = vault();
    let (status, changed) = post(
        dir.path(),
        "/api/tasks/add",
        json!({ "text": "Call the plumber @phone" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["message"], "added to inbox");
    assert_eq!(
        changed["task"]["text"],
        "2026-11-27 Call the plumber @phone"
    );
    assert_eq!(changed["task"]["line"], 2);
    assert_eq!(
        file(dir.path(), "inbox.txt"),
        "An idea\n2026-11-27 Call the plumber @phone\n"
    );

    // The todo list takes a task too, at the top on request.
    let (_, changed) = post(
        dir.path(),
        "/api/tasks/add",
        json!({ "text": "Buy grout +kitchen", "list": "todo", "top": true }),
    )
    .await;
    assert_eq!(
        changed["task"]["ref"].as_str().unwrap().split(':').nth(1),
        Some("1")
    );
    assert!(
        file(dir.path(), "todo.txt").starts_with("2026-11-27 Buy grout +kitchen\n"),
        "{}",
        file(dir.path(), "todo.txt")
    );
}

#[tokio::test]
async fn a_capture_cannot_go_to_the_archive_or_be_blank() {
    let dir = vault();
    let (status, error) = post(
        dir.path(),
        "/api/tasks/add",
        json!({ "text": "Old thing", "list": "done" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        error["error"].as_str().unwrap().contains("inbox"),
        "{error}"
    );
    let (status, _) = post(dir.path(), "/api/tasks/add", json!({ "text": "   " })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(file(dir.path(), "inbox.txt"), original("inbox.txt"));
}

#[tokio::test]
async fn done_moves_a_task_to_the_archive() {
    let dir = vault();
    let reference = ref_of(dir.path(), "todo", "Paint the wall +kitchen").await;
    let (status, changed) = post(dir.path(), "/api/tasks/done", json!({ "ref": reference })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["message"], "done");
    assert_eq!(
        changed["task"]["text"],
        "x 2026-11-27 Paint the wall +kitchen"
    );
    assert_eq!(changed["task"]["list"], "done");
    assert_eq!(changed["next"], Value::Null);
    assert!(!file(dir.path(), "todo.txt").contains("Paint the wall"));
    assert!(
        file(dir.path(), "done.txt").ends_with("x 2026-11-27 Paint the wall +kitchen\n"),
        "{}",
        file(dir.path(), "done.txt")
    );
}

#[tokio::test]
async fn done_on_a_repeating_task_leaves_the_next_task_on_its_line() {
    let dir = vault();
    let (_, changed) = post(
        dir.path(),
        "/api/tasks/add",
        json!({ "text": "Water the plants due:2026-11-27 rec:+1w", "list": "todo" }),
    )
    .await;
    let reference = changed["task"]["ref"].as_str().unwrap().to_string();
    let (_, changed) = post(dir.path(), "/api/tasks/done", json!({ "ref": reference })).await;
    assert_eq!(changed["next"]["due"], "2026-12-04");
    assert_eq!(changed["next"]["list"], "todo");
    assert_eq!(changed["next"]["line"], 6);
}

#[tokio::test]
async fn a_change_to_a_line_that_changed_is_refused() {
    let dir = vault();
    let reference = ref_of(dir.path(), "todo", "Paint the wall +kitchen").await;
    // Another program changes the line after the browser read it.
    let todo = original("todo.txt").replace("Paint the wall", "Paint the door");
    std::fs::write(dir.path().join("todo.txt"), &todo).unwrap();
    let (status, error) = post(dir.path(), "/api/tasks/done", json!({ "ref": reference })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        error["error"].as_str().unwrap().contains("changed"),
        "{error}"
    );
    assert_eq!(file(dir.path(), "todo.txt"), todo);
    assert_eq!(file(dir.path(), "done.txt"), original("done.txt"));

    let (status, _) = post(dir.path(), "/api/tasks/done", json!({ "ref": "kitchen" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reopen_brings_a_task_back_from_the_archive_to_the_todo_list() {
    let dir = vault();
    let reference = ref_of(
        dir.path(),
        "done",
        "x 2026-11-27 2026-11-20 Buy paint +kitchen",
    )
    .await;
    let (status, changed) =
        post(dir.path(), "/api/tasks/reopen", json!({ "ref": reference })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["message"], "reopened in todo");
    assert_eq!(changed["task"]["text"], "2026-11-20 Buy paint +kitchen");
    assert_eq!(file(dir.path(), "done.txt"), "");
    assert!(file(dir.path(), "todo.txt").ends_with("2026-11-20 Buy paint +kitchen\n"));

    // An open task cannot be reopened.
    let reference = ref_of(dir.path(), "inbox", "An idea").await;
    let (status, _) = post(dir.path(), "/api/tasks/reopen", json!({ "ref": reference })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn edit_replaces_the_line_in_its_place() {
    let dir = vault();
    let reference = ref_of(dir.path(), "todo", "Call Bob @waiting").await;
    let (status, changed) = post(
        dir.path(),
        "/api/tasks/edit",
        json!({ "ref": reference, "text": "Call Bob about the tiles @waiting +kitchen" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["task"]["line"], 2);
    assert_eq!(
        file(dir.path(), "todo.txt"),
        original("todo.txt").replace(
            "Call Bob @waiting",
            "Call Bob about the tiles @waiting +kitchen"
        )
    );

    let reference = changed["task"]["ref"].as_str().unwrap().to_string();
    let (status, _) = post(
        dir.path(),
        "/api/tasks/edit",
        json!({ "ref": reference, "text": "two\nlines" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn move_takes_a_task_from_the_inbox_to_the_todo_list() {
    let dir = vault();
    let reference = ref_of(dir.path(), "inbox", "An idea").await;
    let (status, changed) = post(
        dir.path(),
        "/api/tasks/move",
        json!({ "ref": reference, "list": "todo", "top": true }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["message"], "moved to todo");
    assert_eq!(changed["task"]["line"], 1);
    assert_eq!(file(dir.path(), "inbox.txt"), "");
    assert_eq!(
        file(dir.path(), "todo.txt"),
        format!("An idea\n{}", original("todo.txt"))
    );
}

#[tokio::test]
async fn delete_removes_the_line() {
    let dir = vault();
    let reference = ref_of(dir.path(), "inbox", "An idea").await;
    let (status, changed) =
        post(dir.path(), "/api/tasks/delete", json!({ "ref": reference })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["message"], "removed  An idea");
    assert_eq!(file(dir.path(), "inbox.txt"), "");
}

#[tokio::test]
async fn archive_moves_the_completed_tasks_to_the_archive() {
    let dir = vault();
    let (status, changed) = post(dir.path(), "/api/tasks/archive", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["message"], "archived 1 completed tasks");
    assert!(!file(dir.path(), "todo.txt").contains("Old done task"));
    assert!(file(dir.path(), "done.txt").ends_with("x 2026-11-26 Old done task +kitchen\n"));
}

#[tokio::test]
async fn a_new_note_gets_a_free_id_and_its_folder() {
    let dir = vault();
    let (status, note) = post(
        dir.path(),
        "/api/notes/new",
        json!({ "title": "Garden plan", "tags": ["garden"], "folder": "projects" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(note["title"], "Garden plan");
    assert_eq!(note["tags"], json!(["garden"]));
    let path = note["path"].as_str().unwrap();
    assert!(path.starts_with("notes/projects/"), "{path}");
    // The note of the test vault already has the id of 10:30.
    assert_ne!(note["id"], "202611271030");
    assert!(
        file(dir.path(), path).contains("title: Garden plan"),
        "{}",
        file(dir.path(), path)
    );
}

#[tokio::test]
async fn a_new_note_can_come_from_a_template() {
    let dir = vault();
    std::fs::create_dir_all(dir.path().join("notes/templates")).unwrap();
    std::fs::write(
        dir.path().join("notes/templates/meeting.md"),
        "# {{title}}\n\n## Notes\n",
    )
    .unwrap();
    let (_, templates) = get(dir.path(), "/api/templates").await;
    let names: Vec<&str> = templates
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert!(
        names.iter().any(|name| name.contains("meeting")),
        "{names:?}"
    );

    let (status, note) = post(
        dir.path(),
        "/api/notes/new",
        json!({ "title": "Kitchen meeting", "template": "meeting" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{note}");
    let path = note["path"].as_str().unwrap();
    assert!(
        file(dir.path(), path).contains("# Kitchen meeting\n\n## Notes\n"),
        "{}",
        file(dir.path(), path)
    );

    let (status, _) = post(
        dir.path(),
        "/api/notes/new",
        json!({ "title": "Other", "template": "missing" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_journal_note_of_a_day_is_created_once() {
    let dir = vault();
    let (status, note) = post(
        dir.path(),
        "/api/notes/journal",
        json!({ "date": "2026-11-28" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(note["path"], "journal/2026-11-28.md");
    assert!(dir.path().join("journal/2026-11-28.md").exists());

    // The journal note of today exists and keeps its text.
    let (_, note) = post(dir.path(), "/api/notes/journal", json!({})).await;
    assert_eq!(note["path"], "journal/2026-11-27.md");
    assert_eq!(
        file(dir.path(), "journal/2026-11-27.md"),
        original("journal/2026-11-27.md")
    );
}
