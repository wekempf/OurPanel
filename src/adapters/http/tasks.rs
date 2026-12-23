use super::{
    sessions::{self, Manager},
    setup::{State, designation},
};
use crate::{
    application::{
        sessions::Session,
        tasks::{Change, Error, Tasks},
    },
    session::Requirement,
    tasks::{Invalid, Repeat, Schedule, Task},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Extension, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use uuid::Uuid;

pub(super) fn routes(manager: Manager) -> Router {
    let router = Router::new()
        .route("/tasks/data", get(list).post(change))
        .layer(DefaultBodyLimit::max(4096));
    sessions::protect(router, manager, Requirement::Dashboard)
}
type Failure = (StatusCode, &'static str);
fn failure(error: Error) -> Failure {
    match error {
        Error::Conflict => (
            StatusCode::CONFLICT,
            "This task changed on another screen. Review the updated list before trying again.",
        ),
        Error::Full => (
            StatusCode::CONFLICT,
            "There are 250 open tasks. Finish or remove a task first.",
        ),
        Error::Unavailable => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Tasks are unavailable. Please try again.",
        ),
        Error::Invalid(reason) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            match reason {
                Invalid::Title => "Enter a task of up to 120 characters.",
                Invalid::Assignee => "Use a name of up to 40 characters.",
                Invalid::MissingDate => "Choose a first due date for a repeating chore.",
                Invalid::Date => "Check the date and display time zone.",
                Invalid::EndOfCalendar => "The next date is out of range. Edit the schedule first.",
            },
        ),
    }
}
async fn writable(state: &State, session: &Session, headers: &HeaderMap) -> Result<bool, Failure> {
    if session.account().is_some() {
        return Ok(true);
    }
    Ok(designation(state, headers)
        .await
        .map_err(|_| failure(Error::Unavailable))?
        .is_some())
}
fn entry(task: Task, revision: Uuid) -> Value {
    let repeat = match task.schedule.repeat() {
        Repeat::Once => "once",
        Repeat::Daily => "daily",
        Repeat::Weekly => "weekly",
        Repeat::Monthly => "monthly",
    };
    json!({"revision":revision.to_string(),"title":task.title(),"assignee":task.assignee(),"due":task.schedule.due().map(|date|date.to_string()),"repeat":repeat})
}
async fn list(
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
) -> Result<Json<Value>, Failure> {
    let edit = writable(&state, &session, &headers).await?;
    let board = state.installation.database.board().await.map_err(failure)?;
    let open = board
        .open
        .into_iter()
        .map(|item| entry(item.task, item.revision))
        .collect::<Vec<_>>();
    let done = board
        .done
        .into_iter()
        .map(|item| {
            let mut value = entry(item.task, item.revision);
            value["completed"] = item.at.into();
            value["undo"] = item.can_undo.into();
            value
        })
        .collect::<Vec<_>>();
    Ok(Json(json!({"edit":edit,"open":open,"done":done})))
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Cadence {
    Once,
    Daily,
    Weekly,
    Monthly,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    title: String,
    assignee: String,
    due: Option<String>,
    repeat: Cadence,
}
impl Draft {
    fn validate(self) -> Result<Task, Invalid> {
        let due = self
            .due
            .map(|value| {
                let date = value
                    .parse::<jiff::civil::Date>()
                    .map_err(|_| Invalid::Date)?;
                if date.to_string() != value {
                    return Err(Invalid::Date);
                }
                Ok(date)
            })
            .transpose()?;
        let repeat = match self.repeat {
            Cadence::Once => Repeat::Once,
            Cadence::Daily => Repeat::Daily,
            Cadence::Weekly => Repeat::Weekly,
            Cadence::Monthly => Repeat::Monthly,
        };
        Task::new(&self.title, &self.assignee, Schedule::new(due, repeat)?)
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Add { task: Draft },
    Edit { revision: String, task: Draft },
    Complete { revision: String, zone: String },
    Undo { revision: String },
    Delete { revision: String },
}
async fn change(
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
    body: Result<Json<Request>, JsonRejection>,
) -> Result<StatusCode, Failure> {
    if !writable(&state, &session, &headers).await? {
        return Err((
            StatusCode::FORBIDDEN,
            "Sign in or use a household panel to change tasks.",
        ));
    }
    let Json(request) = body.map_err(|error| (error.status(), "Check your task details."))?;
    let key = |value: &str| Uuid::parse_str(value).map_err(|_| failure(Error::Conflict));
    let draft = |task: Draft| task.validate().map_err(|e| failure(Error::Invalid(e)));
    let change = match request {
        Request::Add { task } => Change::Add(draft(task)?),
        Request::Edit { revision, task } => Change::Edit {
            revision: key(&revision)?,
            task: draft(task)?,
        },
        Request::Complete { revision, zone } => {
            let zone = jiff::tz::TimeZone::get(&zone)
                .map_err(|_| failure(Error::Invalid(Invalid::Date)))?;
            let now = jiff::Timestamp::now();
            Change::Complete {
                revision: key(&revision)?,
                today: zone.to_datetime(now).date(),
                at: now.as_millisecond(),
            }
        }
        Request::Undo { revision } => Change::Undo(key(&revision)?),
        Request::Delete { revision } => Change::Delete(key(&revision)?),
    };
    state
        .installation
        .database
        .change_task(change)
        .await
        .map_err(failure)?;
    Ok(StatusCode::NO_CONTENT)
}
