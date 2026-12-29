use super::{
    sessions::{self, Browser, Manager},
    setup::State,
};
use crate::{
    application::{
        connection::{Connections, Secret},
        provider::Error,
        sessions::Session,
    },
    session::Requirement,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Extension, rejection::JsonRejection},
    http::StatusCode,
    routing::post,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

type Failure = (StatusCode, &'static str);
pub(super) fn failure(error: Error) -> Failure {
    let message = match error {
        Error::Disabled => "Ask the operator to configure OpenBao and check its CA certificate.",
        Error::Store => {
            "Cannot access the credential store. Ask the operator to check OpenBao and its service token."
        }
        Error::Database => {
            "Settings are temporarily busy. Check the current connection before retrying."
        }
        Error::Authentication => {
            "Apple rejected access. Check your Apple Account and app-specific password."
        }
        Error::Provider => "Could not read iCloud Calendar. Check connectivity and try again.",
        Error::Stale => "The selection expired or the connection changed. Reload and test again.",
        Error::Capacity => "Too many pending calendar tests. Try again in five minutes.",
        Error::Invalid => "Check the Apple Account, app-specific password and calendar selection.",
    };
    (StatusCode::UNPROCESSABLE_ENTITY, message)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Status,
    Discover {
        revision: i64,
        credentials: Option<Secret>,
    },
    Save {
        ticket: String,
        index: usize,
    },
    Link {
        revision: i64,
    },
    Disconnect {
        revision: i64,
    },
    Cancel,
    Cleanup,
}

pub(super) fn routes(manager: Manager) -> Router {
    let routes = Router::new()
        .route("/account/calendar", post(manage))
        .layer(DefaultBodyLimit::max(8192));
    sessions::protect(routes, manager, Requirement::Integrations)
}

async fn manage(
    Extension(state): Extension<Arc<State>>,
    Extension(browser): Extension<Arc<Browser>>,
    Extension(session): Extension<Session>,
    body: Result<Json<Request>, JsonRejection>,
) -> Result<Json<Value>, Failure> {
    let service = state.provider.clone();
    let db = state.installation.database.clone();
    let key = session.binding();
    let recheck = || browser.recheck(&state.sessions, Requirement::Integrations);
    let denied = |status| (status, "Confirm administrator access again.");
    let owner = session
        .account()
        .ok_or_else(|| denied(StatusCode::FORBIDDEN))?
        .bytes();
    let reusable = |revision| db.may_reuse_family(owner, revision);
    let Json(request) = body.map_err(|_| failure(Error::Invalid))?;
    let (revision, next) = match request {
        Request::Status => {
            let snapshot = db.snapshot().await.map_err(|_| failure(Error::Database))?;
            let reuse = reusable(snapshot.revision)
                .await
                .map_err(|_| failure(Error::Database))?;
            let linkable = state.decorations
                && reuse
                && db
                    .personal_login(owner)
                    .await
                    .map_err(|_| failure(Error::Database))?
                    .is_none();
            return Ok(Json(
                json!({"available":service.available(),"linkable":linkable,"reuse":reuse,"revision":snapshot.revision,"name":snapshot.selection.map(|s|s.name)}),
            ));
        }
        Request::Link { revision } => {
            if !state.decorations {
                return Err(failure(Error::Disabled));
            }
            recheck().await.map_err(denied)?;
            if !db
                .link_family(owner, revision)
                .await
                .map_err(|_| failure(Error::Database))?
            {
                return Err((
                    StatusCode::CONFLICT,
                    "Already linked or changed. Check My Account → Calendars.",
                ));
            }
            return Ok(Json(json!({"linked":true})));
        }
        Request::Cancel => {
            service.discard(key);
            return Ok(Json(json!({})));
        }
        Request::Cleanup => {
            service.cleanup().await.map_err(failure)?;
            return Ok(Json(json!({})));
        }
        Request::Discover {
            revision,
            credentials,
        } => {
            let saved = credentials.is_none();
            if saved
                && !reusable(revision)
                    .await
                    .map_err(|_| failure(Error::Database))?
            {
                return Err(failure(Error::Stale));
            }
            let options = service
                .discover(key, credentials, revision)
                .await
                .map_err(failure)?;
            if saved
                && !reusable(revision)
                    .await
                    .map_err(|_| failure(Error::Database))?
            {
                service.discard(key);
                return Err(failure(Error::Stale));
            }
            if let Err(err) = recheck().await {
                service.discard(key);
                return Err(denied(err));
            }
            return Ok(Json(
                json!({"ticket":options.ticket.to_string(),"names":options.names}),
            ));
        }
        Request::Save { ticket, index } => {
            let (revision, selection) = service
                .prepare(key, &ticket, index)
                .await
                .map_err(failure)?;
            (revision, Some(selection))
        }
        Request::Disconnect { revision } => {
            service.discard(key);
            (revision, None)
        }
    };
    recheck().await.map_err(denied)?;
    if !db
        .replace(revision, next)
        .await
        .map_err(|_| failure(Error::Database))?
    {
        return Err(failure(Error::Stale));
    }
    service.changed();
    Ok(Json(json!({"changed":true})))
}
