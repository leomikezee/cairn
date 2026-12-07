//! The files of the web UI. The binary embeds them: the HTML, the CSS, and
//! the manifest from `web/`, the icons from `icons/` of the repository, and
//! the bundles that the build script makes from the TypeScript.
//!
//! The manifest, the icons, and the service worker make the app a PWA that
//! a computer or a phone can install.

use std::sync::{Arc, LazyLock};

use axum::Router;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;

use crate::AppState;

/// The path of the page of the app.
pub const INDEX_PATH: &str = "/";
/// The path of the bundle of the TypeScript.
pub const SCRIPT_PATH: &str = "/app.js";
/// The path of the bundle of the markdown editor. The app loads it only
/// when a person edits a note.
pub const EDITOR_PATH: &str = "/editor.js";
/// The path of the styles. The login page uses them too, so a browser
/// without the token can load them.
pub const STYLE_PATH: &str = "/app.css";
/// The path of the manifest of the PWA.
pub const MANIFEST_PATH: &str = "/manifest.webmanifest";
/// The path of the service worker. Its scope is the folder of its path, so
/// it must be at the root to serve the whole app.
pub const WORKER_PATH: &str = "/sw.js";
/// The start of the path of each icon.
pub const ICONS_PREFIX: &str = "/icons/";

const INDEX: &str = include_str!("../web/index.html");
const SCRIPT: &str = include_str!(concat!(env!("OUT_DIR"), "/app.js"));
const EDITOR: &str = include_str!(concat!(env!("OUT_DIR"), "/editor.js"));
const STYLE: &str = include_str!("../web/app.css");
const MANIFEST: &str = include_str!("../web/manifest.webmanifest");
const WORKER: &str = include_str!(concat!(env!("OUT_DIR"), "/sw.js"));
const ICON_128: &[u8] = include_bytes!("../../../icons/icon_128.png");
const ICON_256: &[u8] = include_bytes!("../../../icons/icon_256.png");
const ICON_512: &[u8] = include_bytes!("../../../icons/icon_512.png");

/// The text in the service worker that the version of the files replaces.
const VERSION_SLOT: &str = "__CAIRN_VERSION__";

pub const HTML: &str = "text/html; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const MANIFEST_TYPE: &str = "application/manifest+json";
const PNG: &str = "image/png";
/// The browser asks the server again before it uses a file from its cache,
/// so a new version of the app shows after a reload.
const NO_CACHE: &str = "no-cache";

/// The service worker with the version of the files of the app. The version
/// changes with each change of a file, so the service worker of a new
/// version replaces the copy that the old one kept.
static VERSIONED_WORKER: LazyLock<String> = LazyLock::new(|| {
    let version = format!("{}-{:016x}", env!("CARGO_PKG_VERSION"), files_hash());
    WORKER.replace(VERSION_SLOT, &version)
});

/// Returns a hash of the files of the app, FNV-1a with 64 bits. It only has
/// to change when a file changes, so a simple hash is enough.
fn files_hash() -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET;
    for file in [
        INDEX.as_bytes(),
        SCRIPT.as_bytes(),
        EDITOR.as_bytes(),
        STYLE.as_bytes(),
        MANIFEST.as_bytes(),
        ICON_512,
    ] {
        for byte in file {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    hash
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(INDEX_PATH, get(|| async { file(HTML, INDEX) }))
        .route(SCRIPT_PATH, get(|| async { file(JAVASCRIPT, SCRIPT) }))
        .route(EDITOR_PATH, get(|| async { file(JAVASCRIPT, EDITOR) }))
        .route(STYLE_PATH, get(|| async { file(CSS, STYLE) }))
        .route(
            MANIFEST_PATH,
            get(|| async { file(MANIFEST_TYPE, MANIFEST) }),
        )
        .route(
            WORKER_PATH,
            get(|| async { file(JAVASCRIPT, VERSIONED_WORKER.as_str()) }),
        )
        .route("/icons/icon-128.png", get(|| async { file(PNG, ICON_128) }))
        .route("/icons/icon-256.png", get(|| async { file(PNG, ICON_256) }))
        .route("/icons/icon-512.png", get(|| async { file(PNG, ICON_512) }))
}

/// Returns true for a file that a browser may load without the token: the
/// styles of the login page, and the files that install the app. None of
/// them holds data of the vault. A browser loads the manifest and the icons
/// without its cookie.
pub fn is_open(path: &str) -> bool {
    path == STYLE_PATH
        || path == MANIFEST_PATH
        || path == WORKER_PATH
        || path.starts_with(ICONS_PREFIX)
}

/// Returns an embedded file with its type.
pub fn file<B: IntoResponse>(content_type: &'static str, body: B) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, NO_CACHE),
        ],
        body,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_service_worker_has_the_version_of_the_files() {
        assert!(!VERSIONED_WORKER.contains(VERSION_SLOT));
        assert!(VERSIONED_WORKER.contains(env!("CARGO_PKG_VERSION")));
    }
}
