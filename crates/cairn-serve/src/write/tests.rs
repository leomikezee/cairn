use std::path::Path;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::testing::{FILES, PAINT, file, get, post, vault};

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
async fn a_task_says_how_it_repeats() {
    let dir = vault();
    let (_, changed) = post(
        dir.path(),
        "/api/tasks/add",
        json!({ "text": "Water the plants due:2026-12-01 rec:+1w" }),
    )
    .await;
    assert_eq!(
        changed["task"]["recurrence"],
        json!({ "interval": "1w", "text": "every 1w, from the due date" })
    );
    let (_, changed) = post(
        dir.path(),
        "/api/tasks/add",
        json!({ "text": "Clean the filter rec:3m" }),
    )
    .await;
    assert_eq!(
        changed["task"]["recurrence"],
        json!({ "interval": "3m", "text": "every 3m, from completion" })
    );
}

#[tokio::test]
async fn a_list_that_does_not_exist_is_not_found() {
    let dir = vault();
    let (status, error) = post(
        dir.path(),
        "/api/tasks/add",
        json!({ "text": "Buy tiles", "list": "kitchen" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        error["error"].as_str().unwrap().contains("+kitchen"),
        "{error}"
    );
    assert_eq!(file(dir.path(), "inbox.txt"), original("inbox.txt"));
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

#[tokio::test]
async fn reorder_moves_a_task_to_the_place_of_another_task() {
    let dir = vault();
    let paint = ref_of(dir.path(), "todo", "Paint the wall +kitchen").await;
    let order = ref_of(
        dir.path(),
        "todo",
        "(A) 2026-11-20 Order the tiles +kitchen @phone due:2026-11-30",
    )
    .await;
    let (status, changed) = post(
        dir.path(),
        "/api/tasks/reorder",
        json!({ "ref": paint, "to": order }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["task"]["text"], "Paint the wall +kitchen");
    assert_eq!(changed["task"]["line"], 1);
    assert!(
        file(dir.path(), "todo.txt").starts_with("Paint the wall +kitchen\n(A) 2026-11-20 Order"),
        "{}",
        file(dir.path(), "todo.txt")
    );
}

#[tokio::test]
async fn reorder_stays_in_one_list() {
    let dir = vault();
    let idea = ref_of(dir.path(), "inbox", "An idea").await;
    let paint = ref_of(dir.path(), "todo", "Paint the wall +kitchen").await;
    let (status, _) = post(
        dir.path(),
        "/api/tasks/reorder",
        json!({ "ref": idea, "to": paint }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(file(dir.path(), "inbox.txt"), original("inbox.txt"));
    assert_eq!(file(dir.path(), "todo.txt"), original("todo.txt"));
}

#[tokio::test]
async fn a_note_is_saved_only_over_the_text_that_the_browser_read() {
    let dir = vault();
    let (_, note) = get(dir.path(), &format!("/api/notes/note?path={PAINT}")).await;
    let base = note["text"].as_str().unwrap().to_string();
    assert_eq!(base, original(PAINT));

    let text = "# Paint plan\n\nTwo coats. Back to [[Tiles]].\n";
    let (status, saved) = post(
        dir.path(),
        "/api/notes/save",
        json!({ "path": PAINT, "base": base, "text": text }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["title"], "Paint plan");
    assert_eq!(file(dir.path(), PAINT), text);

    // The old text is not the text of the file any more.
    let (status, _) = post(
        dir.path(),
        "/api/notes/save",
        json!({ "path": PAINT, "base": base, "text": "lost" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(file(dir.path(), PAINT), text);
}

#[tokio::test]
async fn only_a_note_can_be_saved_or_deleted() {
    let dir = vault();
    let base = original("todo.txt");
    let (status, _) = post(
        dir.path(),
        "/api/notes/save",
        json!({ "path": "todo.txt", "base": base, "text": "gone" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post(
        dir.path(),
        "/api/notes/delete",
        json!({ "path": "todo.txt", "base": base }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(file(dir.path(), "todo.txt"), base);
}

#[tokio::test]
async fn delete_removes_a_note_that_did_not_change() {
    let dir = vault();
    let (status, _) = post(
        dir.path(),
        "/api/notes/delete",
        json!({ "path": PAINT, "base": "an older text" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(dir.path().join(PAINT).exists());

    let (status, changed) = post(
        dir.path(),
        "/api/notes/delete",
        json!({ "path": PAINT, "base": original(PAINT) }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert!(!dir.path().join(PAINT).exists());
}

#[tokio::test]
async fn a_new_folder_shows_in_its_folder_before_it_has_a_note() {
    let dir = vault();
    let (status, created) = post(
        dir.path(),
        "/api/notes/folders/new",
        json!({ "folder": "projects/kitchen" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    assert_eq!(created["path"], "notes/projects/kitchen");
    assert!(dir.path().join("notes/projects/kitchen").is_dir());

    let (_, folder) = get(dir.path(), "/api/notes/folder?path=notes/projects").await;
    assert_eq!(
        folder["folders"],
        json!([{ "name": "kitchen", "path": "notes/projects/kitchen", "notes": 0 }])
    );

    // The same folder again, or a folder outside notes/, changes nothing.
    let (status, _) = post(
        dir.path(),
        "/api/notes/folders/new",
        json!({ "folder": "projects/kitchen" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = post(
        dir.path(),
        "/api/notes/folders/new",
        json!({ "folder": "../outside" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!dir.path().join("outside").exists());
}

#[tokio::test]
async fn a_template_is_created_read_saved_and_deleted() {
    let dir = vault();
    let (status, created) = post(
        dir.path(),
        "/api/templates/new",
        json!({ "name": "work/standup.md" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    assert_eq!(created["name"], "work/standup");
    assert_eq!(created["path"], "notes/templates/work/standup.md");
    let base = created["text"].as_str().unwrap().to_string();
    assert_eq!(file(dir.path(), "notes/templates/work/standup.md"), base);
    // A template that exists is not created again.
    let (status, _) = post(
        dir.path(),
        "/api/templates/new",
        json!({ "name": "work/standup" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_, read) = get(dir.path(), "/api/templates/template?name=work/standup").await;
    assert_eq!(read["text"], base);
    // The list has the file of each template beside its name.
    let (_, files) = get(dir.path(), "/api/templates/files").await;
    assert_eq!(
        files,
        json!([{ "name": "work/standup", "path": "notes/templates/work/standup.md" }])
    );

    let text = "# {{title}}\n\n## Yesterday\n\n## Today\n";
    let (status, saved) = post(
        dir.path(),
        "/api/templates/save",
        json!({ "name": "work/standup", "base": base, "text": text }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(file(dir.path(), "notes/templates/work/standup.md"), text);
    // The old text is not the text of the file any more.
    let (status, _) = post(
        dir.path(),
        "/api/templates/save",
        json!({ "name": "work/standup", "base": base, "text": "lost" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = post(
        dir.path(),
        "/api/templates/delete",
        json!({ "name": "work/standup", "base": base }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, _) = post(
        dir.path(),
        "/api/templates/delete",
        json!({ "name": "work/standup", "base": text }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!dir.path().join("notes/templates/work/standup.md").exists());
    let (status, _) = get(dir.path(), "/api/templates/template?name=work/standup").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
