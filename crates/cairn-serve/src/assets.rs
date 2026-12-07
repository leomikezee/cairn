//! The files of the web UI. The binary embeds them: the HTML and the CSS
//! from `web/`, and the bundle that the build script makes from the
//! TypeScript.

use std::sync::Arc;

use axum::Router;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;

use crate::AppState;

/// The path of the page of the app.
pub const INDEX_PATH: &str = "/";
/// The path of the bundle of the TypeScript.
pub const SCRIPT_PATH: &str = "/app.js";
/// The path of the styles. The login page uses them too, so a browser
/// without the token can load them.
pub const STYLE_PATH: &str = "/app.css";

const INDEX: &str = include_str!("../web/index.html");
const SCRIPT: &str = include_str!(concat!(env!("OUT_DIR"), "/app.js"));
const STYLE: &str = include_str!("../web/app.css");

pub const HTML: &str = "text/html; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
/// The browser asks the server again before it uses a file from its cache,
/// so a new version of the app shows after a reload.
const NO_CACHE: &str = "no-cache";

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(INDEX_PATH, get(|| async { file(HTML, INDEX) }))
        .route(SCRIPT_PATH, get(|| async { file(JAVASCRIPT, SCRIPT) }))
        .route(STYLE_PATH, get(|| async { file(CSS, STYLE) }))
}

/// Returns an embedded file with its type.
pub fn file(content_type: &'static str, body: &'static str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, NO_CACHE),
        ],
        body,
    )
}
