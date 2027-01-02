//! Personal security endpoints. Credential verification is separate from granting
//! a session, rotating a proof, or changing the authenticated account.
use super::{
    sessions::{self, Channel, Manager, now},
    setup::{State, invalid_password},
};
use crate::{
    adapters::{
        passkeys::{Authentication, Ceremonies, Enrollment, Subject},
        passwords,
        server::PasswordSource,
    },
    application::{
        accounts::{Accounts, Change},
        passkeys::{self, Label, Store},
        passwords::{self as verification, Passwords},
        sessions::{Revoke, Session, Transition},
        setup::Household,
    },
    identity::{Account, AccountId, DisplayName, Role, Username},
    password::Password,
    session::Requirement,
};
use askama::Template;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Extension, rejection::JsonRejection},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

type Failure = (StatusCode, &'static str);
const DENIED: Failure = (
    StatusCode::UNAUTHORIZED,
    "Couldn’t verify your sign-in. Check your details or try again later.",
);
const BUSY: Failure = (
    StatusCode::SERVICE_UNAVAILABLE,
    "OurPanel is busy. Try again shortly.",
);
const INVALID: Failure = (StatusCode::BAD_REQUEST, "Check the details and try again.");
fn time() -> Result<u64, Failure> {
    now().map_err(|_| BUSY)
}
fn user(session: &Session) -> Result<AccountId, Failure> {
    session.account().ok_or(DENIED)
}
fn key_error(error: passkeys::Error) -> Failure {
    match error {
        passkeys::Error::Capacity | passkeys::Error::Unavailable => BUSY,
        passkeys::Error::Label => (
            StatusCode::BAD_REQUEST,
            "Name the passkey using 1–80 characters.",
        ),
        passkeys::Error::Duplicate => (
            StatusCode::CONFLICT,
            "That passkey or name is already in use.",
        ),
        passkeys::Error::LastMethod => (
            StatusCode::CONFLICT,
            "Add another sign-in method before removing this one.",
        ),
        _ => DENIED,
    }
}
#[derive(Default)]
pub(super) struct RelyingParty(Mutex<Option<Configured>>);
struct Configured {
    origin: String,
    rp: String,
    server: Arc<Ceremonies>,
}
impl RelyingParty {
    pub(super) fn get(&self, home: &Household) -> Result<Arc<Ceremonies>, Failure> {
        if !home.methods.passkeys() {
            return Err(DENIED);
        }
        let mut current = self.0.lock().map_err(|_| BUSY)?;
        if let Some(cached) = current.as_ref()
            && cached.origin == home.origin
            && cached.rp == home.rp
        {
            return Ok(cached.server.clone());
        }
        let server = Arc::new(Ceremonies::new(&home.rp, &home.origin).map_err(key_error)?);
        *current = Some(Configured {
            origin: home.origin.clone(),
            rp: home.rp.clone(),
            server: server.clone(),
        });
        Ok(server)
    }
}
#[derive(Template)]
#[template(path = "account.html")]
struct Page;

pub(super) fn routes(manager: Manager) -> Router {
    let public = Router::new()
        .route("/account/details", get(details))
        .route("/account/identity", get(identity))
        .route("/account/verify", post(verify));
    let personal = Router::new()
        .route("/account/profile", post(profile))
        .route("/account/sign-out", post(sign_out));
    let private = Router::new().route("/account/security", post(security));
    Router::new()
        .route(
            "/account",
            get(|| async {
                Page.render()
                    .map(Html)
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
            }),
        )
        .merge(sessions::protect(
            public,
            manager.clone(),
            Requirement::Dashboard,
        ))
        .merge(sessions::protect(
            personal,
            manager.clone(),
            Requirement::Account,
        ))
        .merge(sessions::protect(
            private,
            manager,
            Requirement::FreshAccount,
        ))
        .layer(DefaultBodyLimit::max(64 * 1024))
}
async fn owner(state: &State, session: &Session) -> Result<Account, Failure> {
    state
        .installation
        .database
        .find(user(session)?)
        .await
        .map_err(|_| BUSY)?
        .ok_or(DENIED)
}
async fn identity(
    Extension(channel): Extension<Channel>,
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
) -> Result<Json<Value>, Failure> {
    if session.account().is_none() {
        return Ok(Json(Value::Null));
    }
    let account = owner(&state, &session).await?;
    let elevated = state
        .sessions
        .authorize(&session, Requirement::Users, None, time()?)
        .is_ok();
    let mut words = account.display_name.as_str().split_whitespace();
    let initials: String = [words.next(), words.next_back()]
        .into_iter()
        .flatten()
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .take(2)
        .collect();
    Ok(Json(
        json!({"owner":account.id.url_segment(),"picture":state.installation.database.picture_revision(account.id).await.unwrap_or_default(),"initials": initials, "administrator": channel == Channel::LocalHttps && account.membership.role == Role::Administrator, "elevated": channel == Channel::LocalHttps && elevated}),
    ))
}

async fn details(
    Extension(channel): Extension<Channel>,
    Extension(state): Extension<Arc<State>>,
    Extension(home): Extension<Arc<Household>>,
    Extension(session): Extension<Session>,
) -> Result<Json<Value>, Failure> {
    let mut result = json!({"passwords":home.methods.passwords(),"passkeys":home.methods.passkeys(),"minimum":home.policy.minimum()});
    if session.account().is_none() {
        return Ok(Json(result));
    }
    let account = owner(&state, &session).await?;
    let db = &state.installation.database;
    let keys = db.list_passkeys(account.id).await.map_err(key_error)?;
    let devices = state
        .sessions
        .devices(&session, time()?)
        .await
        .map_err(|_| DENIED)?;
    let fresh = state
        .sessions
        .authorize(&session, Requirement::FreshAccount, None, time()?)
        .is_ok();
    let elevated = state
        .sessions
        .authorize(&session, Requirement::Users, None, time()?)
        .is_ok();
    result["calendars"] =
        json!(channel == Channel::LocalHttps && state.decorations && state.provider.available());
    result["user"] = json!({
        "elevated":channel == Channel::LocalHttps && elevated,
        "remoteAdministrator":channel != Channel::LocalHttps && account.membership.role == Role::Administrator,
        "owner":account.id.url_segment(),"picture":db.picture_revision(account.id).await.map_err(|_|BUSY)?,
        "username":account.username.as_str(),"display":account.display_name.as_str(),
        "administrator":channel == Channel::LocalHttps && account.membership.role==Role::Administrator,"fresh":fresh,
        "password":db.has_password(account.id).await.map_err(|_|BUSY)?,
        "suggestion":Label::suggest(&keys).as_str(),
        "keys":keys.iter().map(|k|json!({"id":URL_SAFE_NO_PAD.encode(&k.id),"label":k.label.as_str(),"created":k.created,"used":k.last_used})).collect::<Vec<_>>(),
        "devices":devices.iter().map(|device|json!({"id":device.id.to_string(),"current":Some(device.id)==session.device(),"created":device.created,"used":device.last_active})).collect::<Vec<_>>(),
    });
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
enum Proof {
    Password { username: String, password: String },
    Passkey { username: Option<String> },
    Assertion { ticket: String, response: Value },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Verification {
    purpose: String,
    proof: Proof,
}

async fn verify(
    Extension(channel): Extension<Channel>,
    Extension(state): Extension<Arc<State>>,
    Extension(home): Extension<Arc<Household>>,
    Extension(session): Extension<Session>,
    source: Option<Extension<PasswordSource>>,
    body: Result<Json<Verification>, JsonRejection>,
) -> Result<Response, Failure> {
    let Json(request) = body.map_err(|_| INVALID)?;
    let purpose = match (request.purpose.as_str(), session.account()) {
        ("login", None) => Authentication::SignIn,
        ("personal", Some(_)) => Authentication::Personal,
        ("administration", Some(_))
            if channel == Channel::LocalHttps
                && owner(&state, &session).await?.membership.role == Role::Administrator =>
        {
            Authentication::Administration
        }
        _ => return Err(DENIED),
    };
    let db = &*state.installation.database;
    let at = time()?;
    let id = match request.proof {
        Proof::Password { username, password } if home.methods.passwords() => {
            let Extension(PasswordSource(ip)) = source.ok_or(BUSY)?;
            let username = if purpose == Authentication::SignIn {
                Username::new(username).map_err(|_| DENIED)?
            } else {
                owner(&state, &session).await?.username
            };
            verification::authenticate(
                db,
                &state.installation.throttle,
                ip,
                username,
                &password,
                i64::try_from(at).map_err(|_| BUSY)?,
            )
            .await
            .map_err(|error| match error {
                verification::Error::Denied => DENIED,
                _ => BUSY,
            })?
        }
        Proof::Passkey { username } => {
            let server = state.passkeys.get(&home)?;
            let target = if let Some(id) = session.account() {
                Some(id)
            } else if let Some(name) = username {
                Some(
                    db.lookup(Username::new(name).map_err(|_| DENIED)?)
                        .await
                        .map_err(|_| BUSY)?
                        .ok_or(DENIED)?
                        .id,
                )
            } else {
                None
            };
            let challenge = match target {
                Some(id) => server.named(db, &session, purpose, id, at).await,
                None => server.discover(&session, at),
            }
            .map_err(key_error)?;
            return Ok(Json(challenge).into_response());
        }
        Proof::Assertion { ticket, response } => state
            .passkeys
            .get(&home)?
            .authenticate(db, &session, purpose, &ticket, response, at)
            .await
            .map_err(key_error)?,
        _ => return Err(DENIED),
    };
    let issued = match purpose {
        Authentication::SignIn => state.sessions.login(id, time()?).await,
        Authentication::Administration if session.account() == Some(id) => {
            state
                .sessions
                .transition(&session, Transition::Elevate, time()?)
                .await
        }
        Authentication::Personal if session.account() == Some(id) => {
            state
                .sessions
                .transition(&session, Transition::PersonalReauthentication, time()?)
                .await
        }
        _ => return Err(DENIED),
    }
    .map_err(|_| DENIED)?;
    Ok((
        sessions::authenticated_cookie(Some(&issued.cookie)),
        Json(json!({"csrf":issued.csrf,"document":issued.document})),
    )
        .into_response())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    display: String,
}
async fn profile(
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
    body: Result<Json<Profile>, JsonRejection>,
) -> Result<StatusCode, Failure> {
    let Json(data) = body.map_err(|_| INVALID)?;
    let name = DisplayName::new(data.display).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            "Use 1–80 characters for your display name.",
        )
    })?;
    state
        .installation
        .database
        .change(user(&session)?, Change::SetDisplayName(name))
        .await
        .map_err(|_| BUSY)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn sign_out(
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
) -> Result<Response, Failure> {
    state
        .sessions
        .revoke(&session, Revoke::Current, time()?)
        .await
        .map_err(|_| DENIED)?;
    Ok((sessions::authenticated_cookie(None), StatusCode::NO_CONTENT).into_response())
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Security {
    Password {
        password: String,
    },
    Register,
    Finish {
        ticket: String,
        response: Value,
        label: String,
    },
    Rename {
        id: String,
        label: String,
    },
    Remove {
        id: String,
    },
    Revoke {
        device: String,
    },
    Everywhere,
}
async fn security(
    Extension(state): Extension<Arc<State>>,
    Extension(home): Extension<Arc<Household>>,
    Extension(session): Extension<Session>,
    Extension(browser): Extension<Arc<sessions::Browser>>,
    body: Result<Json<Security>, JsonRejection>,
) -> Result<Response, Failure> {
    let Json(action) = body.map_err(|_| INVALID)?;
    let id = user(&session)?;
    let db = &state.installation.database;
    let at = time()?;
    match action {
        Security::Password { password } if home.methods.passwords() => {
            let verifier = passwords::prepare(
                home.policy,
                Password::parse(&password).map_err(invalid_password)?,
            )
            .await
            .map_err(|e| match e {
                passwords::Error::Policy(v) => invalid_password(v),
                _ => BUSY,
            })?;
            browser
                .recheck(&state.sessions, Requirement::FreshAccount)
                .await
                .map_err(|_| DENIED)?;
            db.set_password(id, verifier).await.map_err(|_| BUSY)?;
        }
        Security::Register => {
            let account = owner(&state, &session).await?;
            let subject = Subject {
                owner: id,
                username: &account.username,
                display: &account.display_name,
            };
            let keys = db.credentials(id).await.map_err(key_error)?;
            let challenge = state
                .passkeys
                .get(&home)?
                .enroll(&session, Enrollment::Add, subject, &keys, at)
                .map_err(key_error)?;
            return Ok(Json(challenge).into_response());
        }
        Security::Finish {
            ticket,
            response,
            label,
        } => {
            let key = state
                .passkeys
                .get(&home)?
                .registered(&session, Enrollment::Add, &ticket, response, at)
                .map_err(key_error)?;
            if key.owner() != id {
                return Err(DENIED);
            }
            db.add_passkey(
                key,
                Label::new(&label).map_err(key_error)?,
                i64::try_from(at).map_err(|_| BUSY)?,
            )
            .await
            .map_err(key_error)?;
        }
        Security::Rename { id: key, label } => db
            .rename_passkey(
                id,
                URL_SAFE_NO_PAD.decode(key).map_err(|_| INVALID)?,
                Label::new(&label).map_err(key_error)?,
            )
            .await
            .map_err(key_error)?,
        Security::Remove { id: key } => db
            .remove_passkey(
                id,
                URL_SAFE_NO_PAD.decode(key).map_err(|_| INVALID)?,
                home.methods,
            )
            .await
            .map_err(key_error)?,
        Security::Revoke { device } => {
            let device = Uuid::parse_str(&device).map_err(|_| INVALID)?;
            if Some(device) == session.device() {
                return Err(INVALID);
            }
            state
                .sessions
                .revoke(&session, Revoke::Device(device), at)
                .await
                .map_err(|_| DENIED)?;
        }
        Security::Everywhere => {
            state
                .sessions
                .revoke(&session, Revoke::Everywhere, at)
                .await
                .map_err(|_| DENIED)?;
            return Ok(
                (sessions::authenticated_cookie(None), StatusCode::NO_CONTENT).into_response(),
            );
        }
        _ => return Err(DENIED),
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}
