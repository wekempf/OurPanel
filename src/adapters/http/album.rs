//! Shared photographs are private data, never static assets or theme files.
#[cfg(test)]
mod tests;
use super::{
    sessions::{self, Browser, Channel, Manager},
    setup::{State, designation},
};
use crate::{
    adapters::sqlite::photos::Change, application::sessions::Session, session::Requirement,
};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Extension, Request},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use image::{DynamicImage, ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{io::Cursor, sync::Arc};
use tokio::sync::Semaphore;

pub(super) const LIMIT: usize = 1024 * 1024;
const BUSY: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
static UPLOADS: Semaphore = Semaphore::const_new(2);
static DECODERS: Semaphore = Semaphore::const_new(1);

pub(super) fn routes(manager: Manager) -> Router {
    let reads = Router::new()
        .route("/album", get(list))
        .route("/album/photo", get(read));
    let changes = Router::new().route("/album/change", post(change));
    let upload = Router::new()
        .route("/album/upload", post(upload))
        .layer(DefaultBodyLimit::max(LIMIT));
    sessions::protect(reads, manager.clone(), Requirement::Dashboard)
        .merge(sessions::protect(
            changes,
            manager.clone(),
            Requirement::Account,
        ))
        .merge(
            sessions::protect(upload, manager, Requirement::Account)
                .layer(middleware::from_fn(admit)),
        )
}

// Bound large bodies before buffering and reject anonymous senders early.
// Normal session middleware rechecks access and CSRF after the upload.
async fn admit(
    Extension(state): Extension<Arc<State>>,
    Extension(channel): Extension<Channel>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let _permit = UPLOADS.try_acquire().map_err(|_| BUSY)?;
    if !request
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v == "image/jpeg")
    {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let browser = sessions::identify(
        &state.sessions,
        channel,
        request.headers(),
        sessions::now()?,
    )
    .await?;
    if !browser.signed_in() {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(next.run(request).await)
}

async fn access(
    state: &State,
    channel: Channel,
    session: &Session,
    headers: &HeaderMap,
) -> Result<bool, StatusCode> {
    if session.account().is_some() {
        return Ok(true);
    }
    if channel == Channel::LocalHttps && designation(state, headers).await?.is_some() {
        return Ok(false);
    }
    Err(StatusCode::FORBIDDEN)
}
async fn list(
    Extension(state): Extension<Arc<State>>,
    Extension(channel): Extension<Channel>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    let manage = access(&state, channel, &session, &headers).await?;
    let photos = state
        .installation
        .database
        .album(manage)
        .await
        .map_err(|_| BUSY)?;
    Ok(Json(
        json!({"manage":manage,"photos":photos.into_iter().map(|(id,revision,deleted)|json!({"id":id,"revision":revision,"deleted":deleted})).collect::<Vec<_>>()}),
    ))
}
async fn read(
    Extension(state): Extension<Arc<State>>,
    Extension(channel): Extension<Channel>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let manage = access(&state, channel, &session, &headers).await?;
    let id = headers
        .get("x-photo-id")
        .and_then(|v| v.to_str().ok())
        .filter(|id| id.len() == 36)
        .ok_or(StatusCode::BAD_REQUEST)?;
    let bytes = state
        .installation
        .database
        .photo(id.into(), headers.contains_key("x-preview"), manage)
        .await
        .map_err(|_| BUSY)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Delete,
    Restore,
    Purge,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    id: String,
    revision: String,
    action: Action,
}
async fn change(
    Extension(state): Extension<Arc<State>>,
    Json(edit): Json<Edit>,
) -> Result<StatusCode, StatusCode> {
    let action = match edit.action {
        Action::Delete => Change::Delete,
        Action::Restore => Change::Restore,
        Action::Purge => Change::Purge,
    };
    if state
        .installation
        .database
        .change_photo(edit.id, edit.revision, action)
        .await
        .map_err(|_| BUSY)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::CONFLICT)
    }
}

async fn upload(
    Extension(state): Extension<Arc<State>>,
    Extension(browser): Extension<Arc<Browser>>,
    body: Bytes,
) -> Result<StatusCode, StatusCode> {
    let permit = DECODERS.try_acquire().map_err(|_| BUSY)?;
    let (full, preview) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        normalize(&body)
    })
    .await
    .map_err(|_| BUSY)?
    .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    browser
        .recheck(&state.sessions, Requirement::Account)
        .await?;
    if !state
        .installation
        .database
        .add_photo(full, preview)
        .await
        .map_err(|_| BUSY)?
    {
        return Err(StatusCode::INSUFFICIENT_STORAGE);
    }
    Ok(StatusCode::CREATED)
}
fn normalize(input: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut reader = ImageReader::with_format(Cursor::new(input), ImageFormat::Jpeg);
    let mut limits = Limits::default();
    limits.max_image_width = Some(1920);
    limits.max_image_height = Some(1920);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let photo = reader.decode().ok()?;
    fn encode(photo: &DynamicImage, quality: u8) -> Option<Vec<u8>> {
        let mut output = Vec::new();
        JpegEncoder::new_with_quality(&mut output, quality)
            .encode_image(photo)
            .ok()?;
        Some(output)
    }
    let mut full = encode(&photo, 86)?;
    if full.len() > LIMIT {
        full = encode(&photo, 68)?;
    }
    let preview = encode(&photo.thumbnail(320, 320), 72)?;
    (full.len() <= LIMIT && preview.len() <= 65536).then_some((full, preview))
}
