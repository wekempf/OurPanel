use crate::calendar::{Event, Recurrence, When, Window};
use jiff::{SignedDuration, civil::Weekday, tz::TimeZone};

/// A fictional family in one fixed zone, independent of where the viewer travels.
pub(crate) fn samples(window: &Window) -> Result<Vec<Event>, jiff::Error> {
    let dates = window.dates();
    let home = TimeZone::get("America/Chicago")?;
    let mut events = Vec::new();
    // Include trips already in progress and timed events crossing the viewer's midnight.
    let mut day = dates.start.yesterday()?.yesterday()?.yesterday()?;
    let end = dates.end.tomorrow()?;
    while day < end {
        if day.day() == 9 {
            events.push(Event {
                recurrence: Recurrence::Single,
                title: "Lake weekend".into(),
                location: "Cedar Lake".into(),
                description: "Pack the binoculars, hiking shoes and a picnic for the trail.".into(),
                when: When::AllDay(day..day.tomorrow()?.tomorrow()?.tomorrow()?),
            });
        }
        let weekly = || Recurrence::Weekly(day.weekday());
        let mut add = |recurrence,
                       hour,
                       minute,
                       minutes,
                       title: &str,
                       location: &str,
                       description: &str|
         -> Result<(), jiff::Error> {
            let start = home.to_timestamp(day.at(hour, minute, 0, 0))?;
            let end = start.checked_add(SignedDuration::from_mins(minutes))?;
            events.push(Event {
                recurrence,
                title: title.into(),
                location: location.into(),
                description: description.into(),
                when: When::Timed(start..end),
            });
            Ok(())
        };
        match day.weekday() {
            Weekday::Monday => add(
                weekly(),
                16,
                0,
                45,
                "Piano lesson",
                "Music studio",
                "Bring the new sheet music.",
            )?,
            Weekday::Wednesday => {
                let (practice, field) = if day.day() <= 7 {
                    (
                        Recurrence::ModifiedWeekly {
                            weekday: Weekday::Wednesday,
                            change: "East field instead of West field".into(),
                        },
                        "East field",
                    )
                } else {
                    (weekly(), "West field")
                };
                add(
                    practice,
                    17,
                    0,
                    90,
                    "Soccer practice",
                    field,
                    "Remember water bottles and shin guards.",
                )?;
                add(
                    weekly(),
                    17,
                    30,
                    60,
                    "Community garden planning and seed exchange",
                    "Library · Room 2",
                    "Bring spare seeds and ideas for the new beds.",
                )?;
            }
            Weekday::Friday => add(
                weekly(),
                19,
                0,
                120,
                "Movie night",
                "Living room",
                "Pick a film and make popcorn.",
            )?,
            Weekday::Saturday => {
                add(
                    weekly(),
                    9,
                    0,
                    60,
                    "Farmers’ market",
                    "Town square",
                    "Pick up bread and seasonal fruit.",
                )?;
                add(
                    weekly(),
                    11,
                    0,
                    45,
                    "Swim club",
                    "Indoor pool",
                    "Bring a towel.",
                )?;
                add(
                    weekly(),
                    13,
                    30,
                    60,
                    "Library visit",
                    "Central branch",
                    "Return books before story hour.",
                )?;
                add(
                    weekly(),
                    16,
                    0,
                    90,
                    "Bike ride",
                    "River trail",
                    "Meet by the footbridge.",
                )?;
                add(
                    weekly(),
                    18,
                    30,
                    120,
                    "Dinner with friends",
                    "Maple Street",
                    "Bring a salad to share.",
                )?;
            }
            _ => {}
        }
        day = day.tomorrow()?;
    }
    Ok(window.project(events))
}
