//! The test vault and the requests that the tests of the API share.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use cairn_core::date::LocalTime;
use cairn_core::{Clock, Date};
use serde_json::Value;
use tower::ServiceExt;

use crate::{AppState, Mode, Options, Theme, router};

/// The files of the test vault. The time of the tests is Friday 27
/// November 2026 at 10:30.
pub const FILES: &[(&str, &str)] = &[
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

pub const TILES: &str = "notes/202611271030-tiles.md";
pub const PAINT: &str = "notes/202611271040-paint.md";
pub const JOURNAL: &str = "journal/2026-11-27.md";

/// The time of the tests in seconds after 1970-01-01 00:00 UTC, for the
/// timer. Only the differences between times matter.
pub const SECONDS: i64 = 1_795_775_400;

/// Writes the test vault in a temporary folder.
pub fn vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in FILES {
        let file = dir.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    dir
}

/// Returns the text of a file of the vault, or an empty text.
pub fn file(vault: &Path, path: &str) -> String {
    std::fs::read_to_string(vault.join(path)).unwrap_or_default()
}

/// Returns the options of a server for the vault, with no token and the
/// default look. A test changes the fields that it is about.
pub fn options(vault: &Path) -> Options {
    Options {
        vault: vault.to_path_buf(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        token: None,
        theme: Theme::default(),
        mode: Mode::default(),
        clock: || None,
    }
}

/// Returns the app of a server with these options. Its clock always gives
/// 2026-11-27 at 10:30, `later` seconds after [`SECONDS`].
pub fn app(options: Options, later: i64) -> Router {
    let mut state = AppState::new(options);
    state.clock = Box::new(move || {
        let date = Date::new(2026, 11, 27)?;
        Some(Clock {
            local: LocalTime::new(date, 10, 30)?,
            now: SECONDS + later,
        })
    });
    router(Arc::new(state))
}

/// Sends a request to a server for the vault, with a JSON body if there is
/// one, and returns the status and the JSON of the answer.
pub async fn send(
    vault: &Path,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    send_at(vault, method, path, body, 0).await
}

/// Sends a request as [`send`] does, `later` seconds after the time of the
/// tests. The date and the time of day stay 2026-11-27 at 10:30.
pub async fn send_at(
    vault: &Path,
    method: &str,
    path: &str,
    body: Option<Value>,
    later: i64,
) -> (StatusCode, Value) {
    let app = app(options(vault), later);
    let builder = Request::builder().method(method).uri(path);
    let request = match body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

/// Sends `GET path`.
pub async fn get(vault: &Path, path: &str) -> (StatusCode, Value) {
    send(vault, "GET", path, None).await
}

/// Sends `POST path` with a JSON body.
pub async fn post(vault: &Path, path: &str, body: Value) -> (StatusCode, Value) {
    send(vault, "POST", path, Some(body)).await
}

/// Returns the text of each task in a JSON array of tasks.
pub fn texts(tasks: &Value) -> Vec<&str> {
    field(tasks, "text")
}

/// Returns one field of each object in a JSON array.
pub fn field<'a>(items: &'a Value, name: &str) -> Vec<&'a str> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item[name].as_str().unwrap())
        .collect()
}
