//! The token check. Without a token in the config file, every request
//! passes, and [`Options::check`](crate::Options::check) allows that only on
//! a loopback address. With a token, a request must give it, in the cookie
//! that the login page sets or in an `Authorization: Bearer` header.

use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use serde::Deserialize;

use crate::assets::{self, HTML, INDEX_PATH};
use crate::{API_PREFIX, AppState};

/// The path of the login page.
pub const LOGIN_PATH: &str = "/login";
/// The path that removes the cookie of the token from the browser.
pub const LOGOUT_PATH: &str = "/logout";
/// The cookie that keeps the token in a browser.
pub const TOKEN_COOKIE: &str = "cairn_token";
/// The query of the login page after a wrong token.
const FAILED_QUERY: &str = "failed";
/// The start of the value of an `Authorization` header with a token.
const BEARER_PREFIX: &str = "Bearer ";
/// The text in the login page that the message replaces.
const MESSAGE_SLOT: &str = "<!-- message -->";
/// The message after a wrong token.
const WRONG_TOKEN: &str =
    "<p class=\"error\">That token does not match. Copy it again from the config file.</p>";

const LOGIN_PAGE: &str = include_str!("../web/login.html");

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(LOGIN_PATH, get(login_page).post(login))
        .route(LOGOUT_PATH, post(logout))
}

/// Removes the cookie of the token, so that this browser needs the token
/// again, and opens the login page.
async fn logout(jar: CookieJar) -> Response {
    let cookie = Cookie::build((TOKEN_COOKIE, "")).path(INDEX_PATH);
    (jar.remove(cookie), Redirect::to(LOGIN_PATH)).into_response()
}

/// The form of the login page.
#[derive(Debug, Deserialize)]
struct LoginForm {
    token: String,
}

async fn login_page(RawQuery(query): RawQuery) -> impl IntoResponse {
    let message = if query.as_deref() == Some(FAILED_QUERY) {
        WRONG_TOKEN
    } else {
        ""
    };
    (
        [(header::CONTENT_TYPE, HTML)],
        LOGIN_PAGE.replace(MESSAGE_SLOT, message),
    )
}

/// Sets the cookie if the token is right, and opens the app. A wrong token
/// goes back to the login page with a message.
async fn login(
    State(state): State<Arc<AppState>>,
    jar: CookieJar,
    Form(form): Form<LoginForm>,
) -> Response {
    match &state.token {
        Some(token) if same(token, &form.token) => {
            let cookie = Cookie::build((TOKEN_COOKIE, form.token))
                .path(INDEX_PATH)
                .http_only(true)
                .same_site(SameSite::Strict)
                .permanent();
            (jar.add(cookie), Redirect::to(INDEX_PATH)).into_response()
        }
        Some(_) => Redirect::to(&format!("{LOGIN_PATH}?{FAILED_QUERY}")).into_response(),
        // Without a token there is nothing to log in to.
        None => Redirect::to(INDEX_PATH).into_response(),
    }
}

/// Lets a request through if the server has no token, if the request gives
/// the token, or if it asks for the login page or its styles. Otherwise an
/// API request gets 401, and a page request goes to the login page.
pub async fn check(State(state): State<Arc<AppState>>, request: Request, next: Next) -> Response {
    let Some(token) = &state.token else {
        return next.run(request).await;
    };
    let path = request.uri().path();
    let open = path == LOGIN_PATH || assets::is_open(path);
    let api = path.starts_with(API_PREFIX);
    if open || given(&request).is_some_and(|given| same(token, &given)) {
        return next.run(request).await;
    }
    if api {
        StatusCode::UNAUTHORIZED.into_response()
    } else {
        Redirect::to(LOGIN_PATH).into_response()
    }
}

/// Returns the token that a request gives, from the cookie or else from the
/// `Authorization: Bearer` header.
fn given(request: &Request) -> Option<String> {
    if let Some(cookie) = CookieJar::from_headers(request.headers()).get(TOKEN_COOKIE) {
        return Some(cookie.value().to_string());
    }
    request
        .headers()
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix(BEARER_PREFIX)
        .map(str::to_string)
}

/// Compares two tokens in a time that does not depend on where they differ.
fn same(token: &str, given: &str) -> bool {
    constant_time_eq::constant_time_eq(token.as_bytes(), given.as_bytes())
}
