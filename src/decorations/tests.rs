use super::*;
use fake::Fake;
use jiff::civil::date;

#[test]
fn a_weekly_rule_marks_three_practices_and_respects_exceptions() {
    let schedule = Target::Date {
        first: "2027-01-04".into(),
        through: "2027-01-04".into(),
        repeat: "RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=6\nEXDATE:20270106\nRDATE:20270107".into(),
    };

    let days = schedule.days(date(2027, 1, 1)..date(2027, 1, 18)).unwrap();

    assert_eq!(days, [4, 7, 8, 11, 13, 15].map(|d| date(2027, 1, d)));
}

#[test]
fn a_range_can_start_before_the_visible_year() {
    let schedule = Target::Date {
        first: "2025-12-31".into(),
        through: "2026-01-02".into(),
        repeat: "RRULE:FREQ=YEARLY".into(),
    };

    let days = schedule.days(date(2027, 1, 1)..date(2027, 1, 8)).unwrap();

    assert_eq!(days, [date(2027, 1, 1), date(2027, 1, 2)]);
}

#[test]
fn leap_day_is_not_moved_into_march() {
    let schedule = Target::Date {
        first: "2024-02-29".into(),
        through: "2024-02-29".into(),
        repeat: "RRULE:FREQ=YEARLY".into(),
    };

    let days = schedule.days(date(2027, 2, 24)..date(2027, 3, 4)).unwrap();

    assert!(days.is_empty());
}

#[test]
fn last_weekday_is_not_the_last_day_of_a_weekend_month() {
    let schedule = Target::Date {
        first: "2027-01-29".into(),
        through: "2027-01-29".into(),
        repeat: "RRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1".into(),
    };

    let days = schedule.days(date(2027, 2, 1)..date(2027, 3, 1)).unwrap();

    assert_eq!(days, [date(2027, 2, 26)]);
}

#[test]
fn date_rules_cannot_inject_properties_or_expand_times() {
    for repeat in [
        "RRULE:FREQ=SECONDLY",
        "RRULE:FREQ=DAILY;BYHOUR=9",
        "DTSTART:20270101",
        "RRULE:FREQ=YEARLY;COUNT=2;UNTIL=20280201",
        "RRULE:FREQ=WEEKLY;BYDAY=ZZ",
    ] {
        let schedule = Target::Date {
            first: "2027-01-01".into(),
            through: "2027-01-01".into(),
            repeat: repeat.into(),
        };

        let days = schedule.days(date(2027, 1, 1)..date(2027, 1, 2));

        assert_eq!(days, Err(Invalid::Repeat), "{repeat}");
    }
}

#[test]
fn a_day_can_suppress_event_art_without_suppressing_its_theme() {
    let day = date(2027, 1, 1);
    let rules = [Rule {
        target: Target::Date {
            first: day.to_string(),
            through: day.to_string(),
            repeat: String::new(),
        },
        art: Art {
            icon: Some("none".into()),
            theme: None,
        },
    }];
    let mut days = scheduled(&rules, day..date(2027, 1, 2));

    suggest(
        &mut days,
        day,
        date(2027, 1, 2),
        &Art {
            icon: Some("birthday:cake".into()),
            theme: Some("christmas".into()),
        },
    );

    let art = &days["2027-01-01"];
    assert_eq!(
        (art.icon.as_deref(), art.theme.as_deref()),
        (Some("none"), Some("christmas"))
    );
}

#[test]
fn occurrence_override_preserves_unrelated_series_settings() {
    let series: String = 43_usize.fake();
    let rules = [
        Rule {
            target: Target::Event {
                series: series.clone(),
                occurrence: Some("42".into()),
            },
            art: Art {
                icon: Some("default:cheer".into()),
                theme: None,
            },
        },
        Rule {
            target: Target::Event {
                series: series.clone(),
                occurrence: None,
            },
            art: Art {
                icon: Some("default:sports".into()),
                theme: Some("birthday".into()),
            },
        },
    ];

    let result = event_art(&rules, &series, Some("42"));

    assert_eq!(
        (result.icon.as_deref(), result.theme.as_deref()),
        (Some("default:cheer"), Some("birthday"))
    );
}
