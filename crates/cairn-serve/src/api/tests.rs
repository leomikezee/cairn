use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use cairn_core::Date;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{AppState, Mode, Theme, router};

/// The files of the test vault. The date of the tests is Friday 27
/// November 2026.
const FILES: &[(&str, &str)] = &[
    ("inbox.txt", "An idea\n"),
    (
        "todo.txt",
        "(A) 2026-11-20 Order the tiles +kitchen @phone due:2026-11-30\n\
         Call Bob @waiting\n\
         Paint the wall +kitchen\n\
         x 2026-11-26 Old done task +kitchen\n\
         Pay rent due:2026-11-25\n",
    ),
    ("done.txt", "x 2026-11-27 2026-11-20 Buy paint +kitchen\n"),
    (
        "pomodoro.txt",
        "2026-11-27 09:00 25m Order the tiles +kitchen\n\
         2026-11-27 09:25 5m phase:short-break\n",
    ),
    (
        "notes/202611271030-tiles.md",
        "---\nid: '202611271030'\ntitle: Tiles\ntags: [kitchen]\n---\nSee [[Paint plan]] and [[missing]].\n",
    ),
    (
        "notes/202611271040-paint.md",
        "# Paint plan\n\nBack to [[Tiles]].\n",
    ),
    (
        "journal/2026-11-27.md",
        "# 2026-11-27\n\nWorked on the kitchen.\n",
    ),
];

const TILES: &str = "notes/202611271030-tiles.md";
const PAINT: &str = "notes/202611271040-paint.md";
const JOURNAL: &str = "journal/2026-11-27.md";

fn vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in FILES {
        let file = dir.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    dir
}

/// Sends `GET path` and returns the status and the JSON of the answer.
async fn get(vault: &Path, path: &str) -> (StatusCode, Value) {
    let app = router(Arc::new(AppState {
        vault: vault.to_path_buf(),
        token: None,
        theme: Theme::default(),
        mode: Mode::default(),
        fixed_today: Date::new(2026, 11, 27),
    }));
    let request = Request::builder().uri(path).body(Body::empty()).unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

/// Returns the text of each task in a JSON array of tasks.
fn texts(tasks: &Value) -> Vec<&str> {
    tasks
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["text"].as_str().unwrap())
        .collect()
}

/// Returns one field of each object in a JSON array.
fn field<'a>(items: &'a Value, name: &str) -> Vec<&'a str> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item[name].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn the_settings_give_the_date_of_the_server_and_the_lengths() {
    let dir = vault();
    let (status, settings) = get(dir.path(), "/api/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(settings["today"], "2026-11-27");
    assert_eq!(settings["ganzhi"], false);
    assert_eq!(settings["pomo"]["work"], 25);
}

#[tokio::test]
async fn the_next_actions_hide_waiting_tasks_and_show_the_parts_of_each_line() {
    let dir = vault();
    let (status, next) = get(dir.path(), "/api/next").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(next["name"], "next");
    assert_eq!(
        texts(&next["tasks"]),
        [
            "(A) 2026-11-20 Order the tiles +kitchen @phone due:2026-11-30",
            "Paint the wall +kitchen",
            "Pay rent due:2026-11-25",
        ]
    );

    let tiles = &next["tasks"][0];
    let reference = tiles["ref"].as_str().unwrap();
    assert!(reference.starts_with("todo:1:"), "{reference}");
    assert_eq!(tiles["list"], "todo");
    assert_eq!(tiles["line"], 1);
    assert_eq!(
        tiles["body"],
        "Order the tiles +kitchen @phone due:2026-11-30"
    );
    assert_eq!(tiles["priority"], "A");
    assert_eq!(tiles["created"], "2026-11-20");
    assert_eq!(tiles["due"], "2026-11-30");
    assert_eq!(tiles["projects"], json!(["kitchen"]));
    assert_eq!(tiles["contexts"], json!(["phone"]));
    assert_eq!(tiles["tags"], json!([["due", "2026-11-30"]]));

    // The texts of the parts, joined, are the line.
    let parts = tiles["parts"].as_array().unwrap();
    let joined: String = parts
        .iter()
        .map(|part| part["text"].as_str().unwrap())
        .collect();
    assert_eq!(joined, tiles["text"]);
    let kinds: Vec<&str> = parts
        .iter()
        .map(|part| part["kind"].as_str().unwrap())
        .filter(|kind| *kind != "space")
        .collect();
    assert_eq!(
        kinds,
        [
            "priority", "date", "text", "text", "text", "project", "context", "due"
        ]
    );
}

#[tokio::test]
async fn a_list_shows_its_open_tasks_and_the_archive_shows_every_task() {
    let dir = vault();
    let (_, inbox) = get(dir.path(), "/api/lists/inbox").await;
    assert_eq!(texts(&inbox["tasks"]), ["An idea"]);
    let (_, todo) = get(dir.path(), "/api/lists/todo").await;
    assert_eq!(todo["tasks"].as_array().unwrap().len(), 4);
    let (_, completed) = get(dir.path(), "/api/lists/todo?show=completed").await;
    assert_eq!(
        texts(&completed["tasks"]),
        ["x 2026-11-26 Old done task +kitchen"]
    );
    let (_, done) = get(dir.path(), "/api/lists/done").await;
    assert_eq!(
        texts(&done["tasks"]),
        ["x 2026-11-27 2026-11-20 Buy paint +kitchen"]
    );

    let (status, error) = get(dir.path(), "/api/lists/kitchen").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        error["error"].as_str().unwrap().contains("kitchen"),
        "{error}"
    );
    let (status, error) = get(dir.path(), "/api/lists/todo?show=some").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error["error"].as_str().unwrap().contains("open"), "{error}");
}

#[tokio::test]
async fn a_query_matches_tasks_in_every_list() {
    let dir = vault();
    let (_, tasks) = get(dir.path(), "/api/tasks?q=%2Bkitchen").await;
    assert_eq!(
        texts(&tasks),
        [
            "(A) 2026-11-20 Order the tiles +kitchen @phone due:2026-11-30",
            "Paint the wall +kitchen",
        ]
    );
    let (_, tasks) = get(dir.path(), "/api/tasks?q=paint&show=all").await;
    assert_eq!(
        texts(&tasks),
        [
            "Paint the wall +kitchen",
            "x 2026-11-27 2026-11-20 Buy paint +kitchen",
        ]
    );
}

#[tokio::test]
async fn the_projects_have_their_counts_their_tasks_and_their_notes() {
    let dir = vault();
    let (_, projects) = get(dir.path(), "/api/projects").await;
    assert_eq!(
        projects,
        json!([{ "name": "kitchen", "open": 2, "next": 2 }])
    );

    let (_, kitchen) = get(dir.path(), "/api/projects/kitchen").await;
    assert_eq!(kitchen["name"], "kitchen");
    assert_eq!(
        texts(&kitchen["tasks"]),
        [
            "(A) 2026-11-20 Order the tiles +kitchen @phone due:2026-11-30",
            "Paint the wall +kitchen",
        ]
    );
    // The note with the tag of the project belongs to it.
    assert_eq!(field(&kitchen["notes"], "path"), [TILES]);
}

#[tokio::test]
async fn the_agenda_lists_due_tasks_from_the_earliest() {
    let dir = vault();
    let (_, agenda) = get(dir.path(), "/api/agenda").await;
    assert_eq!(field(&agenda, "date"), ["2026-11-25", "2026-11-30"]);
    assert_eq!(agenda[0]["task"]["text"], "Pay rent due:2026-11-25");
    let (_, agenda) = get(dir.path(), "/api/agenda?until=2026-11-28").await;
    assert_eq!(field(&agenda, "date"), ["2026-11-25"]);
    let (status, _) = get(dir.path(), "/api/agenda?until=soon").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_day_has_its_tasks_its_journal_note_and_its_sessions() {
    let dir = vault();
    let (_, day) = get(dir.path(), "/api/days/2026-11-27").await;
    assert_eq!(day["date"], "2026-11-27");
    assert_eq!(texts(&day["due"]), Vec::<&str>::new());
    assert_eq!(
        texts(&day["done"]),
        ["x 2026-11-27 2026-11-20 Buy paint +kitchen"]
    );
    assert_eq!(day["journal"]["path"], JOURNAL);
    assert_eq!(day["journal"]["label"], "Worked on the kitchen.");
    assert_eq!(field(&day["sessions"], "phase"), ["work", "short-break"]);
    assert_eq!(day["sessions"][0]["start"], "2026-11-27 09:00");
    assert_eq!(day["work_minutes"], 25);

    let (_, day) = get(dir.path(), "/api/days/2026-11-30").await;
    assert_eq!(
        texts(&day["due"]),
        ["(A) 2026-11-20 Order the tiles +kitchen @phone due:2026-11-30"]
    );
    let (status, _) = get(dir.path(), "/api/days/tomorrow").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_month_has_its_weeks_and_the_counts_of_its_days() {
    let dir = vault();
    let (_, month) = get(dir.path(), "/api/month").await;
    assert_eq!(month["title"], "November 2026");
    assert_eq!(month["first"], "2026-11-01");
    assert_eq!(month["last"], "2026-11-30");
    // 1 November 2026 is a Sunday, the last day of its week.
    assert_eq!(
        month["weeks"][0],
        json!([null, null, null, null, null, null, "2026-11-01"])
    );
    let today = &month["days"]["2026-11-27"];
    assert_eq!(today["done"], 1);
    assert_eq!(today["pomodoros"], 1);
    assert_eq!(today["projects"], json!(["kitchen"]));
    assert_eq!(today["journal"]["path"], JOURNAL);
    assert_eq!(month["days"]["2026-11-30"]["due"], 1);
    // A day with nothing has no counts.
    assert!(month["days"].get("2026-11-02").is_none(), "{month}");

    let (_, december) = get(dir.path(), "/api/month?date=2026-12-15").await;
    assert_eq!(december["title"], "December 2026");
}

#[tokio::test]
async fn a_year_has_twelve_months() {
    let dir = vault();
    let (_, year) = get(dir.path(), "/api/year").await;
    assert_eq!(year["months"].as_array().unwrap().len(), 12);
    assert_eq!(year["months"][0]["title"], "January 2026");
    assert_eq!(year["days"]["2026-11-27"]["done"], 1);
}

#[tokio::test]
async fn the_review_starts_with_the_inbox_and_ends_with_the_done_tasks() {
    let dir = vault();
    let (_, review) = get(dir.path(), "/api/review").await;
    let sections = &review["sections"];
    assert_eq!(sections[0]["kind"], "inbox");
    assert_eq!(sections[0]["title"], "Inbox");
    assert_eq!(texts(&sections[0]["tasks"]), ["An idea"]);
    let kinds = field(sections, "kind");
    for kind in ["unarchived", "overdue", "due_soon", "context"] {
        assert!(kinds.contains(&kind), "{kind} is not in {kinds:?}");
    }
    assert_eq!(review["stalled_projects"], json!([]));
    assert_eq!(review["done"]["kind"], "done");
    assert_eq!(
        texts(&review["done"]["tasks"]),
        [
            "x 2026-11-27 2026-11-20 Buy paint +kitchen",
            "x 2026-11-26 Old done task +kitchen",
        ]
    );
}

#[tokio::test]
async fn a_folder_lists_its_notes_and_a_note_has_its_links() {
    let dir = vault();
    let (_, notes) = get(dir.path(), "/api/notes/folder").await;
    assert_eq!(notes["path"], "notes");
    assert_eq!(notes["parent"], Value::Null);
    assert_eq!(field(&notes["notes"], "path"), [TILES, PAINT]);
    assert_eq!(field(&notes["notes"], "title"), ["Tiles", "Paint plan"]);
    let (_, journal) = get(dir.path(), "/api/notes/folder?path=journal").await;
    assert_eq!(journal["notes"][0]["journal"], "2026-11-27");

    let (_, tiles) = get(dir.path(), &format!("/api/notes/note?path={TILES}")).await;
    assert_eq!(tiles["id"], "202611271030");
    assert_eq!(tiles["tags"], json!(["kitchen"]));
    assert_eq!(tiles["body"], "See [[Paint plan]] and [[missing]].");
    assert_eq!(tiles["links"][0]["note"]["path"], PAINT);
    assert_eq!(tiles["links"][1]["broken"], "missing");
    assert_eq!(
        tiles["wikilinks"],
        json!([
            { "target": "Paint plan", "path": PAINT },
            { "target": "missing", "path": null },
        ])
    );
    assert_eq!(field(&tiles["backlinks"], "path"), [PAINT]);
    assert_eq!(tiles["projects"], json!(["kitchen"]));

    let (status, _) = get(dir.path(), "/api/notes/note?path=notes/none.md").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_search_finds_the_notes_with_every_word() {
    let dir = vault();
    let (_, found) = get(dir.path(), "/api/notes/search?q=kitchen").await;
    assert_eq!(field(&found, "path"), [TILES, JOURNAL]);
    let (_, found) = get(dir.path(), "/api/notes/search?q=").await;
    assert_eq!(found, json!([]));
}
