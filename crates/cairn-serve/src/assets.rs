//! The files of the web UI. The binary embeds them: the HTML, the CSS, and
//! the manifest from `web/`, the icons from `icons/` of the repository, and
//! the bundles that the build script makes from the TypeScript.
//!
//! The manifest, the icons, and the service worker make the app a PWA that
//! a computer or a phone can install.

use std::hash::{DefaultHasher, Hasher};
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
/// The paths of the icons, as the manifest names them.
pub const ICON_PATHS: [&str; 3] = [
    "/icons/icon-128.png",
    "/icons/icon-256.png",
    "/icons/icon-512.png",
];

const INDEX: &str = include_str!("../web/index.html");
const SCRIPT: &str = include_str!(concat!(env!("OUT_DIR"), "/app.js"));
const EDITOR: &str = include_str!(concat!(env!("OUT_DIR"), "/editor.js"));
const STYLE: &str = include_str!("../web/app.css");
const MANIFEST: &str = include_str!("../web/manifest.webmanifest");
const WORKER: &str = include_str!(concat!(env!("OUT_DIR"), "/sw.js"));
const ICON_128: &[u8] = include_bytes!("../../../icons/icon_128.png");
const ICON_256: &[u8] = include_bytes!("../../../icons/icon_256.png");
const ICON_512: &[u8] = include_bytes!("../../../icons/icon_512.png");
/// The icons in the order of [`ICON_PATHS`].
const ICONS: [&[u8]; 3] = [ICON_128, ICON_256, ICON_512];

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

/// Returns a hash of the files of the app. It only has to change when a
/// file changes, and to stay the same while one binary runs and runs again.
/// The hasher of the standard library does both, because a new one always
/// starts with the same keys. Another version of Rust can give another
/// hash, and then the browsers load the files one more time.
fn files_hash() -> u64 {
    let mut hasher = DefaultHasher::new();
    for file in [
        INDEX.as_bytes(),
        SCRIPT.as_bytes(),
        EDITOR.as_bytes(),
        STYLE.as_bytes(),
        MANIFEST.as_bytes(),
        ICON_512,
    ] {
        hasher.write(file);
    }
    hasher.finish()
}

pub fn routes() -> Router<Arc<AppState>> {
    let icons = ICON_PATHS.into_iter().zip(ICONS);
    let routes = icons.fold(Router::new(), |routes, (path, icon)| {
        routes.route(path, get(move || async move { file(PNG, icon) }))
    });
    routes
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
}

/// Returns true for a file that a browser may load without the token: the
/// styles of the login page, and the files that install the app. None of
/// them holds data of the vault. A browser loads the manifest and the icons
/// without its cookie.
pub fn is_open(path: &str) -> bool {
    path == STYLE_PATH || path == MANIFEST_PATH || path == WORKER_PATH || ICON_PATHS.contains(&path)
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
