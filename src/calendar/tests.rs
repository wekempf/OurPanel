use super::*;
use crate::tests::assert_all;
use fake::{Fake, Faker};
use jiff::civil::date;
use test_that::prelude::*;

fn event(when: When) -> Event {
    let (title, location, description, recurring) = Faker.fake();
    Event {
        source: None,
        recurrence: if recurring {
            Recurrence::Weekly(Weekday::Monday)
        } else {
            Recurrence::Single
        },
        title,
        location,
        description,
        when,
    }
}

#[test]
fn a_six_week_grid_is_the_largest_request() {
    let first = date(2026, 3, 1);

    let full = Window::new(first..date(2026, 4, 12), &TimeZone::UTC);

    assert_that!(full, ok(anything()));
}

#[test]
fn a_seventh_week_exceeds_the_request_limit() {
    let first = date(2026, 3, 1);

    let longer = Window::new(first..date(2026, 4, 13), &TimeZone::UTC);

    assert_eq!(longer.unwrap_err(), InvalidWindow::TooLong);
}

#[test]
fn empty_or_reversed_windows_are_invalid() {
    let first = date(2026, 3, 1);

    let empty = Window::new(first..first, &TimeZone::UTC);
    let reversed = Window::new(first..first.yesterday().unwrap(), &TimeZone::UTC);

    assert_all(
        "non-positive date ranges are empty",
        [
            verify_that!(empty, err(eq(InvalidWindow::Empty))),
            verify_that!(reversed, err(eq(InvalidWindow::Empty))),
        ],
    );
}

#[test]
fn an_all_day_trip_is_visible_through_the_day_before_its_exclusive_end() {
    let trip = date(2026, 5, 1)..date(2026, 5, 4);
    let zone = TimeZone::get("Pacific/Auckland").unwrap();
    let last = Window::new(date(2026, 5, 3)..trip.end, &zone).unwrap();
    let after = Window::new(trip.end..date(2026, 5, 5), &zone).unwrap();

    let active = last.project([event(When::AllDay(trip.clone()))]);
    let expired = after.project([event(When::AllDay(trip))]);

    assert_all(
        "an all-day trip ends at the start of its checkout date",
        [
            verify_that!(active.len(), eq(1)).failure_message("visible on the last night"),
            verify_that!(expired.len(), eq(0)).failure_message("absent on checkout day"),
        ],
    );
}

#[test]
fn spring_forward_day_excludes_events_touching_either_midnight() {
    let zone = TimeZone::get("America/New_York").unwrap();
    let window = Window::new(date(2026, 3, 8)..date(2026, 3, 9), &zone).unwrap();
    let at = |s: &str| s.parse::<Timestamp>().unwrap();
    let before = at("2026-03-08T04:59Z");
    let start = at("2026-03-08T05:00Z");
    let end = at("2026-03-09T04:00Z");
    let after = at("2026-03-09T04:01Z");

    let visible = window.project([
        event(When::Timed(before..start)),
        event(When::Timed(before..after)),
        event(When::Timed(end..after)),
    ]);

    let intervals: Vec<_> = visible.into_iter().map(|event| event.when).collect();

    assert_eq!(intervals, [When::Timed(before..after)]);
}

#[test]
fn fall_back_sorts_both_occurrences_of_one_thirty_after_all_day_events() {
    let days = date(2026, 11, 1)..date(2026, 11, 2);
    let window = Window::new(days.clone(), &TimeZone::get("America/New_York").unwrap()).unwrap();
    let first = "2026-11-01T05:30Z".parse().unwrap();
    let second = "2026-11-01T06:30Z".parse().unwrap();
    let end = "2026-11-02T05:00Z".parse().unwrap();
    let events = [
        event(When::Timed(second..end)),
        event(When::AllDay(days.clone())),
        event(When::Timed(first..end)),
    ];

    let order: Vec<_> = window
        .project(events)
        .into_iter()
        .map(|event| event.when)
        .collect();

    assert_eq!(
        order,
        [
            When::AllDay(days),
            When::Timed(first..end),
            When::Timed(second..end)
        ]
    );
}
