//! Normalize one bounded iCalendar resource. No provider text in error reports.
use crate::calendar::{Event, Recurrence, When, Window};
use jiff::{
    SignedDuration, Timestamp,
    civil::{Date, DateTime},
};
use occur::{
    Occurrence,
    options::Options,
    sets::{RecurrenceSet, Stamp, parse_dtstart},
};
use std::collections::{BTreeMap, HashSet};

pub(crate) mod edit;
mod schedule;
#[cfg(test)]
mod tests;

pub(super) const MAX_BYTES: usize = 1_048_576;
const MAX_COMPONENTS: usize = 512;
const MAX_INSTANCES: usize = 512;
const MAX_TEXT: usize = 8192;

pub struct CalendarRead {
    pub events: Vec<Event>,
    pub incomplete: bool,
}

#[derive(Debug)]
enum Invalid {
    Component,
    Date,
    Limit,
    Rule,
}

type Parsed<T> = Result<T, Invalid>;

#[derive(Default)]
struct Component {
    uid: String,
    start: Option<Stamp>,
    start_line: String,
    end: Option<Stamp>,
    duration: Option<String>,
    original: Option<Stamp>,
    cancelled: bool,
    title: Option<String>,
    location: Option<String>,
    description: Option<String>,
    rules: Vec<String>,
}

fn text(value: &str) -> Parsed<String> {
    if value.len() > MAX_TEXT {
        return Err(Invalid::Limit);
    }
    let mut chars = value.chars();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        result.push(if ch == '\\' {
            match chars.next() {
                Some('n' | 'N') => '\n',
                Some(c @ (',' | ';' | '\\')) => c,
                _ => return Err(Invalid::Component),
            }
        } else {
            ch
        });
    }
    Ok(result)
}

fn unique<T>(field: &mut Option<T>, value: T) -> Parsed<()> {
    if field.replace(value).is_some() {
        return Err(Invalid::Component);
    }
    Ok(())
}

impl Component {
    fn property(&mut self, line: &vparser::ContentLine<'_>) -> Parsed<()> {
        let name = line.name().to_ascii_uppercase();
        let value = line.value();
        let stamp = || {
            if line.raw().len() > 512 {
                return Err(Invalid::Limit);
            }
            let params = line.params();
            if params.to_ascii_uppercase().contains("RANGE=") {
                return Err(Invalid::Rule);
            }
            let raw = if params.is_empty() {
                value.to_string()
            } else {
                format!("{params}:{value}")
            };
            parse_dtstart(&raw).map_err(|_| Invalid::Date)
        };
        match name.as_str() {
            "UID" if self.uid.is_empty() && value.len() <= 1024 => self.uid = value.into_owned(),
            "DTSTART" => {
                self.start_line = line.unfolded().into_owned();
                unique(&mut self.start, stamp()?)?;
            }
            "DTEND" => unique(&mut self.end, stamp()?)?,
            "DURATION" => unique(&mut self.duration, value.into_owned())?,
            "RECURRENCE-ID" => unique(&mut self.original, stamp()?)?,
            "SUMMARY" => unique(&mut self.title, text(&value)?)?,
            "DESCRIPTION" => unique(&mut self.description, text(&value)?)?,
            "LOCATION" => unique(&mut self.location, text(&value)?)?,
            "STATUS" => self.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            "RRULE" | "RDATE" | "EXDATE" => {
                if self.rules.len() >= 128 || line.raw().len() > 2048 {
                    return Err(Invalid::Limit);
                }
                self.rules.push(line.unfolded().into_owned());
            }
            "UID" | "EXRULE" | "" => return Err(Invalid::Component),
            _ => (),
        }
        Ok(())
    }
}

pub fn normalize(resource: &str, window: &Window) -> CalendarRead {
    let mut result = CalendarRead {
        events: Vec::new(),
        incomplete: false,
    };
    if resource.len() > MAX_BYTES {
        result.incomplete = true;
        return result;
    }
    let mut groups = BTreeMap::<String, Vec<Component>>::new();
    let mut current = None;
    let mut alarm = false;
    let mut count = 0;
    let mut calendar = false;
    let mut complete = false;
    for line in vparser::Parser::new(resource) {
        let name = line.name();
        if name.eq_ignore_ascii_case("BEGIN") || name.eq_ignore_ascii_case("END") {
            let begin = name.eq_ignore_ascii_case("BEGIN");
            match line.value().to_ascii_uppercase().as_str() {
                "VCALENDAR" => {
                    result.incomplete |= calendar == begin || current.is_some() || complete;
                    calendar = begin;
                    complete = !begin;
                    current = None;
                }
                "VEVENT" if calendar && begin => {
                    count += 1;
                    if count > MAX_COMPONENTS {
                        result.incomplete = true;
                        break;
                    }
                    result.incomplete |= current.is_some();
                    current = Some(Component::default());
                    alarm = false;
                }
                "VEVENT" => match current.take() {
                    Some(event) if !event.uid.is_empty() && !alarm => {
                        groups.entry(event.uid.clone()).or_default().push(event)
                    }
                    _ => result.incomplete = true,
                },
                "VALARM" => alarm = begin,
                _ if current.is_some() => {
                    current = None;
                    result.incomplete = true;
                }
                _ => (),
            }
        } else if !alarm
            && let Some(event) = &mut current
            && event.property(&line).is_err()
        {
            result.incomplete = true;
            current = None;
        }
    }
    result.incomplete |= !complete || calendar || current.is_some();
    for group in groups.into_values() {
        if result.events.len() == MAX_INSTANCES {
            result.incomplete = true;
            break;
        }
        match expand(group, window, MAX_INSTANCES - result.events.len()) {
            Ok(events) => result.events.extend(events),
            Err(_) => result.incomplete = true,
        }
    }
    result.events = window.project(result.events);
    result
}

fn occurrence(stamp: &Stamp) -> Parsed<Occurrence> {
    stamp.to_occurrence().map_err(|_| Invalid::Date)
}

fn instant(value: &Occurrence, window: &Window) -> Parsed<Timestamp> {
    match value {
        Occurrence::Floating(local) => window
            .zone()
            .to_timestamp(DateTime::try_from(*local).map_err(|_| Invalid::Date)?)
            .map_err(|_| Invalid::Date),
        _ => value.timestamp().ok_or(Invalid::Date),
    }
}

#[derive(Clone, Copy)]
enum Length {
    Days(i64),
    Elapsed(SignedDuration),
}

impl Length {
    fn read(event: &Component, window: &Window, fallback: Option<Self>) -> Parsed<Self> {
        let start = occurrence(event.start.as_ref().ok_or(Invalid::Date)?)?;
        let days = matches!(start, Occurrence::Date(_));
        let length = match (&event.end, &event.duration) {
            (Some(end), None) => {
                if !event
                    .start
                    .as_ref()
                    .ok_or(Invalid::Date)?
                    .kind()
                    .compatible(&end.kind())
                {
                    return Err(Invalid::Date);
                }
                let end = occurrence(end)?;
                if let (Occurrence::Date(a), Occurrence::Date(b)) = (&start, &end) {
                    let start = Date::try_from(*a).map_err(|_| Invalid::Date)?;
                    let end = Date::try_from(*b).map_err(|_| Invalid::Date)?;
                    Self::Days(start.duration_until(end).as_hours() / 24)
                } else {
                    Self::Elapsed(instant(&start, window)?.duration_until(instant(&end, window)?))
                }
            }
            (None, Some(raw)) if raw.starts_with('P') => {
                let span = raw.parse::<jiff::Span>().map_err(|_| Invalid::Date)?;
                if span.get_days() != 0 || span.get_weeks() != 0 {
                    if span.fieldwise()
                        != jiff::Span::new()
                            .days(span.get_days())
                            .weeks(span.get_weeks())
                            .fieldwise()
                    {
                        return Err(Invalid::Date);
                    }
                    Self::Days(i64::from(span.get_days()) + 7 * i64::from(span.get_weeks()))
                } else {
                    Self::Elapsed(SignedDuration::try_from(span).map_err(|_| Invalid::Date)?)
                }
            }
            (None, None) => fallback
                .or(days.then_some(Self::Days(1)))
                .ok_or(Invalid::Date)?,
            _ => return Err(Invalid::Component),
        };
        match length {
            Self::Days(1..=366) => Ok(length),
            Self::Elapsed(d) if !days && d > SignedDuration::ZERO => Ok(length),
            _ => Err(Invalid::Date),
        }
    }

    fn interval(self, start: &Occurrence, window: &Window) -> Parsed<When> {
        if let (Self::Days(n), Occurrence::Date(date)) = (self, start) {
            let date = Date::try_from(*date).map_err(|_| Invalid::Date)?;
            let end = date
                .checked_add(jiff::Span::new().days(n))
                .map_err(|_| Invalid::Date)?;
            return Ok(When::AllDay(date..end));
        }
        let from = instant(start, window)?;
        let to = match self {
            Self::Elapsed(duration) => from.checked_add(duration),
            Self::Days(n) => {
                let local = DateTime::try_from(start)
                    .map_err(|_| Invalid::Date)?
                    .checked_add(jiff::Span::new().days(n))
                    .map_err(|_| Invalid::Date)?;
                match start {
                    Occurrence::Floating(_) => window.zone().to_timestamp(local),
                    Occurrence::Utc(_) => jiff::tz::TimeZone::UTC.to_timestamp(local),
                    _ => start.time_zone().ok_or(Invalid::Date)?.to_timestamp(local),
                }
            }
        }
        .map_err(|_| Invalid::Date)?;
        if to <= from {
            return Err(Invalid::Date);
        }
        Ok(When::Timed(from..to))
    }
}

fn bounds(window: &Window, start: &Stamp, length: Length) -> Parsed<(Stamp, Stamp)> {
    // Include starts before the window that can still overlap it. Moved
    // exceptions are projected independently of their original start.
    let days = match length {
        Length::Days(n) => n,
        Length::Elapsed(d) => d.as_hours() / 24 + 1,
    };
    if days > 366 {
        return Err(Invalid::Limit);
    }
    let dates = window.dates();
    let lower = dates
        .start
        .checked_sub(jiff::Span::new().days(days))
        .map_err(|_| Invalid::Date)?;
    Ok(match start {
        Stamp::Date(_) => (lower.into(), dates.end.into()),
        Stamp::Floating(_) => (lower.at(0, 0, 0, 0).into(), dates.end.at(0, 0, 0, 0).into()),
        _ => {
            let range = window.instants();
            let from = range
                .start
                .checked_sub(SignedDuration::from_hours((days + 1) * 24))
                .map_err(|_| Invalid::Date)?;
            (from.into(), range.end.into())
        }
    })
}

fn expand(mut group: Vec<Component>, window: &Window, remaining: usize) -> Parsed<Vec<Event>> {
    let master = group
        .iter()
        .position(|e| e.original.is_none())
        .ok_or(Invalid::Component)?;
    let base = group.swap_remove(master);
    if group.iter().any(|item| item.original.is_none()) {
        return Err(Invalid::Component);
    }
    if base.cancelled {
        return Ok(Vec::new());
    }
    let start = base.start.as_ref().ok_or(Invalid::Date)?;
    let length = Length::read(&base, window, None)?;
    let mut events = Vec::new();
    let mut push = |item: &Component, when, recurrence, original| {
        events.push(Event {
            source: Some((base.uid.clone(), original)),
            when,
            recurrence,
            title: item
                .title
                .as_ref()
                .or(base.title.as_ref())
                .cloned()
                .unwrap_or_else(|| "Untitled event".into()),
            location: item
                .location
                .as_ref()
                .or(base.location.as_ref())
                .cloned()
                .unwrap_or_default(),
            description: item
                .description
                .as_ref()
                .or(base.description.as_ref())
                .cloned()
                .unwrap_or_default(),
        });
    };
    if base.rules.is_empty() && group.is_empty() {
        push(
            &base,
            length.interval(&occurrence(start)?, window)?,
            Recurrence::Single,
            None,
        );
        return Ok(window.project(events));
    }
    let schedule = schedule::describe(&base.rules)?;
    let set = RecurrenceSet::parse_with(
        &format!("{}\n{}", base.start_line, base.rules.join("\n")),
        &Options::default().with_step_budget(10_000),
    )
    .map_err(|_| Invalid::Rule)?;
    let mut exceptions = HashSet::new();
    for item in &group {
        let original = item.original.as_ref().ok_or(Invalid::Component)?;
        if !start.kind().compatible(&original.kind()) || !item.rules.is_empty() {
            return Err(Invalid::Rule);
        }
        let key = occurrence(original)?.key();
        if !exceptions.insert(key) {
            return Err(Invalid::Component);
        }
        if !item.cancelled {
            let moved = item.start.as_ref().ok_or(Invalid::Date)?;
            if !start.kind().compatible(&moved.kind()) {
                return Err(Invalid::Date);
            }
            let actual = occurrence(moved)?;
            let change = if actual.key() == key {
                "Details changed".into()
            } else {
                format!("Moved from {}", occurrence(original)?)
            };
            let when = Length::read(item, window, Some(length))?.interval(&actual, window)?;
            push(
                item,
                when,
                Recurrence::Series {
                    schedule: schedule.clone(),
                    change: Some(change),
                },
                Some(key),
            );
        }
    }
    let (lo, hi) = bounds(window, start, length)?;
    // `between_limited` truncates, rather than reporting overflow. Never
    // publish a partial series as complete or consume the next UID's budget.
    let instances = set
        .between_limited(&lo, &hi, MAX_INSTANCES + 1)
        .map_err(|_| Invalid::Limit)?;
    if instances.len() > MAX_INSTANCES {
        return Err(Invalid::Limit);
    }
    for value in instances {
        if !exceptions.contains(&value.key()) {
            push(
                &base,
                length.interval(&value, window)?,
                Recurrence::Series {
                    schedule: schedule.clone(),
                    change: None,
                },
                Some(value.key()),
            );
        }
    }
    let visible = window.project(events);
    if visible.len() > remaining {
        return Err(Invalid::Limit);
    }
    Ok(visible)
}
