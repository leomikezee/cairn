//! The live updates. The server watches the vault, as the full-screen
//! interface does, and tells each open browser about a change of a file
//! over Server-Sent Events. The browser then reads its view again. A change
//! of `pomodoro.state` tells the browsers that another device started or
//! stopped the timer.
//!
//! The event carries no data. The browser reads the API again, so the
//! answers stay the one source of what the vault holds.

use std::convert::Infallible;
use std::path::{Component, Path};
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::get;
use cairn_core::storage::HIDDEN_PREFIX;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use crate::AppState;

/// The path of the stream of events.
pub const EVENTS_PATH: &str = "/api/events";
/// The name of the event that says that a file of the vault changed.
const CHANGE_EVENT: &str = "change";
/// The number of signals that wait for a slow browser. A browser that falls
/// behind gets one change for all of them, which is enough.
pub const CAPACITY: usize = 16;

/// What the channel of the server carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// A file of the vault changed.
    Changed,
    /// The server stops. Each stream ends, so that the server can close its
    /// connections.
    Closing,
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route(EVENTS_PATH, get(events))
}

/// The stream of one browser: a `change` event for each change of the
/// vault, until the server stops.
async fn events(
    State(state): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(state.events.subscribe())
        .take_while(|signal| !matches!(signal, Ok(Signal::Closing)))
        .map(|_| Ok(Event::default().event(CHANGE_EVENT).data("{}")));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// Starts to watch the vault folder and sends [`Signal::Changed`] for each
/// change of a file that is not hidden. Returns `None` if the system cannot
/// watch the folder. The browsers then see a change when they read again.
/// The watcher stops when the value is dropped.
pub fn watch(vault: &Path, sender: broadcast::Sender<Signal>) -> Option<RecommendedWatcher> {
    let root = vault.to_path_buf();
    // The system can report a path through another name of the folder, for
    // example after a symbolic link. Accept both names.
    let real = root.canonicalize().ok();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        let Ok(event) = result else {
            return;
        };
        // A read of a file is not a change.
        if event.kind.is_access() {
            return;
        }
        if event
            .paths
            .iter()
            .any(|path| visible(&root, real.as_deref(), path))
        {
            // The send fails only when no browser listens.
            let _ = sender.send(Signal::Changed);
        }
    })
    .ok()?;
    watcher.watch(vault, RecursiveMode::Recursive).ok()?;
    Some(watcher)
}

/// Returns true if a path is in the vault and neither it nor a folder above
/// it in the vault is hidden. Cairn writes a hidden temporary file before
/// each file, and `.git` changes often, so both are left out.
fn visible(root: &Path, real: Option<&Path>, path: &Path) -> bool {
    let relative = path
        .strip_prefix(root)
        .ok()
        .or_else(|| real.and_then(|real| path.strip_prefix(real).ok()))
        .unwrap_or(path);
    !relative.components().any(|component| match component {
        Component::Normal(name) => name.to_string_lossy().starts_with(HIDDEN_PREFIX),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_hidden_file_or_folder_is_not_a_change() {
        let root = PathBuf::from("/home/you/vault");
        let seen = |path: &str| visible(&root, None, Path::new(path));
        assert!(seen("/home/you/vault/todo.txt"));
        assert!(seen("/home/you/vault/pomodoro.state"));
        assert!(seen("/home/you/vault/notes/202611271030-tiles.md"));
        assert!(!seen("/home/you/vault/.cairn-x1y2.tmp"));
        assert!(!seen("/home/you/vault/.git/index"));
        assert!(!seen("/home/you/vault/notes/.hidden/a.md"));
        // A hidden folder above the vault does not hide the vault.
        let hidden = PathBuf::from("/tmp/.vaults/one");
        assert!(visible(
            &hidden,
            None,
            Path::new("/tmp/.vaults/one/todo.txt")
        ));
    }
}
