use super::{
    decorations,
    sessions::{self, Browser, Manager},
    setup::{State, designation},
    themes::Themes,
};
use crate::{
    adapters::{
        caldav::{Access, Credentials, ICloud, WriteResult},
        ical::{
            self,
            edit::{Document, Draft, Problem, fingerprint},
        },
        sqlite::{
            art,
            events::{Owner, Resource, Saved},
        },
    },
    application::{
        connection::{Connections, Secrets, Selection},
        feed::Period,
        sessions::Session,
    },
    calendar::Window,
    decorations::Art,
    session::Requirement,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Extension, Query, rejection::JsonRejection},
    http::{HeaderMap, Method, StatusCode},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::Semaphore;
use uuid::Uuid;

pub(super) fn routes(manager: Manager, themes: Themes) -> Router {
    let app = Router::new()
        .route("/calendar/window", get(window).post(window))
        .route("/calendar/edit", post(change))
        .route("/calendar/sources", post(sources))
        .layer(DefaultBodyLimit::max(24576))
        .layer(Extension(themes));
    let personal = Router::new()
        .route("/account/calendars", post(manage_personal))
        .layer(DefaultBodyLimit::max(8192));
    sessions::protect(app, manager.clone(), Requirement::Dashboard).merge(sessions::protect(
        personal,
        manager,
        Requirement::FreshAccount,
    ))
}
type Failure = (StatusCode, &'static str);
type Reply = Result<Json<Value>, Failure>;
const BUSY: Failure = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Calendar unavailable. Keep your draft and try again.",
);
const INVALID: Failure = (
    StatusCode::UNPROCESSABLE_ENTITY,
    "Check the title, dates, time zone and repeat rule. Use an unambiguous local time and a later end.",
);
const DENIED: Failure = (
    StatusCode::FORBIDDEN,
    "You cannot change this calendar. Check sign-in and calendar permissions.",
);
const CONFLICT: Failure = (
    StatusCode::CONFLICT,
    "The event or calendar changed. Refresh and reopen it before saving.",
);
const UNKNOWN: Failure = (
    StatusCode::BAD_GATEWAY,
    "Save not confirmed. Check the calendar before making any further changes.",
);
static EDITORS: Semaphore = Semaphore::const_new(2);
fn problem(e: Problem) -> Failure {
    match e {
        Problem::Unsupported => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Edit this invitation or unsupported event in its original calendar.",
        ),
        Problem::Exceptions => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Changing the start or repeat pattern would detach exceptions. Keep the schedule or edit the original calendar.",
        ),
        Problem::Invalid => INVALID,
        Problem::Missing => CONFLICT,
    }
}
fn saved(result: Saved) -> Reply {
    match result {
        Saved::Ok => Ok(Json(json!({"saved":true}))),
        Saved::Denied => Err(DENIED),
        Saved::Conflict => Err(CONFLICT),
        Saved::Full => Err((
            StatusCode::CONFLICT,
            "The installation has reached its local calendar or event limit.",
        )),
    }
}
#[derive(Deserialize)]
struct Range {
    start: String,
    end: String,
    zone: String,
}
impl Range {
    fn period(&self) -> Result<Period, Failure> {
        Period::parse(&self.start, &self.end, self.zone.clone()).ok_or(INVALID)
    }
}
async fn panel(state: &State, headers: &HeaderMap) -> Result<bool, Failure> {
    Ok(designation(state, headers)
        .await
        .map_err(|_| BUSY)?
        .is_some())
}
async fn window(
    Extension(state): Extension<Arc<State>>,
    Extension(browser): Extension<Arc<Browser>>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
    method: Method,
    Query(range): Query<Range>,
) -> Reply {
    if !headers.contains_key("x-ourpanel-calendar") {
        return Err(DENIED);
    }
    let key = range.period()?;
    let db = &state.installation.database;
    let user = session.account().map(|a| a.bytes());
    let snapshot = db.snapshot().await.map_err(|_| BUSY)?;
    let registered = user.is_none() && panel(&state, &headers).await?;
    let mut sources = db
        .calendars(user, registered && snapshot.selection.is_none())
        .await
        .map_err(|_| BUSY)?;
    if let Some(selected) = snapshot.selection {
        sources.insert(
            0,
            crate::adapters::sqlite::events::Calendar {
                id: "icloud".into(),
                name: format!("{} · iCloud", selected.name),
                shared: true,
                mine: false,
                writable: user.is_some() || registered,
            },
        );
    }
    let hidden = headers
        .get("x-ourpanel-hidden")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(',')
        .take(24)
        .collect::<Vec<_>>();
    let mut local = db.local_events(user, None).await.map_err(|_| BUSY)?;
    local.retain(|r| !hidden.contains(&r.calendar.as_str()));
    let mut view = state
        .provider
        .view(key.clone(), method == Method::POST)
        .await
        .map_err(|_| BUSY)?;
    if hidden.contains(&"icloud") {
        view.hide_family()
    }
    let mut sources: Vec<Value> = sources.into_iter().map(|s| json!(s)).collect();
    let mut budget = 2 * 1024 * 1024;
    for source in db.subscriptions(user).await.map_err(|_| BUSY)? {
        let mut row = json!({"id":source.id,"name":format!("{} · iCloud",source.selection.name),"shared":source.shared,"mine":source.mine,"writable":source.mine,"color":source.color});
        if !hidden.contains(&source.id.as_str()) {
            row["status"] = json!(
                state
                    .provider
                    .include_personal(&key, method == Method::POST, source, &mut view, &mut budget)
                    .map_err(|_| BUSY)?
            );
        }
        sources.push(row);
    }
    let view = decorations::combined(&state, key, view, local)
        .await
        .map_err(|_| BUSY)?;
    if user.is_some() {
        browser
            .recheck(&state.sessions, Requirement::Account)
            .await
            .map_err(|_| DENIED)?;
    }
    let mut result = json!(view);
    result["sources"] = json!(sources);
    result["member"] = json!(user.is_some());
    result["viewer"] = json!(session.account().map(|a| a.url_segment()));
    result["connection"] = json!(snapshot.revision);
    Ok(Json(result))
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Source {
    Personal {
        id: Option<String>,
        name: String,
        shared: bool,
    },
    Access {
        calendar: Option<String>,
        connection: i64,
    },
}
async fn sources(
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
    input: Result<Json<Source>, JsonRejection>,
) -> Reply {
    let db = &state.installation.database;
    match input.map_err(|_| INVALID)?.0 {
        Source::Personal { id, name, shared } => {
            let owner = session.account().ok_or(DENIED)?.bytes();
            let name = name.trim();
            if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
                return Err(INVALID);
            }
            saved(
                db.personal(owner, id, name.into(), shared)
                    .await
                    .map_err(|_| BUSY)?,
            )
        }
        Source::Access {
            connection,
            calendar,
        } => {
            if session.account().is_none() && !panel(&state, &headers).await? {
                return Err(DENIED);
            }
            let (_, _, _, access) = credentials(
                &state,
                connection,
                session.account().map(|a| a.bytes()),
                calendar.as_deref().unwrap_or("icloud"),
            )
            .await?;
            Ok(Json(json!(access)))
        }
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Manage {
    Status,
    Discover {
        credentials: Option<crate::application::connection::Secret>,
    },
    Save {
        ticket: String,
        choices: Vec<crate::application::provider::personal::Pick>,
    },
    Disconnect {
        revision: String,
    },
}
async fn manage_personal(
    Extension(state): Extension<Arc<State>>,
    Extension(browser): Extension<Arc<Browser>>,
    Extension(session): Extension<Session>,
    input: Result<Json<Manage>, JsonRejection>,
) -> Reply {
    let owner = session.account().ok_or(DENIED)?.bytes();
    let key = session.binding();
    let service = &state.provider;
    let db = &service.db;
    let check = || browser.recheck(&state.sessions, Requirement::FreshAccount);
    match input.map_err(|_| INVALID)?.0 {
        Manage::Status => Ok(Json(
            json!({"revision":db.personal_login(owner).await.map_err(|_|BUSY)?.map(|l|l.revision)}),
        )),
        Manage::Discover { credentials } => {
            let menu = service
                .find_personal(key, owner, credentials)
                .await
                .map_err(super::connection::failure)?;
            if check().await.is_err() {
                service.discard(key);
                return Err(DENIED);
            }
            Ok(Json(json!(menu)))
        }
        Manage::Save { ticket, choices } => {
            let prepared = service
                .prepare_personal(
                    key,
                    owner,
                    Uuid::parse_str(&ticket).map_err(|_| INVALID)?,
                    choices,
                )
                .await
                .map_err(super::connection::failure)?;
            check().await.map_err(|_| DENIED)?;
            saved(
                db.select_icloud(
                    owner,
                    prepared.expected,
                    prepared.candidate,
                    prepared.family,
                    prepared.choices,
                )
                .await
                .map_err(|_| BUSY)?,
            )
        }
        Manage::Disconnect { revision } => {
            service.discard(key);
            if !db
                .unlink_personal(owner, revision)
                .await
                .map_err(|_| BUSY)?
            {
                return Err(CONFLICT);
            }
            Ok(Json(json!({"removed":true})))
        }
    }
}
async fn selected_calendar(
    state: &State,
    revision: i64,
    user: Owner,
    calendar: &str,
) -> Result<Selection, Failure> {
    let db = &state.provider.db;
    let snapshot = db.snapshot().await.map_err(|_| BUSY)?;
    if snapshot.revision != revision {
        return Err(CONFLICT);
    }
    if calendar == "icloud" {
        return snapshot.selection.ok_or(CONFLICT);
    }
    db.subscriptions(user)
        .await
        .map_err(|_| BUSY)?
        .into_iter()
        .find(|s| s.mine && s.id == calendar)
        .map(|s| s.selection)
        .ok_or(DENIED)
}
async fn credentials<'a>(
    state: &'a State,
    revision: i64,
    user: Owner,
    calendar: &str,
) -> Result<(&'a ICloud, Credentials, Selection, Access), Failure> {
    let p = &state.provider;
    let selected = selected_calendar(state, revision, user, calendar).await?;
    let secret = p
        .store
        .as_ref()
        .ok_or(BUSY)?
        .load(selected.secret)
        .await
        .map_err(|_| BUSY)?;
    let login = Credentials::new(secret.account, secret.password).map_err(|_| BUSY)?;
    let cloud = p.cloud.as_ref().ok_or(BUSY)?;
    let rights = cloud
        .access(&login, &selected.reference)
        .await
        .map_err(|_| BUSY)?;
    Ok((cloud, login, selected, rights))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    series: String,
    version: String,
    occurrence: Option<String>,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Action {
    Inspect {
        target: Target,
    },
    Create {
        draft: Draft,
        icon: Option<String>,
    },
    Update {
        target: Target,
        draft: Draft,
        icon: Option<String>,
    },
    Delete {
        target: Target,
    },
}
#[derive(Deserialize)]
struct Request {
    calendar: String,
    connection: i64,
    range: Range,
    #[serde(flatten)]
    action: Action,
}
impl Action {
    fn target(&self) -> Option<&Target> {
        match self {
            Self::Create { .. } => None,
            Self::Inspect { target } | Self::Update { target, .. } | Self::Delete { target } => {
                Some(target)
            }
        }
    }
    fn icon(&self) -> Option<&String> {
        match self {
            Self::Update { icon, .. } | Self::Create { icon, .. } => icon.as_ref(),
            _ => None,
        }
    }
}
enum Prepared {
    Display(Value),
    Save(Option<String>),
}
fn prepare(
    doc: Document,
    raw: &str,
    reference: &str,
    action: &Action,
    window: &Window,
) -> Result<Prepared, Problem> {
    let mut key = None;
    if let Some(target) = action.target() {
        if fingerprint(reference, doc.uid()) != target.series {
            return Err(Problem::Missing);
        }
        let read = ical::normalize(raw, window);
        if read.incomplete {
            return Err(Problem::Unsupported);
        }
        if let Some(original) = &target.occurrence {
            key = Some(original.parse().map_err(|_| Problem::Invalid)?);
        }
        let event = read
            .events
            .into_iter()
            .find(|e| key.is_none() || e.source.as_ref().is_some_and(|s| s.1 == key))
            .ok_or(Problem::Missing)?;
        if matches!(action, Action::Inspect { .. }) {
            let mut draft = doc.draft(window)?;
            if key.is_some() {
                draft.title = event.title;
                draft.description = event.description;
                draft.location = event.location;
                draft.repeat.clear();
                match event.when {
                    crate::calendar::When::AllDay(r) => {
                        draft.start = r.start.to_string();
                        draft.end = r.end.to_string();
                    }
                    crate::calendar::When::Timed(r) => {
                        let zone = if draft.zone == "floating" {
                            window.zone().clone()
                        } else {
                            jiff::tz::TimeZone::get(&draft.zone)
                                .map_err(|_| Problem::Unsupported)?
                        };
                        draft.start = zone.to_datetime(r.start).to_string();
                        draft.end = zone.to_datetime(r.end).to_string();
                    }
                }
            }
            return Ok(Prepared::Display(json!(draft)));
        }
    }
    let draft = match action {
        Action::Create { draft, .. } | Action::Update { draft, .. } => Some(draft),
        _ => None,
    };
    Ok(Prepared::Save(doc.change(
        draft,
        key,
        jiff::Timestamp::now(),
        window,
    )?))
}
async fn change(
    Extension(state): Extension<Arc<State>>,
    Extension(themes): Extension<Themes>,
    Extension(browser): Extension<Arc<Browser>>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
    input: Result<Json<Request>, JsonRejection>,
) -> Reply {
    let Json(request) = input.map_err(|_| INVALID)?;
    let user = session.account().map(|a| a.bytes());
    if user.is_none() && !panel(&state, &headers).await? {
        return Err(DENIED);
    }
    if let Some(icon) = request.action.icon()
        && !icon.is_empty()
        && !themes.accepts(&Art {
            icon: Some(icon.clone()),
            theme: None,
        })
    {
        return Err(INVALID);
    }
    let period = request.range.period()?;
    let window = period.window().ok_or(INVALID)?;
    if request.calendar != "icloud" && !request.calendar.starts_with("icloud-") {
        return local(&state, user, request, window).await;
    }
    let (cloud, login, selected, rights) =
        credentials(&state, request.connection, user, &request.calendar).await?;
    let action = request.action;
    let permitted = match &action {
        Action::Create { .. } => rights.create,
        Action::Delete { target } if target.occurrence.is_none() => rights.delete,
        Action::Inspect { .. } => rights.edit || rights.delete,
        _ => rights.edit,
    };
    if !permitted {
        return Err(DENIED);
    }
    let uid = Uuid::new_v4();
    let reference = selected.reference;
    let object = if let Some(t) = action.target() {
        cloud
            .object(&login, &reference, &window, t.version.clone())
            .await
            .map_err(|_| BUSY)?
            .ok_or(CONFLICT)?
    } else {
        cloud.new_object(&reference, uid).map_err(|_| DENIED)?
    };
    let raw = object.data.clone();
    let source = reference.clone();
    let icon = if action.target().is_none() {
        action.icon().cloned()
    } else {
        None
    };
    let permit = EDITORS.try_acquire().map_err(|_| BUSY)?;
    let operation = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let doc = if action.target().is_none() {
            Document::new(&uid.to_string())?
        } else {
            Document::parse(&raw)?
        };
        prepare(doc, &raw, &source, &action, &window)
    })
    .await
    .map_err(|_| BUSY)?
    .map_err(problem)?;
    if user.is_some() {
        browser
            .recheck(&state.sessions, Requirement::Account)
            .await
            .map_err(|_| DENIED)?;
    } else if !panel(&state, &headers).await? {
        return Err(DENIED);
    }
    let current = selected_calendar(&state, request.connection, user, &request.calendar).await?;
    if current.secret != selected.secret || current.reference != reference {
        return Err(CONFLICT);
    }
    let data = match operation {
        Prepared::Display(value) => return Ok(Json(value)),
        Prepared::Save(data) => data,
    };
    let outcome = cloud.save(&login, object, data).await;
    let refresh_failed = if request.calendar == "icloud" {
        state
            .provider
            .event_changed(request.connection, period)
            .await
            .is_err()
    } else {
        state.provider.expire_personal(&request.calendar);
        false
    };
    match outcome {
        WriteResult::Conflict => Err(CONFLICT),
        WriteResult::Forbidden => Err(DENIED),
        WriteResult::Unknown => Err(UNKNOWN),
        WriteResult::Saved => {
            let warning = if let Some(icon) =
                icon.filter(|i| !i.is_empty() && request.calendar == "icloud")
            {
                !matches!(
                    state
                        .provider
                        .db
                        .created_icon(fingerprint(&reference, &uid.to_string()), icon)
                        .await,
                    Ok(art::Saved::Ok)
                )
            } else {
                false
            };
            Ok(Json(
                json!({"saved":true,"iconFailed":warning,"refreshFailed":refresh_failed}),
            ))
        }
    }
}
async fn local(state: &State, user: Owner, request: Request, window: Window) -> Reply {
    let db = &state.installation.database;
    let calendar = request.calendar;
    let action = request.action;
    let registered = user.is_none() && db.snapshot().await.map_err(|_| BUSY)?.selection.is_none();
    if !db
        .calendars(user, registered)
        .await
        .map_err(|_| BUSY)?
        .iter()
        .any(|c| c.id == calendar && c.writable)
    {
        return Err(DENIED);
    }
    let uid = Uuid::new_v4().to_string();
    let mut resource = if let Some(target) = action.target() {
        db.local_events(user, Some(target.series.clone()))
            .await
            .map_err(|_| BUSY)?
            .pop()
            .filter(|r| r.calendar == calendar && r.version == target.version)
            .ok_or(CONFLICT)?
    } else {
        Resource {
            series: fingerprint(&calendar, &uid),
            calendar: calendar.clone(),
            version: String::new(),
            data: String::new(),
            icons: Default::default(),
        }
    };
    let expected = action.target().map(|t| t.version.clone());
    let key = action
        .target()
        .and_then(|t| t.occurrence.clone())
        .unwrap_or_else(|| "series".into());
    let icon = action.icon().cloned();
    let raw = resource.data.clone();
    let permit = EDITORS.try_acquire().map_err(|_| BUSY)?;
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let doc = if action.target().is_none() {
            Document::new(&uid)?
        } else {
            Document::parse(&raw)?
        };
        prepare(doc, &raw, &calendar, &action, &window)
    })
    .await
    .map_err(|_| BUSY)?
    .map_err(problem)?;
    match result {
        Prepared::Display(mut value) => {
            value["icon"] = json!(resource.icons.get(&key));
            Ok(Json(value))
        }
        Prepared::Save(data) => {
            let remove = data.is_none();
            resource.data = data.unwrap_or_default();
            resource.version = Uuid::new_v4().to_string();
            if let Some(icon) = icon.filter(|v| !v.is_empty()) {
                resource.icons.insert(key, icon);
            } else {
                resource.icons.remove(&key);
            }
            saved(
                db.save_event(user, registered, resource, expected, remove)
                    .await
                    .map_err(|_| BUSY)?,
            )
        }
    }
}
