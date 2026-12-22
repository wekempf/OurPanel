use super::{
    sessions::{self, Manager, now},
    setup::{State, invalid_password},
};
use crate::{
    adapters::{
        passkeys::{Enrollment, Subject},
        passwords,
    },
    application::{
        administration::{Administration, Error},
        passkeys::Label,
        sessions::{Session, Token},
        setup::{Credential, Household},
    },
    password::Password,
};
use askama::Template;
use axum::{
    Json, Router,
    extract::{Extension, rejection::JsonRejection},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Template)]
#[template(path = "enroll.html")]
struct Page;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    token: String,
    step: Step,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    View,
    Password {
        password: String,
    },
    Passkey,
    Finish {
        ticket: String,
        response: Value,
        label: String,
    },
}

type Failure = (StatusCode, &'static str);
const CLOSED: Failure = (
    StatusCode::GONE,
    "This link has expired, was revoked or was already used. Ask for a new link.",
);
const BUSY: Failure = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Enrollment is temporarily unavailable. Try again shortly.",
);
const KEY: Failure = (
    StatusCode::BAD_REQUEST,
    "Couldn’t enroll this passkey. Check the name and try again.",
);
fn failure(error: Error) -> Failure {
    if error == Error::Unavailable {
        BUSY
    } else {
        CLOSED
    }
}

pub(super) fn routes(manager: Manager) -> Router {
    let enroll = sessions::protect(
        Router::new().route("/enroll/claim", post(claim)),
        manager,
        crate::session::Requirement::Dashboard,
    );
    Router::new()
        .route(
            "/enroll",
            get(|| async {
                Page.render()
                    .map(Html)
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
            }),
        )
        .merge(enroll)
}
async fn claim(
    Extension(state): Extension<Arc<State>>,
    Extension(home): Extension<Arc<Household>>,
    Extension(session): Extension<Session>,
    body: Result<Json<Request>, JsonRejection>,
) -> Result<Response, Failure> {
    if session.account().is_some() {
        return Err((
            StatusCode::CONFLICT,
            "Sign out of your current account, then reopen the original link.",
        ));
    }
    let Json(request) = body.map_err(|_| CLOSED)?;
    let token = Token::parse(&request.token).ok_or(CLOSED)?;
    let db = &state.installation.database;
    let at = now().map_err(|_| BUSY)?;
    let account = db
        .recipient(&token, i64::try_from(at).map_err(|_| BUSY)?)
        .await
        .map_err(failure)?;
    let recovery = account.membership.state == crate::identity::State::Active;
    let purpose = if recovery {
        Enrollment::Recovery
    } else {
        Enrollment::Invitation
    };
    let credential = match request.step {
        Step::View => {
            return Ok(Json(json!({
                "display": account.display_name.as_str(), "username": account.username.as_str(),
                "passwords": home.methods.passwords(), "passkeys": home.methods.passkeys(),
                "minimum": home.policy.minimum(), "recovery": recovery
            }))
            .into_response());
        }
        Step::Password { password } if home.methods.passwords() => {
            let verifier = passwords::prepare(
                home.policy,
                Password::parse(&password).map_err(invalid_password)?,
            )
            .await
            .map_err(|error| match error {
                passwords::Error::Policy(v) => invalid_password(v),
                _ => BUSY,
            })?;
            Credential::Password(account.id, verifier)
        }
        Step::Passkey => {
            let subject = Subject {
                owner: account.id,
                username: &account.username,
                display: &account.display_name,
            };
            let challenge = state
                .passkeys
                .get(&home)?
                .enroll(&session, purpose, subject, &[], at)
                .map_err(|_| KEY)?;
            return Ok(Json(challenge).into_response());
        }
        Step::Finish {
            ticket,
            response,
            label,
        } => {
            let registered = state
                .passkeys
                .get(&home)?
                .registered(&session, purpose, &ticket, response, at)
                .map_err(|_| KEY)?;
            if registered.owner() != account.id {
                return Err(CLOSED);
            }
            Credential::Passkey(registered, Label::new(&label).map_err(|_| KEY)?)
        }
        _ => return Err(CLOSED),
    };
    let at = now().map_err(|_| BUSY)?;
    let id = db
        .redeem(&token, credential, i64::try_from(at).map_err(|_| BUSY)?)
        .await
        .map_err(failure)?;
    if recovery {
        state
            .telemetry
            .recovery(crate::telemetry::RecoveryEvent::Redeemed);
    }
    let issued = state.sessions.login(id, at).await.map_err(|_| BUSY)?;
    Ok((
        sessions::authenticated_cookie(Some(&issued.cookie)),
        StatusCode::NO_CONTENT,
    )
        .into_response())
}
