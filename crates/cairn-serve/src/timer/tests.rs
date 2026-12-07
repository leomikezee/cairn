use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::testing::{file, get, send_at, vault};

/// A number of minutes in seconds.
const fn minutes(count: i64) -> i64 {
    count * 60
}

/// Sends `POST path` `later` seconds after the time of the tests.
async fn post_at(
    dir: &std::path::Path,
    path: &str,
    body: Value,
    later: i64,
) -> (StatusCode, Value) {
    send_at(dir, "POST", path, Some(body), later).await
}

#[tokio::test]
async fn a_work_session_on_a_task_runs_and_goes_to_the_log_at_its_end() {
    let dir = vault();
    let (status, answer) = get(dir.path(), "/api/timer").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["timer"], Value::Null);
    assert_eq!(answer["work_today"], 1);
    assert_eq!(answer["lengths"]["work"], 25);

    // The test vault has the task on line 1 of the todo list.
    let (_, todo) = get(dir.path(), "/api/lists/todo").await;
    let reference = todo["tasks"][0]["ref"].as_str().unwrap().to_string();
    let (status, answer) = post_at(
        dir.path(),
        "/api/timer/start",
        json!({ "ref": reference }),
        0,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["timer"]["phase"], "work");
    assert_eq!(answer["timer"]["remaining"], minutes(25));
    assert_eq!(answer["timer"]["started"], "2026-11-27 10:30");
    assert_eq!(
        answer["timer"]["task"],
        "Order the tiles +kitchen @phone due:2026-11-30"
    );
    assert_eq!(
        answer["messages"],
        json!(["work 25:00  Order the tiles +kitchen @phone due:2026-11-30"])
    );
    assert!(file(dir.path(), "pomodoro.state").contains("phase=work"));

    // Six minutes later the timer has 19 minutes left.
    let (_, answer) = send_at(dir.path(), "GET", "/api/timer", None, minutes(6)).await;
    assert_eq!(answer["timer"]["remaining"], minutes(19));

    // A second start while the timer runs is refused.
    let (status, error) = post_at(dir.path(), "/api/timer/start", json!({}), minutes(6)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        error["error"].as_str().unwrap().contains("Stop it first"),
        "{error}"
    );

    // After its end, a stop logs the session.
    let (_, answer) = post_at(dir.path(), "/api/timer/stop", json!({}), minutes(27)).await;
    assert_eq!(
        answer["messages"],
        json!(["logged  2026-11-27 10:30 25m Order the tiles +kitchen @phone due:2026-11-30"])
    );
    assert_eq!(answer["timer"], Value::Null);
    assert_eq!(answer["work_today"], 2);
    assert!(!dir.path().join("pomodoro.state").exists());
}

#[tokio::test]
async fn a_break_after_the_end_of_the_work_logs_the_work_first() {
    let dir = vault();
    post_at(dir.path(), "/api/timer/start", json!({ "minutes": 50 }), 0).await;
    let (status, answer) = post_at(dir.path(), "/api/timer/break", json!({}), minutes(50)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        answer["messages"],
        json!(["logged  2026-11-27 10:30 50m", "short-break 05:00"])
    );
    assert_eq!(answer["timer"]["phase"], "short-break");

    // A stop before the end of the break logs nothing.
    let (_, answer) = post_at(dir.path(), "/api/timer/stop", json!({}), minutes(52)).await;
    assert_eq!(
        answer["messages"],
        json!(["stopped the short-break timer after 02:00. The log does not get a session."])
    );
    // The log has its two lines of the test vault and the work, and not the
    // break.
    assert_eq!(
        file(dir.path(), "pomodoro.txt"),
        "2026-11-27 09:00 25m Order the tiles +kitchen\n\
         2026-11-27 09:25 5m phase:short-break\n\
         2026-11-27 10:30 50m\n"
    );
}

#[tokio::test]
async fn a_stop_without_a_timer_says_so() {
    let dir = vault();
    let (status, answer) = post_at(dir.path(), "/api/timer/stop", json!({}), 0).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["messages"], json!(["no timer runs"]));
}

#[tokio::test]
async fn the_events_are_a_stream_of_server_sent_events() {
    let dir = vault();
    let response = {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;
        let state = crate::AppState::new(
            dir.path().to_path_buf(),
            None,
            crate::Theme::default(),
            crate::Mode::default(),
        );
        crate::router(std::sync::Arc::new(state))
            .oneshot(
                Request::builder()
                    .uri("/api/events")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    };
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["content-type"].to_str().unwrap(),
        "text/event-stream"
    );
}
