use super::{
    sessions::{self, Manager},
    setup::State,
    themes::Themes,
};
use crate::{
    adapters::sqlite::art::{Rules, Saved},
    application::feed::{Period, View},
    decorations::{Invalid, Rule},
    session::Requirement,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Extension, rejection::JsonRejection},
    http::StatusCode,
    routing::get,
};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::Semaphore;

pub(super) fn routes(manager: Manager, themes: Themes) -> Router {
    let rules = Router::new()
        .route("/calendar/rules", get(list).post(change))
        .layer(Extension(themes))
        .layer(DefaultBodyLimit::max(8192));
    sessions::protect(rules, manager, Requirement::Account)
}

async fn list(Extension(state): Extension<Arc<State>>) -> Result<Json<Rules>, StatusCode> {
    state
        .installation
        .database
        .artwork()
        .await
        .map(Json)
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    revision: i64,
    id: Option<i64>,
    rule: Option<Rule>,
}

type Failure = (StatusCode, &'static str);
const BUSY: Failure = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Calendar artwork is temporarily unavailable.",
);
static EXPANSIONS: Semaphore = Semaphore::const_new(2);

async fn change(
    Extension(state): Extension<Arc<State>>,
    Extension(themes): Extension<Themes>,
    input: Result<Json<Change>, JsonRejection>,
) -> Result<StatusCode, Failure> {
    let Json(Change { revision, id, rule }) =
        input.map_err(|_| (StatusCode::BAD_REQUEST, "Check your calendar choices."))?;
    let invalid = StatusCode::UNPROCESSABLE_ENTITY;
    if let Some(ref rule) = rule {
        if !themes.accepts(&rule.art) {
            return Err((invalid, "Choose an available icon or theme."));
        }
        let draft = rule.clone();
        let permit = EXPANSIONS.try_acquire().map_err(|_| BUSY)?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            draft.validate()
        })
        .await
        .map_err(|_| BUSY)?
        .map_err(|e| {
            (
                invalid,
                match e {
                    Invalid::Selection => "Choose an icon or theme.",
                    Invalid::Date => "Choose a valid range of 1 to 366 days.",
                    Invalid::Repeat => "Check the iCalendar repeat rule and dates.",
                    Invalid::Limit => "This schedule is too complex. Simplify its repeat rule.",
                },
            )
        })?;
    } else if id.is_none() {
        return Err((invalid, "Select a rule to remove."));
    }
    match state
        .installation
        .database
        .change_art(revision, id, rule)
        .await
        .map_err(|_| BUSY)?
    {
        Saved::Ok => Ok(StatusCode::NO_CONTENT),
        Saved::Full => Err((
            StatusCode::CONFLICT,
            "Remove a rule before adding more (limit 256).",
        )),
        Saved::Conflict => Err((
            StatusCode::CONFLICT,
            "The calendar changed. Reopen the editor and check the latest choices.",
        )),
    }
}

pub(super) async fn render(state: &State, period: Period, view: View) -> Result<View, StatusCode> {
    combined(state, period, view, vec![]).await
}
pub(super) async fn combined(
    state: &State,
    period: Period,
    mut view: View,
    local: Vec<crate::adapters::sqlite::events::Resource>,
) -> Result<View, StatusCode> {
    let unavailable = StatusCode::SERVICE_UNAVAILABLE;
    let rules = state
        .installation
        .database
        .artwork()
        .await
        .map_err(|_| unavailable)?;
    let permit = EXPANSIONS.try_acquire().map_err(|_| unavailable)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        view.add_local(&period, local);
        let choices: Vec<_> = rules.entries.into_iter().map(|(_, rule)| rule).collect();
        // A problematic rule must never take the calendar itself offline.
        let _ = view.decorate(&period, &choices);
        view
    })
    .await
    .map_err(|_| unavailable)
}
