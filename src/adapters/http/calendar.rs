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
    fn window(&self) -> Result<Window, StatusCode> {
        let invalid = StatusCode::BAD_REQUEST;
        let date = |value: &str| {
            let date = value.parse::<Date>().map_err(|_| invalid)?;
            if date.to_string() != value {
                return Err(invalid);
            }
            Ok(date)
        };
        let zone = TimeZone::get(&self.zone).map_err(|_| invalid)?;
        Window::new(date(&self.start)?..date(&self.end)?, &zone).map_err(|_| invalid)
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

fn recurrence_text(recurrence: Recurrence, display_zone: &str) -> Option<String> {
    let (weekday, change) = match recurrence {
        Recurrence::Single => return None,
        Recurrence::Series { schedule, change } => {
            return Some(match change {
                Some(change) => format!("{schedule}\nThis occurrence only: {change}"),
                None => schedule,
            });
        }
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
    if display_zone != sample_calendar::HOME_ZONE {
        summary.push_str(" (Central Time)");
    }
    if let Some(change) = change {
        summary.push_str("\nThis occurrence only: ");
        summary.push_str(&change);
    }
    Some(summary)
}

impl Entry {
    fn sample(event: Event, display_zone: &str) -> Self {
        let (all_day, start, end) = match event.when {
            When::AllDay(days) => (true, days.start.to_string(), days.end.to_string()),
            When::Timed(times) => (false, times.start.to_string(), times.end.to_string()),
        };
        Self {
            title: event.title,
            recurrence: recurrence_text(event.recurrence, display_zone),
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
        Json(
            events
                .into_iter()
                .map(|event| Entry::sample(event, &request.zone))
                .collect::<Vec<_>>(),
        ),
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
        let label = recurrence_text(Recurrence::Single, "Asia/Tokyo");

        assert_eq!(label, None);
    }

    #[test]
    fn a_local_series_needs_no_zone_qualifier() {
        let label = recurrence_text(Recurrence::Weekly(Weekday::Monday), "America/Chicago");

        assert_eq!(label.as_deref(), Some("Every Monday"));
    }

    #[test]
    fn a_friday_series_keeps_its_source_zone_when_viewed_on_saturday_in_tokyo() {
        let label = recurrence_text(Recurrence::Weekly(Weekday::Friday), "Asia/Tokyo");

        assert_eq!(label.as_deref(), Some("Every Friday (Central Time)"));
    }

    #[test]
    fn a_changed_occurrence_keeps_the_schedule_and_explains_the_exception() {
        let moved = Recurrence::ModifiedWeekly {
            weekday: Weekday::Wednesday,
            change: "East field instead of West field".into(),
        };

        let label = recurrence_text(moved, "UTC");

        assert_eq!(
            label.as_deref(),
            Some(
                "Every Wednesday (Central Time)\nThis occurrence only: East field instead of West field"
            )
        );
    }
}
