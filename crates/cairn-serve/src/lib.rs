//! The web app of Cairn: an HTTP server that reads and writes a vault
//! through `cairn-core`, and serves the web UI.
//!
//! `cairn serve` in `cairn-cli` reads the config file and calls [`run`].
//! The web UI is plain TypeScript in `web/`. The build script bundles it
//! with esbuild, and this crate embeds the bundle, so one binary serves the
//! whole app.
//!
//! The server listens on a loopback address by default. Another address
//! needs a token, see [`Options::check`] and the module [`auth`].

mod api;
mod assets;
mod auth;
mod clock;
mod events;
mod model;
mod theme;
mod timer;
mod write;

use events::Signal;
use tokio::sync::broadcast;

#[cfg(test)]
mod testing;

pub use theme::{Mode, Theme};

use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router, middleware};
use cairn_core::Date;
use cairn_core::date::LocalTime;
use serde::Serialize;

/// The path of the API that reports the server and the vault.
pub const STATUS_PATH: &str = "/api/status";
/// The start of the path of every API request. A request under it that
/// fails the token check gets a status code, not the login page.
pub const API_PREFIX: &str = "/api/";

/// What the server needs to run.
#[derive(Debug, Clone)]
pub struct Options {
    /// The vault folder.
    pub vault: PathBuf,
    /// The address and the port to listen on.
    pub listen: SocketAddr,
    /// The secret that a browser must give. `None` means no token, which
    /// [`Options::check`] allows only on a loopback address.
    pub token: Option<String>,
    /// The theme of a browser that has not chosen one.
    pub theme: Theme,
    /// The mode of a browser that has not chosen one.
    pub mode: Mode,
}

impl Options {
    /// Checks the options before the server starts. An address that other
    /// computers can reach needs a token, because the server can read and
    /// change the whole vault.
    pub fn check(&self) -> Result<(), Error> {
        if self.token.is_none() && !self.listen.ip().is_loopback() {
            return Err(Error::NoToken(self.listen));
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "cairn serve would listen on {0}, which other computers can reach. Set `token` in the \
         [serve] table of the config file first."
    )]
    NoToken(SocketAddr),
    #[error("cannot listen on {0}: {1}")]
    Listen(SocketAddr, io::Error),
    #[error("{0}")]
    Io(#[from] io::Error),
}

/// The state that every request shares.
#[derive(Debug)]
pub struct AppState {
    pub vault: PathBuf,
    pub token: Option<String>,
    pub theme: Theme,
    pub mode: Mode,
    /// A fixed time for the tests. `None` reads the clock at each request,
    /// so the views follow the date while the server runs.
    pub fixed_now: Option<LocalTime>,
    /// A fixed time in seconds after 1970-01-01 00:00 UTC for the tests of
    /// the timer. `None` reads the clock.
    pub fixed_seconds: Option<i64>,
    /// Held while a request changes the vault, so that two changes from
    /// two browsers do not read the same files and write over each other.
    pub writes: Mutex<()>,
    /// The channel of the live updates. See [`events`].
    pub events: broadcast::Sender<Signal>,
}

impl AppState {
    /// Returns the state of a server for a vault, with a token, a theme,
    /// and a mode.
    pub fn new(vault: PathBuf, token: Option<String>, theme: Theme, mode: Mode) -> AppState {
        AppState {
            vault,
            token,
            theme,
            mode,
            fixed_now: None,
            fixed_seconds: None,
            writes: Mutex::new(()),
            events: broadcast::channel(events::CAPACITY).0,
        }
    }

    /// Returns the date and the time that a request uses.
    pub fn now(&self) -> Option<LocalTime> {
        self.fixed_now.or_else(clock::now)
    }

    /// Returns the time in seconds after 1970-01-01 00:00 UTC. The timer
    /// measures with it.
    pub fn seconds(&self) -> i64 {
        self.fixed_seconds.unwrap_or_else(clock::seconds)
    }

    /// Returns the date that decides what the views hide.
    pub fn today(&self) -> Option<Date> {
        self.now().map(LocalTime::date)
    }
}

/// Runs the server until the process gets Ctrl+C or SIGTERM. `on_ready`
/// gets the address after the server listens, so that the caller can print
/// it.
pub fn run(options: Options, on_ready: impl FnOnce(SocketAddr)) -> Result<(), Error> {
    options.check()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(options.listen)
            .await
            .map_err(|error| Error::Listen(options.listen, error))?;
        on_ready(listener.local_addr()?);
        let state = Arc::new(AppState::new(
            options.vault,
            options.token,
            options.theme,
            options.mode,
        ));
        // The watcher runs until this binding goes out of scope.
        let _watcher = events::watch(&state.vault, state.events.clone());
        let closing = state.events.clone();
        axum::serve(listener, router(state))
            .with_graceful_shutdown(async move {
                shutdown().await;
                // End the streams of the live updates, which would keep
                // their connections open for ever.
                let _ = closing.send(Signal::Closing);
            })
            .await?;
        Ok::<(), Error>(())
    })
}

/// Returns the routes of the app, with the token check in front of them.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .merge(assets::routes())
        .merge(auth::routes())
        .merge(api::routes())
        .merge(write::routes())
        .merge(timer::routes())
        .merge(events::routes())
        .route(STATUS_PATH, get(status))
        .layer(middleware::from_fn_with_state(state.clone(), auth::check))
        .with_state(state)
}

/// Waits for Ctrl+C, or for SIGTERM on Unix, which a service manager sends
/// to stop a service.
async fn shutdown() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            // Without the handler, only Ctrl+C stops the server.
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}

/// The answer of [`STATUS_PATH`].
#[derive(Debug, Serialize)]
struct Status {
    /// The version of Cairn.
    version: &'static str,
    /// The name of the vault folder, without the folders above it.
    vault: String,
    /// The theme and the mode of a browser that has not chosen one.
    theme: Theme,
    mode: Mode,
    /// True if the server has a token, so a browser can log out.
    login: bool,
}

async fn status(State(state): State<Arc<AppState>>) -> Json<Status> {
    let vault = state
        .vault
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Json(Status {
        version: env!("CARGO_PKG_VERSION"),
        vault,
        theme: state.theme,
        mode: state.mode,
        login: state.token.is_some(),
    })
}

#[cfg(test)]
mod tests;
