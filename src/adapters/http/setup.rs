use super::{
    Index, Page, asset,
    sessions::{self, Channel},
    themes,
};
use crate::{
    adapters::{
        bootstrap::origin::Origin,
        installation::Installation,
        passkeys::{Ceremonies, Enrollment, Subject},
        passwords,
    },
    application::{
        passkeys::{Label, Methods},
        release::{ApplicationShell, Release, ReleaseDecisions},
        sessions::{Key, Session, Sessions, Token},
        setup::{Credential, Error, FirstAdmin, Household, Setup},
    },
    identity::{AccountId, DisplayName, Username},
    password::{Password, Policy, Violation},
    session::{ElevationPolicy, Requirement},
    telemetry::Telemetry,
};
use askama::Template;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Extension, Request, rejection::JsonRejection},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use uuid::Uuid;

type Failure = (StatusCode, &'static str);
const INVALID: Failure = (
    StatusCode::BAD_REQUEST,
    "Check the setup details and try again.",
);
const CLOSED: Failure = (
    StatusCode::CONFLICT,
    "Setup has already finished. Open Today.",
);
const EXPIRED: Failure = (StatusCode::GONE, "Setup timed out. Reload to start again.");
const BUSY: Failure = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Setup is unavailable. Try again shortly.",
);
const PASSKEY: Failure = (
    StatusCode::BAD_REQUEST,
    "The passkey could not be verified. Try again or use another available method.",
);

#[cfg(test)]
mod tests;

#[derive(Template)]
#[template(path = "setup.html")]
struct Wizard {
    code: bool,
    local_ca: bool,
}

struct Registration {
    admin: FirstAdmin,
    server: Ceremonies,
    label: Label,
}
struct Attempt {
    started: u64,
    origin: String,
    registration: Option<Registration>,
}
impl Attempt {
    fn live(&self, now: u64) -> bool {
        now >= self.started && now - self.started < 900
    }
}
pub(super) struct State {
    pub(super) decorations: bool,
    photos: &'static [super::photos::Photo],
    pub(super) provider: Arc<crate::application::provider::Provider>,
    pub(super) installation: Arc<Installation>,
    pub(super) telemetry: Telemetry,
    pub(super) sessions: Arc<Sessions<crate::adapters::sqlite::Database>>,
    pub(super) passkeys: super::account::RelyingParty,
    attempts: Mutex<HashMap<Key, Attempt>>,
    finalize: tokio::sync::Mutex<()>,
    asset_origin: std::sync::OnceLock<String>,
}

pub async fn installed(
    installation: Arc<Installation>,
    shell: Release<ApplicationShell>,
    telemetry: Telemetry,
) -> Router {
    let provider = calendar_provider(&installation, telemetry.clone()).await;
    installed_with_provider(
        installation,
        ReleaseDecisions {
            application_shell: shell,
            weather: Release::Disabled,
            tasks: Release::Disabled,
            decorations: Release::Disabled,
            sleep: Release::Disabled,
            remote: Release::Disabled,
        },
        telemetry,
        provider,
        None,
    )
    .await
    .lan
}

pub async fn calendar_provider(
    installation: &Installation,
    telemetry: Telemetry,
) -> Arc<crate::application::provider::Provider> {
    let cloud =
        crate::application::provider::client(telemetry.clone(), reqwest::Client::builder()).ok();
    Arc::new(
        crate::application::provider::Provider::new(
            installation.database.clone(),
            installation.openbao.as_ref(),
            cloud,
            telemetry.clone(),
        )
        .await,
    )
}

pub async fn installed_with_provider(
    installation: Arc<Installation>,
    decisions: ReleaseDecisions,
    telemetry: Telemetry,
    provider: Arc<crate::application::provider::Provider>,
    weather: Option<Arc<crate::adapters::weather::Forecast>>,
) -> super::Sites {
    let health = super::router(Release::Disabled, telemetry.clone());
    if matches!(decisions.application_shell, Release::Disabled) {
        return health.into();
    }
    let manager = Arc::new(Sessions::new(
        installation.database.clone(),
        ElevationPolicy::default(),
    ));
    let state = Arc::new(State {
        decorations: matches!(decisions.decorations, Release::Enabled(_)),
        photos: match decisions.sleep {
            Release::Enabled(_) => super::photos::STOCK,
            Release::Disabled => &[],
        },
        provider,
        installation,
        telemetry,
        sessions: manager.clone(),
        attempts: Mutex::default(),
        finalize: tokio::sync::Mutex::default(),
        asset_origin: std::sync::OnceLock::new(),
        passkeys: Default::default(),
    });
    let actions = Router::new()
        .route("/calendar/refresh", post(feed))
        .route("/setup/start", post(start))
        .route("/setup/claim", post(claim))
        .layer(DefaultBodyLimit::max(64 * 1024));
    let actions = sessions::protect(actions, manager.clone(), Requirement::Dashboard);
    let themes = match std::env::current_exe() {
        Ok(path) => themes::Themes::load(path.with_file_name("themes")).await,
        Err(_) => themes::Themes::default(),
    };
    let weather = weather.filter(|_| matches!(decisions.weather, Release::Enabled(_)));
    let enabled = weather.is_some();
    let mut app = Router::new();
    if !state.photos.is_empty() {
        app = app
            .route("/photos/{name}", get(super::photos::asset))
            .merge(super::album::routes(manager.clone()));
    }
    if state.decorations {
        app = app
            .merge(super::events::routes(manager.clone(), themes.clone()))
            .merge(super::decorations::routes(manager.clone(), themes.clone()))
            .route("/calendar/appearance", get(feed));
    }
    if let Some(source) = weather {
        app = app.route("/weather", get(move || async move { Json(source.view()) }));
    }
    let tasks = matches!(decisions.tasks, Release::Enabled(_));
    if tasks {
        app = app
            .route("/tasks", dashboard(Page::Tasks, enabled, tasks))
            .merge(super::tasks::routes(manager.clone()));
    }
    let app = app
        .route("/", dashboard(Page::Today, enabled, tasks))
        .route("/settings", dashboard(Page::Settings, enabled, tasks))
        .route("/calendar/events", get(feed))
        .merge(themes::routes(themes))
        .route("/assets/{name}", get(asset))
        .merge(super::account::routes(manager.clone()))
        .merge(super::picture::routes(manager.clone()))
        .merge(sessions::routes(manager.clone()));
    let remote = match decisions.remote {
        Release::Disabled => None,
        Release::Enabled(_) => {
            let refresh = Router::new().route("/calendar/refresh", post(feed));
            let remote = app
                .clone()
                .merge(sessions::protect(
                    refresh,
                    manager.clone(),
                    Requirement::Account,
                ))
                .layer(middleware::from_fn(super::remote::gate))
                .layer(middleware::from_fn(boundary))
                .layer(Extension(state.clone()));
            Some(
                health
                    .clone()
                    .merge(remote)
                    .fallback(super::remote::missing),
            )
        }
    };
    let lan = app
        .route("/whiteboard", dashboard(Page::Whiteboard, enabled, tasks))
        .route("/panel", get(panel))
        .route("/setup", get(wizard))
        .route("/setup/ca.crt", get(certificate))
        .merge(actions)
        .merge(super::administration::routes(manager.clone()))
        .merge(super::connection::routes(manager.clone()))
        .merge(super::enrollment::routes(manager))
        .layer(middleware::from_fn(boundary))
        .layer(Extension(state));
    super::Sites {
        lan: health.merge(lan),
        remote,
    }
}
#[derive(Deserialize)]
struct Range {
    start: String,
    end: String,
    zone: String,
}

async fn feed(
    Extension(state): Extension<Arc<State>>,
    method: axum::http::Method,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
    axum::extract::Query(range): axum::extract::Query<Range>,
) -> Result<Response, StatusCode> {
    if !headers.contains_key("x-ourpanel-calendar") {
        return Err(StatusCode::FORBIDDEN);
    }
    let key = crate::application::feed::Period::parse(&range.start, &range.end, range.zone)
        .ok_or(StatusCode::BAD_REQUEST)?;
    let view = state
        .provider
        .view(key.clone(), method == axum::http::Method::POST)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let headers = [(header::CACHE_CONTROL, "private, no-store")];
    let view = if state.decorations {
        super::decorations::render(&state, key, view).await?
    } else {
        view
    };
    if uri.path() == "/calendar/appearance" {
        return Ok((headers, Json(view.days)).into_response());
    }
    Ok((headers, Json(view)).into_response())
}

pub(super) async fn designation(
    state: &State,
    headers: &axum::http::HeaderMap,
) -> Result<Option<Token>, StatusCode> {
    use crate::application::panels::Panels;
    let Some(token) = sessions::supplied_panel(headers)? else {
        return Ok(None);
    };
    let registered = state
        .installation
        .database
        .panel(&token)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .is_some();
    Ok(registered.then_some(token))
}

async fn panel(
    Extension(state): Extension<Arc<State>>,
    headers: axum::http::HeaderMap,
) -> Result<Response, StatusCode> {
    let token = designation(&state, &headers).await?;
    Ok(match token.as_ref() {
        Some(token) => (sessions::panel_cookie(Some(token)), Json(true)).into_response(),
        None => Json(false).into_response(),
    })
}

fn dashboard(page: Page, weather: bool, tasks: bool) -> axum::routing::MethodRouter {
    get(
        move |Extension(state): Extension<Arc<State>>,
              Extension(channel): Extension<Channel>,
              headers: axum::http::HeaderMap| async move {
            let token = if channel == Channel::LocalHttps {
                designation(&state, &headers).await?
            } else {
                None
            };
            if page == Page::Whiteboard && token.is_none() {
                return Err(StatusCode::NOT_FOUND);
            }
            let html = Index {
                page,
                installed: true,
                remote: channel == Channel::RemoteHttps,
                weather,
                tasks,
                panel: token.is_some(),
                decorations: state.decorations,
                photos: state.photos,
            }
            .render()
            .map(Html)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(match token.as_ref() {
                Some(token) => (sessions::panel_cookie(Some(token)), html).into_response(),
                None => html.into_response(),
            })
        },
    )
}

async fn boundary(
    Extension(state): Extension<Arc<State>>,
    Extension(channel): Extension<Channel>,
    Extension(origin): Extension<Origin>,
    mut request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if !matches!(channel, Channel::LocalHttps | Channel::RemoteHttps) {
        return Err(StatusCode::FORBIDDEN);
    }
    let uri = request.uri().clone();
    let path = uri.path();
    if channel == Channel::RemoteHttps
        && request
            .extensions()
            .get::<axum::extract::MatchedPath>()
            .is_none()
    {
        return Err(StatusCode::NOT_FOUND);
    }
    // Public dashboard reads that need only the immutable installed origin must
    // not compete with sessions and the feed for a second household lookup.
    let origin_only = request.method() == axum::http::Method::GET
        && (path.starts_with("/assets/")
            || path.starts_with("/themes/")
            || path.starts_with("/photos/")
            || path.starts_with("/album/")
            || path == "/album"
            || matches!(
                path,
                "/themes"
                    | "/settings/themes"
                    | "/weather"
                    | "/calendar/window"
                    | "/calendar/events"
                    | "/calendar/appearance"
            ));
    let cached = state.asset_origin.get().filter(|_| origin_only);
    let home = if cached.is_none() {
        state
            .installation
            .database
            .household()
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
    } else {
        None
    };
    if let Some(expected) = cached {
        if expected != &origin.https() {
            return Err(StatusCode::FORBIDDEN);
        }
    } else if let Some(settings) = home {
        if settings.origin != origin.https() {
            return Err(StatusCode::FORBIDDEN);
        }
        state.asset_origin.get_or_init(|| settings.origin.clone());
        request.extensions_mut().insert(Arc::new(settings));
        if path == "/setup" {
            return Ok(Redirect::to("/").into_response());
        }
        if path.starts_with("/setup/") {
            return Ok(CLOSED.into_response());
        }
    } else if channel == Channel::RemoteHttps {
        return Err(StatusCode::NOT_FOUND);
    } else if path == "/" {
        return Ok(Redirect::to("/setup").into_response());
    } else if !matches!(
        path,
        "/setup"
            | "/setup/start"
            | "/setup/claim"
            | "/setup/ca.crt"
            | "/session/csrf"
            | "/assets/ourpanel.webmanifest"
            | "/assets/favicon.png"
            | "/assets/apple-touch-icon.png"
            | "/assets/ourpanel-192.png"
            | "/assets/ourpanel-512.png"
            | "/assets/ourpanel-maskable.png"
            | "/assets/setup.js"
            | "/assets/security.css"
            | "/assets/inter-latin-wght-normal.woff2"
    ) {
        return Err(StatusCode::NOT_FOUND);
    }
    let stock_photo = path.starts_with("/photos/");
    let secure =
        path.starts_with("/setup") || path.starts_with("/account") || path.starts_with("/enroll");
    let mut response = tokio::time::timeout(Duration::from_secs(30), next.run(request))
        .await
        .map_err(|_| StatusCode::REQUEST_TIMEOUT)?;
    if secure {
        response.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(concat!(
                "default-src 'self'; img-src 'self' data:; base-uri 'none'; frame-ancestors 'none'; ",
                "form-action 'self'; object-src 'none'"
            )),
        );
        response.headers_mut().insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
    }
    if channel == Channel::RemoteHttps {
        response
            .headers_mut()
            .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        response.headers_mut().insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
    }
    if channel == Channel::RemoteHttps || !stock_photo || !response.status().is_success() {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    Ok(response)
}
async fn wizard(Extension(state): Extension<Arc<State>>) -> Result<Html<String>, StatusCode> {
    Wizard {
        code: state.installation.setup_code.is_some(),
        local_ca: state.installation.local_ca.is_some(),
    }
    .render()
    .map(Html)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
async fn certificate(Extension(state): Extension<Arc<State>>) -> Result<Response, StatusCode> {
    let ca = state
        .installation
        .local_ca
        .as_ref()
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pkix-cert"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=ourpanel-ca.crt",
            ),
        ],
        ca.der.clone(),
    )
        .into_response())
}
async fn start(
    Extension(state): Extension<Arc<State>>,
    Extension(origin): Extension<Origin>,
    Extension(session): Extension<Session>,
) -> Result<StatusCode, Failure> {
    let now = sessions::now().map_err(|_| BUSY)?;
    let mut attempts = state.attempts.lock().map_err(|_| BUSY)?;
    attempts.retain(|_, attempt| attempt.live(now));
    if attempts.len() >= 1024 && !attempts.contains_key(&session.binding()) {
        return Err(BUSY);
    }
    attempts.insert(
        session.binding(),
        Attempt {
            started: now,
            origin: origin.https(),
            registration: None,
        },
    );
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Details {
    username: String,
    display: String,
    rp: String,
    methods: String,
    minimum: u8,
    uppercase: bool,
    lowercase: bool,
    digit: bool,
    special: bool,
    common: bool,
    code: String,
}
impl Details {
    fn validate(self, state: &State, origin: String) -> Result<FirstAdmin, Failure> {
        if state
            .installation
            .setup_code
            .as_ref()
            .is_some_and(|code| !code.accepts(&self.code))
        {
            return Err((StatusCode::FORBIDDEN, "Check the setup code and try again."));
        }
        let methods = match self.methods.as_str() {
            "both" => Methods::Both,
            "passwords" => Methods::Passwords,
            "passkeys" => Methods::Passkeys,
            _ => return Err(INVALID),
        };
        let mut policy = Policy::default()
            .with_minimum(self.minimum)
            .map_err(|_| INVALID)?;
        policy.uppercase = self.uppercase;
        policy.lowercase = self.lowercase;
        policy.digit = self.digit;
        policy.special = self.special;
        policy.reject_common = self.common;
        let rp = if methods.passkeys() {
            self.rp.to_ascii_lowercase()
        } else {
            String::new()
        };
        if methods.passkeys() && Ceremonies::new(&rp, &origin).is_err() {
            return Err((
                StatusCode::BAD_REQUEST,
                "Choose a passkey domain matching this HTTPS address.",
            ));
        }
        Ok(FirstAdmin {
            username: Username::new(self.username).map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "Use 1–32 letters, numbers, dots, underscores or hyphens for your username.",
                )
            })?,
            display: DisplayName::new(self.display).map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "Enter a display name of up to 80 characters.",
                )
            })?,
            household: Household {
                origin,
                rp,
                methods,
                policy,
                elevation: ElevationPolicy::default(),
            },
        })
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Password { details: Details, password: String },
    Passkey { details: Details, label: String },
    Finish { ticket: String, response: Value },
}
pub(super) fn invalid_password(violation: Violation) -> Failure {
    (
        StatusCode::BAD_REQUEST,
        match violation {
            Violation::Length => "Check the password length. Use at most 128 characters.",
            Violation::Uppercase => "Add an uppercase letter.",
            Violation::Lowercase => "Add a lowercase letter.",
            Violation::Digit => "Add a number.",
            Violation::Special => "Add punctuation or a symbol.",
            Violation::Common => "This password is too common. Choose another.",
        },
    )
}
async fn claim(
    Extension(state): Extension<Arc<State>>,
    Extension(origin): Extension<Origin>,
    Extension(session): Extension<Session>,
    input: Result<Json<Action>, JsonRejection>,
) -> Result<Response, Failure> {
    let now = sessions::now().map_err(|_| BUSY)?;
    let origin = origin.https();
    let Json(action) = input.map_err(|_| INVALID)?;
    let registration = {
        let mut attempts = state.attempts.lock().map_err(|_| BUSY)?;
        let attempt = attempts.get_mut(&session.binding()).ok_or(EXPIRED)?;
        if attempt.origin != origin || !attempt.live(now) {
            return Err(EXPIRED);
        }
        attempt.registration.take()
    };
    let fresh = || AccountId::from_bytes(Uuid::new_v4().into_bytes()).ok_or(BUSY);
    let (admin, credential) = match action {
        Action::Password { details, password } => {
            let admin = details.validate(&state, origin)?;
            if !admin.household.methods.passwords() {
                return Err(INVALID);
            }
            let password = Password::parse(&password).map_err(invalid_password)?;
            let verifier = passwords::prepare(admin.household.policy, password)
                .await
                .map_err(|error| match error {
                    passwords::Error::Policy(v) => invalid_password(v),
                    _ => BUSY,
                })?;
            (admin, Credential::Password(fresh()?, verifier))
        }
        Action::Passkey { details, label } => {
            let admin = details.validate(&state, origin)?;
            if !admin.household.methods.passkeys() {
                return Err(INVALID);
            }
            let label = Label::new(&label).map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "Name this passkey using 1–80 characters.",
                )
            })?;
            let server = Ceremonies::new(&admin.household.rp, &admin.household.origin)
                .map_err(|_| PASSKEY)?;
            let subject = Subject {
                owner: fresh()?,
                username: &admin.username,
                display: &admin.display,
            };
            let challenge = server
                .enroll(&session, Enrollment::Setup, subject, &[], now)
                .map_err(|_| PASSKEY)?;
            let mut attempts = state.attempts.lock().map_err(|_| BUSY)?;
            let attempt = attempts.get_mut(&session.binding()).ok_or(EXPIRED)?;
            attempt.registration = Some(Registration {
                admin,
                server,
                label,
            });
            return Ok(Json(challenge).into_response());
        }
        Action::Finish { ticket, response } => {
            let Registration {
                admin,
                server,
                label,
            } = registration.ok_or(EXPIRED)?;
            let registered = server
                .registered(&session, Enrollment::Setup, &ticket, response, now)
                .map_err(|_| PASSKEY)?;
            (admin, Credential::Passkey(registered, label))
        }
    };
    // SQLite rejects concurrent writer admission. Let the winner finish both
    // writes (claim and login) before another claim checks the durable marker.
    let _finalizing = state.finalize.lock().await;
    let id = state
        .installation
        .database
        .claim(admin, credential, i64::try_from(now).map_err(|_| BUSY)?)
        .await
        .map_err(|e| match e {
            Error::Closed => CLOSED,
            _ => BUSY,
        })?;
    if let Ok(mut attempts) = state.attempts.lock() {
        attempts.clear()
    }
    let issued = state.sessions.login(id, now).await.map_err(|_| CLOSED)?;
    Ok((
        sessions::authenticated_cookie(Some(&issued.cookie)),
        Json(json!({"complete":true})),
    )
        .into_response())
}
