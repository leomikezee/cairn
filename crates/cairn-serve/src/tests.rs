use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use tower::ServiceExt;

use super::*;
use crate::assets::{ICON_PATHS, INDEX_PATH, MANIFEST_PATH, SCRIPT_PATH, STYLE_PATH, WORKER_PATH};
use crate::auth::{LOGIN_PATH, LOGOUT_PATH, TOKEN_COOKIE};

/// The token of the tests that need one.
const TOKEN: &str = "s3cret-token";

fn app(token: Option<&str>) -> Router {
    let options = Options {
        token: token.map(str::to_string),
        theme: Theme::Material,
        mode: Mode::Dark,
        ..crate::testing::options(Path::new("/home/you/vault"))
    };
    crate::testing::app(options, 0)
}

fn get(path: &str) -> Request<Body> {
    Request::builder().uri(path).body(Body::empty()).unwrap()
}

/// A request with a header, such as the cookie or `Authorization`.
fn get_with(path: &str, name: header::HeaderName, value: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .header(name, value)
        .body(Body::empty())
        .unwrap()
}

fn post_login(token: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(LOGIN_PATH)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(format!("token={token}")))
        .unwrap()
}

async fn send(app: Router, request: Request<Body>) -> Response {
    app.oneshot(request).await.unwrap()
}

async fn text(response: Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn header_of(response: &Response, name: header::HeaderName) -> String {
    response
        .headers()
        .get(name)
        .map(|value| value.to_str().unwrap().to_string())
        .unwrap_or_default()
}

#[tokio::test]
async fn the_status_names_the_version_the_vault_folder_and_the_look() {
    let response = send(app(None), get(STATUS_PATH)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        text(response).await,
        format!(
            "{{\"version\":\"{}\",\"vault\":\"vault\",\"theme\":\"material\",\"mode\":\"dark\",\"login\":false}}",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[tokio::test]
async fn the_app_serves_its_page_its_script_and_its_styles() {
    for (path, content_type) in [
        (INDEX_PATH, "text/html; charset=utf-8"),
        (SCRIPT_PATH, "text/javascript; charset=utf-8"),
        (STYLE_PATH, "text/css; charset=utf-8"),
        (MANIFEST_PATH, "application/manifest+json"),
        (WORKER_PATH, "text/javascript; charset=utf-8"),
        (ICON_PATHS[2], "image/png"),
    ] {
        let response = send(app(None), get(path)).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(header_of(&response, header::CONTENT_TYPE), content_type);
        assert_eq!(header_of(&response, header::CACHE_CONTROL), "no-cache");
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(!bytes.is_empty(), "{path}");
    }
    // The manifest is JSON, and its icons are files of the app.
    let manifest = text(send(app(None), get(MANIFEST_PATH)).await).await;
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(manifest["display"], "standalone");
    for icon in manifest["icons"].as_array().unwrap() {
        let path = icon["src"].as_str().unwrap();
        let response = send(app(None), get(path)).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
    }
}

#[tokio::test]
async fn logout_removes_the_cookie_and_opens_the_login_page() {
    let request = Request::builder()
        .method("POST")
        .uri(LOGOUT_PATH)
        .header(header::COOKIE, format!("{TOKEN_COOKIE}={TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let response = send(app(Some(TOKEN)), request).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(header_of(&response, header::LOCATION), LOGIN_PATH);
    let cookie = header_of(&response, header::SET_COOKIE);
    assert!(cookie.starts_with(&format!("{TOKEN_COOKIE}=;")), "{cookie}");
}

#[test]
fn an_address_that_other_computers_reach_needs_a_token() {
    let options = |listen: &str, token: Option<&str>| Options {
        vault: PathBuf::from("/home/you/vault"),
        listen: listen.parse::<SocketAddr>().unwrap(),
        token: token.map(str::to_string),
        theme: Theme::default(),
        mode: Mode::default(),
        clock: || None,
    };
    assert!(options("127.0.0.1:4127", None).check().is_ok());
    assert!(options("[::1]:4127", None).check().is_ok());
    let error = options("0.0.0.0:4127", None).check().unwrap_err();
    assert!(error.to_string().contains("token"), "{error}");
    assert!(options("192.168.1.20:4127", None).check().is_err());
    assert!(options("0.0.0.0:4127", Some(TOKEN)).check().is_ok());
}

#[tokio::test]
async fn with_a_token_a_request_without_it_is_refused() {
    let response = send(app(Some(TOKEN)), get(STATUS_PATH)).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // A page goes to the login page instead.
    let response = send(app(Some(TOKEN)), get(INDEX_PATH)).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(header_of(&response, header::LOCATION), LOGIN_PATH);

    // A wrong token is no token.
    let wrong = format!("{TOKEN_COOKIE}=guess");
    let response = send(
        app(Some(TOKEN)),
        get_with(STATUS_PATH, header::COOKIE, &wrong),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // The login page and its styles need no token, and neither do the files
    // that install the app, which hold no data of the vault.
    for path in [
        LOGIN_PATH,
        STYLE_PATH,
        MANIFEST_PATH,
        WORKER_PATH,
        ICON_PATHS[1],
    ] {
        let response = send(app(Some(TOKEN)), get(path)).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
    }
}

#[tokio::test]
async fn the_token_comes_in_the_cookie_or_in_the_authorization_header() {
    let cookie = format!("{TOKEN_COOKIE}={TOKEN}");
    let response = send(
        app(Some(TOKEN)),
        get_with(STATUS_PATH, header::COOKIE, &cookie),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let bearer = format!("Bearer {TOKEN}");
    let response = send(
        app(Some(TOKEN)),
        get_with(STATUS_PATH, header::AUTHORIZATION, &bearer),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_login_page_sets_the_cookie_for_the_right_token() {
    let response = send(app(Some(TOKEN)), post_login(TOKEN)).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(header_of(&response, header::LOCATION), INDEX_PATH);
    let cookie = header_of(&response, header::SET_COOKIE);
    for part in [
        format!("{TOKEN_COOKIE}={TOKEN}"),
        "HttpOnly".to_string(),
        "SameSite=Strict".to_string(),
        "Path=/".to_string(),
    ] {
        assert!(cookie.contains(&part), "{part} is not in {cookie}");
    }

    // A wrong token sets no cookie, and the login page says why.
    let response = send(app(Some(TOKEN)), post_login("guess")).await;
    assert_eq!(header_of(&response, header::SET_COOKIE), "");
    let location = header_of(&response, header::LOCATION);
    assert_eq!(location, "/login?failed");
    let page = text(send(app(Some(TOKEN)), get(&location)).await).await;
    assert!(page.contains("That token does not match."), "{page}");
    let page = text(send(app(Some(TOKEN)), get(LOGIN_PATH)).await).await;
    assert!(!page.contains("That token does not match."), "{page}");
}
