//! Calendar intervals are half-open. Civil dates never move with the viewer's zone.
use jiff::{
    Timestamp,
    civil::{Date, Weekday},
    tz::TimeZone,
};
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub enum When {
    AllDay(Range<Date>),
    Timed(Range<Timestamp>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recurrence {
    Single,
    Series {
        schedule: String,
        change: Option<String>,
    },
    Weekly(Weekday),
    ModifiedWeekly {
        weekday: Weekday,
        change: String,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Event {
    /// Provider UID and original instance time. Never serialized directly.
    pub source: Option<(String, Option<i64>)>,
    pub recurrence: Recurrence,
    pub title: String,
    pub location: String,
    pub description: String,
    pub when: When,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidWindow {
    Empty,
    TooLong,
    Unrepresentable,
}

#[derive(Debug)]
pub struct Window {
    dates: Range<Date>,
    instants: Range<Timestamp>,
    zone: TimeZone,
}

impl Window {
    pub fn new(dates: Range<Date>, zone: &TimeZone) -> Result<Self, InvalidWindow> {
        if dates.is_empty() {
            return Err(InvalidWindow::Empty);
        }
        // A six-row month is the largest supported view.
        if dates.start.duration_until(dates.end).as_hours() > 42 * 24 {
            return Err(InvalidWindow::TooLong);
        }
        let boundary = |date: Date| {
            zone.to_timestamp(date.at(0, 0, 0, 0))
                .map_err(|_| InvalidWindow::Unrepresentable)
        };
        let instants = boundary(dates.start)?..boundary(dates.end)?;
        Ok(Self {
            dates,
            instants,
            zone: zone.clone(),
        })
    }

    pub(crate) fn instants(&self) -> Range<Timestamp> {
        self.instants.clone()
    }

    pub(crate) fn zone(&self) -> &TimeZone {
        &self.zone
    }

    pub fn dates(&self) -> Range<Date> {
        self.dates.clone()
    }

    pub fn project(&self, events: impl IntoIterator<Item = Event>) -> Vec<Event> {
        let mut visible: Vec<_> = events
            .into_iter()
            .filter(|event| match &event.when {
                When::AllDay(days) => overlaps(days, &self.dates),
                When::Timed(times) => overlaps(times, &self.instants),
            })
            .collect();
        visible.sort_by_cached_key(|event| match &event.when {
            When::AllDay(days) => (days.start, None),
            When::Timed(times) => (self.zone.to_datetime(times.start).date(), Some(times.start)),
        });
        visible
    }
}

fn overlaps<T: Ord>(event: &Range<T>, window: &Range<T>) -> bool {
    !event.is_empty() && !window.is_empty() && event.start < window.end && window.start < event.end
}

#[cfg(test)]
mod tests;
