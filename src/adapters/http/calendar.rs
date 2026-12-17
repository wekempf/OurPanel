use crate::{
    application::sample_calendar,
    calendar::{Event, Recurrence, When, Window},
};
use axum::{
    Json,
    extract::{Query, rejection::QueryRejection},
    http::{StatusCode, header},
    response::IntoResponse,
};
use jiff::{
    civil::{Date, Weekday},
    tz::TimeZone,
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    start: String,
    end: String,
    zone: String,
}

impl Request {
    fn window(self) -> Result<Window, StatusCode> {
        let invalid = StatusCode::BAD_REQUEST;
        let date = |value: String| {
            let date = value.parse::<Date>().map_err(|_| invalid)?;
            if date.to_string() != value {
                return Err(invalid);
            }
            Ok(date)
        };
        let zone = TimeZone::get(&self.zone).map_err(|_| invalid)?;
        Window::new(date(self.start)?..date(self.end)?, &zone).map_err(|_| invalid)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    recurrence: Option<String>,
    location: String,
    description: String,
    all_day: bool,
    start: String,
    end: String,
}

fn recurrence_text(recurrence: Recurrence) -> Option<String> {
    let (weekday, change) = match recurrence {
        Recurrence::Single => return None,
        Recurrence::Weekly(day) => (day, None),
        Recurrence::ModifiedWeekly { weekday, change } => (weekday, Some(change)),
    };
    let name = match weekday {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    };
    let mut summary = format!("Every {name}");
    if let Some(change) = change {
        summary.push_str("\nThis occurrence only: ");
        summary.push_str(&change);
    }
    Some(summary)
}

impl From<Event> for Entry {
    fn from(event: Event) -> Self {
        let (all_day, start, end) = match event.when {
            When::AllDay(days) => (true, days.start.to_string(), days.end.to_string()),
            When::Timed(times) => (false, times.start.to_string(), times.end.to_string()),
        };
        Self {
            title: event.title,
            recurrence: recurrence_text(event.recurrence),
            location: event.location,
            description: event.description,
            all_day,
            start,
            end,
        }
    }
}

pub(super) async fn samples(
    query: Result<Query<Request>, QueryRejection>,
) -> Result<impl IntoResponse, StatusCode> {
    let Query(request) = query.map_err(|_| StatusCode::BAD_REQUEST)?;
    let events = sample_calendar::samples(&request.window()?)
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(events.into_iter().map(Entry::from).collect::<Vec<_>>()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timestamp_cannot_silently_become_a_calendar_date() {
        let request = Request {
            start: "2026-04-01T23:59:00".into(),
            end: "2026-04-02".into(),
            zone: "UTC".into(),
        };

        let result = request.window();

        assert!(matches!(result, Err(StatusCode::BAD_REQUEST)));
    }

    #[test]
    fn single_events_have_no_repeat_label() {
        let label = recurrence_text(Recurrence::Single);

        assert_eq!(label, None);
    }

    #[test]
    fn a_regular_occurrence_shows_its_weekly_schedule() {
        let label = recurrence_text(Recurrence::Weekly(Weekday::Monday));

        assert_eq!(label.as_deref(), Some("Every Monday"));
    }

    #[test]
    fn a_changed_occurrence_keeps_the_schedule_and_explains_the_exception() {
        let moved = Recurrence::ModifiedWeekly {
            weekday: Weekday::Wednesday,
            change: "East field instead of West field".into(),
        };

        let label = recurrence_text(moved);

        assert_eq!(
            label.as_deref(),
            Some("Every Wednesday\nThis occurrence only: East field instead of West field")
        );
    }
}
