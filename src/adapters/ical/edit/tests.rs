use super::*;
use fake::Fake;
use jiff::civil::date;

#[test]
fn weekly_practices_stay_at_local_time_across_spring_forward() {
    let draft = Draft {
        title: 10_usize.fake(),
        location: 10_usize.fake(),
        description: 10_usize.fake(),
        all_day: false,
        zone: "America/New_York".into(),
        start: "2027-03-12T16:00".into(),
        end: "2027-03-12T17:00".into(),
        repeat: "RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=3".into(),
    };
    let window = Window::new(date(2027, 3, 12)..date(2027, 3, 19), &TimeZone::UTC).unwrap();
    let doc = Document::new(&12_usize.fake::<String>()).unwrap();

    let data = doc
        .change(Some(&draft), None, Timestamp::UNIX_EPOCH, &window)
        .unwrap()
        .unwrap();
    let result = normalize(&data, &window);
    let starts: Vec<_> = result
        .events
        .into_iter()
        .filter_map(|e| match e.when {
            When::Timed(t) => Some(t.start.to_string()),
            _ => None,
        })
        .collect();

    assert_eq!(
        starts,
        [
            "2027-03-12T21:00:00Z",
            "2027-03-15T20:00:00Z",
            "2027-03-17T20:00:00Z"
        ]
    );
}
#[test]
fn deleting_one_moved_occurrence_does_not_bring_back_the_original() {
    let uid: String = 12_usize.fake();
    let raw = format!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:{uid}\nDTSTART;VALUE=DATE:20270104\nRRULE:FREQ=WEEKLY;COUNT=2\nEND:VEVENT\nBEGIN:VEVENT\nUID:{uid}\nRECURRENCE-ID;VALUE=DATE:20270104\nDTSTART;VALUE=DATE:20270105\nEND:VEVENT\nEND:VCALENDAR"
    );
    let window = Window::new(date(2027, 1, 1)..date(2027, 1, 15), &TimeZone::UTC).unwrap();
    let key = Timestamp::from_str("2027-01-04T00:00:00Z")
        .unwrap()
        .as_second();
    let doc = Document::parse(&raw).unwrap();

    let data = doc
        .change(None, Some(key), Timestamp::UNIX_EPOCH, &window)
        .unwrap()
        .unwrap();
    let visible: Vec<_> = normalize(&data, &window)
        .events
        .into_iter()
        .map(|e| e.when)
        .collect();

    assert_eq!(
        visible,
        [When::AllDay(date(2027, 1, 11)..date(2027, 1, 12))]
    );
}
#[test]
fn invitations_are_not_rewritten_as_simple_appointments() {
    let uid: String = 12_usize.fake();
    let raw = format!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:{uid}\nATTENDEE:mailto:guest@example.test\nEND:VEVENT\nEND:VCALENDAR"
    );

    let parsed = Document::parse(&raw);

    assert!(matches!(parsed, Err(Problem::Unsupported)));
}
#[test]
fn folded_notes_cannot_add_a_calendar_property() {
    let notes = format!(
        "{}\nATTENDEE:mailto:guest@example.test; a,b\\c",
        "⛄".repeat(40)
    );
    let window = Window::new(date(2027, 1, 4)..date(2027, 1, 5), &TimeZone::UTC).unwrap();
    let draft = Draft {
        title: 8_usize.fake(),
        location: 8_usize.fake(),
        description: notes.clone(),
        all_day: true,
        zone: "UTC".into(),
        start: "2027-01-04".into(),
        end: "2027-01-05".into(),
        repeat: String::new(),
    };
    let doc = Document::new(&12_usize.fake::<String>()).unwrap();

    let saved = doc
        .change(Some(&draft), None, Timestamp::UNIX_EPOCH, &window)
        .unwrap()
        .unwrap();
    let reopened = Document::parse(&saved).unwrap().draft(&window).unwrap();

    assert_eq!(reopened.description, notes);
}
use std::str::FromStr;
