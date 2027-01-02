//! Only installed, explicitly enabled remote sites mount this guard. Use matched
//! routes, not forwarded headers, query strings or client-supplied path prefixes.
use super::{
    sessions::{self, Channel},
    setup::State,
};
use axum::{
    extract::{Extension, MatchedPath, Request},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};
use std::sync::Arc;

// Enrollment isn't mounted remotely. Give QR scanners a readable error instead
// of an empty download. No scripts, redirects, session or enrollment handlers.
pub(super) async fn missing(request: Request) -> Response {
    if request.method() != axum::http::Method::GET || request.uri().path() != "/enroll" {
        return StatusCode::NOT_FOUND.into_response();
    }
    (
        StatusCode::NOT_FOUND,
        [
            (axum::http::header::CACHE_CONTROL, "no-store"),
            (axum::http::header::REFERRER_POLICY, "no-referrer"),
            (axum::http::header::CONTENT_SECURITY_POLICY, "default-src 'none'; frame-ancestors 'none'"),
        ],
        axum::response::Html(
            "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'>\
             <title>Home connection required</title><h1>Home connection required</h1>\
             <p>This browser reached the public site. Connect to home Wi-Fi and scan the original QR code again or reopen the private link.</p>\
             <p>Already on home Wi-Fi? Ask your administrator to check local DNS.</p>",
        ),
    )
        .into_response()
}

pub(super) async fn gate(
    Extension(state): Extension<Arc<State>>,
    Extension(channel): Extension<Channel>,
    path: MatchedPath,
    mut request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if channel != Channel::RemoteHttps {
        return Err(StatusCode::FORBIDDEN);
    }
    match path.as_str() {
        "/account" | "/assets/{name}" => (),
        "/account/details" | "/account/verify" | "/session/csrf" => {
            request.extensions_mut().insert(Channel::RemoteSignIn);
        }
        "/"
        | "/settings"
        | "/tasks"
        | "/weather"
        | "/themes"
        | "/settings/themes"
        | "/themes/{id}/{*name}"
        | "/photos/{name}"
        | "/calendar/appearance"
        | "/calendar/events" => {
            match sessions::identify(
                &state.sessions,
                channel,
                request.headers(),
                sessions::now()?,
            )
            .await
            {
                Ok(_) => (),
                Err(StatusCode::UNAUTHORIZED)
                    if matches!(path.as_str(), "/" | "/settings" | "/tasks") =>
                {
                    return Ok(Redirect::to("/account").into_response());
                }
                Err(error) => return Err(error),
            }
        }
        // All of these have sessions::protect on the inner router. RemoteHttps
        // has no anonymous fallback, including for Dashboard requirements.
        "/account/identity" | "/account/picture" | "/account/profile" | "/account/security"
        | "/account/sign-out" | "/session/activity" | "/calendar/window" | "/calendar/edit"
        | "/calendar/sources" | "/calendar/refresh" | "/calendar/rules" | "/tasks/data"
        | "/album" | "/album/upload" | "/album/photo" | "/album/change" => (),
        _ => return Err(StatusCode::NOT_FOUND),
    }
    Ok(next.run(request).await)
}
