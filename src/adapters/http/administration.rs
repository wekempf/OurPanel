use super::{
    sessions::{self, Manager, now},
    setup::State,
};
use crate::{
    adapters::passkeys::Ceremonies,
    application::{
        accounts::{self, Accounts, Change},
        administration::{Administration, Error, Invitation, Issue, Rules},
        panels::{self, Panels},
        passkeys::Methods,
        sessions::{Session, Token, Transition},
        setup::Household,
    },
    identity::{AccountId, Action, DisplayName, Role, State as Status, Username},
    password::Policy,
    session::{ElevationPolicy, Requirement},
};
use axum::{
    Json, Router,
    extract::{Extension, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use qrcode::{QrCode, render::svg};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

type Failure = (StatusCode, &'static str);
const INVALID: Failure = (
    StatusCode::BAD_REQUEST,
    "Check your selection and try again.",
);
const BUSY: Failure = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Administration is temporarily unavailable.",
);
const LOCKOUT: Failure = (
    StatusCode::CONFLICT,
    "Keep an active administrator and an allowed sign-in method for every active account.",
);
const DUPLICATE: Failure = (StatusCode::CONFLICT, "That username is already taken.");
fn failure(error: Error) -> Failure {
    match error {
        Error::Lockout => LOCKOUT,
        Error::Duplicate => DUPLICATE,
        Error::Unavailable => BUSY,
        _ => INVALID,
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    View,
    Exit,
    Designate {
        name: String,
    },
    RevokePanel {
        id: String,
    },
    Invite {
        username: String,
        display: String,
        administrator: bool,
        confirmed: bool,
    },
    Member {
        id: String,
        operation: String,
        confirmed: bool,
        name: Option<String>,
    },
    Policy {
        methods: String,
        minutes: u8,
        rp: String,
        minimum: u8,
        uppercase: bool,
        lowercase: bool,
        digit: bool,
        special: bool,
        common: bool,
    },
}

pub(super) fn routes(manager: Manager) -> Router {
    let router = Router::new().route("/account/administration", post(manage));
    sessions::protect(router, manager, Requirement::Users)
}
fn link(home: &Household, token: Token) -> Result<Response, Failure> {
    let url = format!("{}/enroll#{}", home.origin, token.encode());
    let image = QrCode::new(url.as_bytes())
        .map_err(|_| BUSY)?
        .render::<svg::Color>()
        .quiet_zone(true)
        .build();
    Ok(Json(json!({"link":url,"qr":STANDARD.encode(image)})).into_response())
}
async fn view(
    state: &State,
    home: &Household,
    session: &Session,
    current: Option<uuid::Uuid>,
) -> Result<Response, Failure> {
    let panels: Vec<_> = state
        .installation
        .database
        .panels()
        .await
        .map_err(|_| BUSY)?
        .into_iter()
        .map(|panel| {
            json!({
                "id": panel.id.to_string(), "name": panel.name.as_ref().map(DisplayName::as_str),
                "current": Some(panel.id) == current, "registered": panel.registered
            })
        })
        .collect();
    let members = state
        .installation
        .database
        .members()
        .await
        .map_err(failure)?;
    let people:Vec<Value>=members.iter().map(|account|{
        let membership=account.membership;
        let status=match membership.state{Status::Active=>"active",Status::Disabled=>"disabled",Status::Invited=>"invited"};
        json!({"id":account.id.url_segment(),"self":Some(account.id)==session.account(),"username":account.username.as_str(),"display":account.display_name.as_str(),"administrator":membership.role==Role::Administrator,"status":status})
    }).collect();
    let methods = match home.methods {
        Methods::Passkeys => "passkeys",
        Methods::Passwords => "passwords",
        Methods::Both => "both",
    };
    let policy = home.policy;
    Ok(Json(json!({"people":people,"panels":panels,"rules":{"methods":methods,"rp":home.rp,"minutes":home.elevation.value(),"minimum":policy.minimum(),"uppercase":policy.uppercase,"lowercase":policy.lowercase,"digit":policy.digit,"special":policy.special,"common":policy.reject_common}})).into_response())
}
async fn manage(
    Extension(state): Extension<Arc<State>>,
    Extension(home): Extension<Arc<Household>>,
    Extension(session): Extension<Session>,
    Extension(channel): Extension<sessions::Channel>,
    headers: HeaderMap,
    body: Result<Json<Request>, JsonRejection>,
) -> Result<Response, Failure> {
    let Json(request) = body.map_err(|_| INVALID)?;
    let at = now().map_err(|_| BUSY)?;
    let timestamp = i64::try_from(at).map_err(|_| BUSY)?;
    let db = &state.installation.database;
    let token = sessions::supplied_panel(&headers).map_err(|_| INVALID)?;
    let current = match &token {
        Some(token) => db.panel(token).await.map_err(|_| BUSY)?,
        None => None,
    };
    match request {
        Request::View => return view(&state, &home, &session, current).await,
        Request::Designate { name } => {
            if channel != sessions::Channel::LocalHttps {
                return Err(INVALID);
            }
            let name = if name.trim().is_empty() {
                None
            } else {
                Some(DisplayName::new(name.trim().into()).map_err(|_| INVALID)?)
            };
            let issued = db
                .designate(token.as_ref(), name, timestamp)
                .await
                .map_err(|err| match err {
                    panels::Error::AlreadyRegistered => (
                        StatusCode::CONFLICT,
                        "This browser is already a household panel.",
                    ),
                    panels::Error::Unavailable => BUSY,
                })?;
            return Ok((
                sessions::panel_cookie(Some(&issued)),
                StatusCode::NO_CONTENT,
            )
                .into_response());
        }
        Request::RevokePanel { id } => {
            let id = uuid::Uuid::parse_str(&id).map_err(|_| INVALID)?;
            db.revoke_panel(id).await.map_err(|_| BUSY)?;
            if current == Some(id) {
                return Ok((sessions::panel_cookie(None), StatusCode::NO_CONTENT).into_response());
            }
        }
        Request::Exit => {
            state.provider.discard(session.binding());
            let issued = state
                .sessions
                .transition(&session, Transition::Exit, at)
                .await
                .map_err(|_| BUSY)?;
            return Ok((
                sessions::authenticated_cookie(Some(&issued.cookie)),
                Json(json!({"csrf":issued.csrf})),
            )
                .into_response());
        }
        Request::Invite {
            username,
            display,
            administrator,
            confirmed,
        } => {
            if administrator && !confirmed {
                return Err(INVALID);
            }
            let invite = Invitation {
                username: Username::new(username).map_err(|_| INVALID)?,
                display: DisplayName::new(display).map_err(|_| INVALID)?,
                role: if administrator {
                    Role::Administrator
                } else {
                    Role::Member
                },
            };
            return link(
                &home,
                db.issue(Issue::Invite(invite), timestamp)
                    .await
                    .map_err(failure)?,
            );
        }
        Request::Member {
            id,
            operation,
            confirmed,
            name,
        } => {
            let target = AccountId::from_url_segment(&id).ok_or(INVALID)?;
            let change = match operation.as_str() {
                "rename" => {
                    Change::Rename(Username::new(name.ok_or(INVALID)?).map_err(|_| INVALID)?)
                }
                "promote" if confirmed => Change::Lifecycle(Action::SetRole(Role::Administrator)),
                "demote" if confirmed => Change::Lifecycle(Action::SetRole(Role::Member)),
                "disable" if confirmed => Change::Lifecycle(Action::Disable),
                "enable" => Change::Lifecycle(Action::Reactivate),
                "delete" if confirmed => {
                    if !session.recently_elevated(at) {
                        return Err((
                            StatusCode::FORBIDDEN,
                            "Confirm administrator access again before deleting an account.",
                        ));
                    }
                    Change::Lifecycle(Action::Delete)
                }
                "reset" if confirmed && Some(target) != session.account() => {
                    return link(
                        &home,
                        db.issue(Issue::Reset(target), timestamp)
                            .await
                            .map_err(failure)?,
                    );
                }
                "replace" => {
                    return link(
                        &home,
                        db.issue(Issue::Replace(target), timestamp)
                            .await
                            .map_err(failure)?,
                    );
                }
                "revoke" => {
                    db.cancel(target).await.map_err(failure)?;
                    return Ok(StatusCode::NO_CONTENT.into_response());
                }
                _ => return Err(INVALID),
            };
            db.change(target, change)
                .await
                .map_err(|error| match error {
                    accounts::Error::UsernameTaken => DUPLICATE,
                    accounts::Error::Rejected(_) => LOCKOUT,
                    accounts::Error::Storage(_) => BUSY,
                    _ => INVALID,
                })?;
        }
        Request::Policy {
            methods,
            minutes,
            rp,
            minimum,
            uppercase,
            lowercase,
            digit,
            special,
            common,
        } => {
            let methods = match methods.as_str() {
                "passwords" => Methods::Passwords,
                "passkeys" => Methods::Passkeys,
                "both" => Methods::Both,
                _ => return Err(INVALID),
            };
            // Preserve the enrolled RP even when passkeys are temporarily disabled.
            let rp = if home.rp.is_empty() && methods.passkeys() {
                rp.to_ascii_lowercase()
            } else {
                home.rp.clone()
            };
            if methods.passkeys() {
                Ceremonies::new(&rp, &home.origin)
                    .map_err(|_| (StatusCode::BAD_REQUEST, "Use a compatible passkey domain."))?;
            }
            let elevation = ElevationPolicy::minutes(minutes).ok_or(INVALID)?;
            let mut policy = Policy::default()
                .with_minimum(minimum)
                .map_err(|_| INVALID)?;
            policy.uppercase = uppercase;
            policy.lowercase = lowercase;
            policy.digit = digit;
            policy.special = special;
            policy.reject_common = common;
            db.policy(Rules {
                methods,
                policy,
                elevation,
                rp,
            })
            .await
            .map_err(failure)?;
        }
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}
