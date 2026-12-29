use super::*;
use fake::Fake;
use jiff::{civil::date, tz::TimeZone};

#[test]
fn oversized_resource_reports_an_incomplete_read_before_parsing() {
    let data = " ".repeat(MAX_BYTES + 1);
    let window = Window::new(date(2026, 1, 1)..date(2026, 1, 2), &TimeZone::UTC).unwrap();

    let read = normalize(&data, &window);

    assert_eq!((read.incomplete, read.events.len()), (true, 0));
}

#[test]
fn a_long_running_daily_series_is_bounded_to_the_six_week_view() {
    let uid: String = 12_usize.fake();
    let data = format!(
        "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:{uid}
DTSTART:19900101T090000Z
DURATION:PT30M
RRULE:FREQ=DAILY
END:VEVENT
END:VCALENDAR"
    );
    let window = Window::new(date(2026, 3, 1)..date(2026, 4, 12), &TimeZone::UTC).unwrap();

    let read = normalize(&data, &window);

    assert_eq!((read.incomplete, read.events.len()), (false, 42));
}

#[test]
fn a_move_out_of_view_does_not_leave_the_old_event_behind() {
    let uid: String = 12_usize.fake();
    let data = format!(
        "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:{uid}
DTSTART;TZID=America/New_York:20261025T090000
DURATION:PT1H
RRULE:FREQ=WEEKLY
END:VEVENT
BEGIN:VEVENT
UID:{uid}
RECURRENCE-ID:20261101T140000Z
DTSTART:20261102T100000Z
END:VEVENT
END:VCALENDAR"
    );
    let window = Window::new(date(2026, 11, 1)..date(2026, 11, 2), &TimeZone::UTC).unwrap();

    let read = normalize(&data, &window);

    assert_eq!((read.incomplete, read.events.len()), (false, 0));
}

#[test]
fn weekly_local_time_survives_spring_forward() {
    let uid: String = 12_usize.fake();
    let data = format!(
        "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:{uid}
DTSTART;TZID=America/New_York:20260301T090000
DTEND;TZID=America/New_York:20260301T100000
RRULE:FREQ=WEEKLY;BYDAY=SU;COUNT=2
END:VEVENT
END:VCALENDAR"
    );
    let window = Window::new(date(2026, 3, 1)..date(2026, 3, 10), &TimeZone::UTC).unwrap();

    let read = normalize(&data, &window);
    let intervals: Vec<_> = read.events.into_iter().map(|e| e.when).collect();

    assert_eq!(
        (read.incomplete, intervals),
        (
            false,
            vec![
                When::Timed(
                    "2026-03-01T14:00Z".parse().unwrap().."2026-03-01T15:00Z".parse().unwrap()
                ),
                When::Timed(
                    "2026-03-08T13:00Z".parse().unwrap().."2026-03-08T14:00Z".parse().unwrap()
                ),
            ]
        )
    );
}

#[test]
fn exceptions_replace_only_the_original_dates_and_keep_the_series_schedule() {
    let uid: String = 12_usize.fake();
    let data = format!(
        "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:{uid}
RECURRENCE-ID;VALUE=DATE:20260301
DTSTART;VALUE=DATE:20260305
SUMMARY:Moved
END:VEVENT
BEGIN:VEVENT
UID:{uid}
DTSTART;VALUE=DATE:20260301
SUMMARY:Regular
RRULE:FREQ=DAILY;COUNT=4
EXDATE;VALUE=DATE:20260302
RDATE;VALUE=DATE:20260306
END:VEVENT
BEGIN:VEVENT
UID:{uid}
RECURRENCE-ID;VALUE=DATE:20260303
STATUS:CANCELLED
END:VEVENT
END:VCALENDAR"
    );
    let window = Window::new(date(2026, 3, 2)..date(2026, 3, 7), &TimeZone::UTC).unwrap();

    let read = normalize(&data, &window);
    let entries: Vec<_> = read
        .events
        .iter()
        .map(|e| (&e.when, e.title.as_str(), &e.recurrence))
        .collect();

    let schedule = "Every day · 4 occurrences".to_string();
    let normal = Recurrence::Series {
        schedule: schedule.clone(),
        change: None,
    };
    let moved = Recurrence::Series {
        schedule,
        change: Some("Moved from 2026-03-01".into()),
    };
    assert_eq!(
        entries,
        vec![
            (
                &When::AllDay(date(2026, 3, 4)..date(2026, 3, 5)),
                "Regular",
                &normal
            ),
            (
                &When::AllDay(date(2026, 3, 5)..date(2026, 3, 6)),
                "Moved",
                &moved
            ),
            (
                &When::AllDay(date(2026, 3, 6)..date(2026, 3, 7)),
                "Regular",
                &normal
            ),
        ]
    );
}

#[test]
fn monthly_trip_overlapping_first_day_does_not_shift_with_display_zone() {
    let uid: String = 12_usize.fake();
    let data = format!(
        "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:{uid}
DTSTART;VALUE=DATE:20250131
DTEND;VALUE=DATE:20250203
RRULE:FREQ=MONTHLY
END:VEVENT
END:VCALENDAR"
    );
    let window = Window::new(
        date(2026, 2, 1)..date(2026, 3, 1),
        &TimeZone::get("Pacific/Auckland").unwrap(),
    )
    .unwrap();

    let read = normalize(&data, &window);

    assert_eq!(
        read.events.into_iter().map(|e| e.when).collect::<Vec<_>>(),
        [When::AllDay(date(2026, 1, 31)..date(2026, 2, 3))]
    );
}

#[test]
fn finite_subday_series_keep_distinct_occurrence_keys() {
    for frequency in ["HOURLY", "MINUTELY", "SECONDLY"] {
        let uid: String = 12_usize.fake();
        let input = format!(
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:{uid}\nDTSTART:20260401T090000Z\nDURATION:PT1S\nRRULE:FREQ={frequency};COUNT=2\nEND:VEVENT\nEND:VCALENDAR"
        );
        let window = Window::new(date(2026, 4, 1)..date(2026, 4, 2), &TimeZone::UTC).unwrap();

        let read = normalize(&input, &window);
        let keys: HashSet<_> = read
            .events
            .into_iter()
            .filter_map(|e| e.source?.1)
            .collect();

        assert_eq!((read.incomplete, keys.len()), (false, 2), "{frequency}");
    }
}

#[test]
fn moved_instance_keeps_its_original_decoration_key() {
    let uid: String = 12_usize.fake();
    let series = format!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:{uid}\nDTSTART;VALUE=DATE:20270104\nRRULE:FREQ=WEEKLY;COUNT=2\nEND:VEVENT"
    );
    let window = Window::new(date(2027, 1, 4)..date(2027, 1, 10), &TimeZone::UTC).unwrap();
    let before = normalize(&format!("{series}\nEND:VCALENDAR"), &window)
        .events
        .remove(0);
    let change = format!(
        "{series}\nBEGIN:VEVENT\nUID:{uid}\nRECURRENCE-ID;VALUE=DATE:20270104\nDTSTART;VALUE=DATE:20270105\nEND:VEVENT\nEND:VCALENDAR"
    );

    let moved = normalize(&change, &window).events.remove(0);

    assert_eq!(moved.source, before.source);
}

#[test]
fn malformed_and_excessive_events_do_not_hide_valid_siblings() {
    let data = "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:broken
DTSTART:bad
END:VEVENT
BEGIN:VEVENT
UID:unsupported
DTSTART:20260101T090000Z
DURATION:PT1H
RRULE:FREQ=SECONDLY
END:VEVENT
BEGIN:VEVENT
UID:visible
DTSTART;VALUE=DATE:20260101
SUMMARY:Folded\\, long
  title
BEGIN:VALARM
DESCRIPTION:Not the event description
END:VALARM
END:VEVENT
END:VCALENDAR";
    let window = Window::new(date(2026, 1, 1)..date(2026, 1, 2), &TimeZone::UTC).unwrap();

    let read = normalize(data, &window);
    let visible = read
        .events
        .iter()
        .map(|e| (e.title.as_str(), e.description.as_str()))
        .collect::<Vec<_>>();

    assert_eq!(
        (read.incomplete, visible),
        (true, vec![("Folded, long title", "")])
    );
}

#[test]
fn annual_floating_event_ends_at_exclusive_midnight() {
    let uid: String = 12_usize.fake();
    let data = format!(
        "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:{uid}
DTSTART:20200101T230000
DURATION:PT1H
RRULE:FREQ=YEARLY
END:VEVENT
END:VCALENDAR"
    );
    let zone = TimeZone::get("America/New_York").unwrap();
    let before = Window::new(date(2026, 1, 1)..date(2026, 1, 2), &zone).unwrap();
    let after = Window::new(date(2026, 1, 2)..date(2026, 1, 3), &zone).unwrap();

    let first = normalize(&data, &before);
    let second = normalize(&data, &after);

    assert_eq!(
        (
            first.events.into_iter().map(|e| e.when).collect::<Vec<_>>(),
            second.events.len()
        ),
        (
            vec![When::Timed(
                "2026-01-02T04:00Z".parse().unwrap().."2026-01-02T05:00Z".parse().unwrap()
            )],
            0
        )
    );
}
