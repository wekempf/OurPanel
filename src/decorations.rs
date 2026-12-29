//! Household calendar artwork. Rules never change the source calendar.
use jiff::civil::Date;
use occur::{Occurrence, options::Options, sets::RecurrenceSet};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Target {
    Date {
        first: String,
        through: String,
        repeat: String,
    },
    Event {
        series: String,
        occurrence: Option<String>,
    },
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Art {
    // Absent inherits; `none` suppresses an inherited icon or event theme.
    pub icon: Option<String>,
    pub theme: Option<String>,
}

impl Art {
    fn overlay(&mut self, other: &Self) {
        if other.icon.is_some() {
            self.icon.clone_from(&other.icon);
        }
        if other.theme.is_some() {
            self.theme.clone_from(&other.theme);
        }
    }
    fn suggest(&mut self, other: &Self) {
        for (slot, suggestion) in [
            (&mut self.icon, &other.icon),
            (&mut self.theme, &other.theme),
        ] {
            if slot.is_none() && suggestion.as_deref() != Some("none") {
                slot.clone_from(suggestion);
            }
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    pub target: Target,
    pub art: Art,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Invalid {
    Date,
    Repeat,
    Limit,
    Selection,
}

fn date(value: &str) -> Result<Date, Invalid> {
    value
        .parse::<Date>()
        .ok()
        .filter(|v| v.year() > 0 && v.to_string() == value)
        .ok_or(Invalid::Date)
}

impl Target {
    /// Return the union of the civil days covered by a repeating, inclusive range.
    fn days(&self, window: Range<Date>) -> Result<Vec<Date>, Invalid> {
        let Self::Date {
            first,
            through,
            repeat,
        } = self
        else {
            return Err(Invalid::Date);
        };
        let first = date(first)?;
        let through = date(through)?;
        let span = first.duration_until(through);
        if first > through || span.as_hours() > 365 * 24 {
            return Err(Invalid::Date);
        }
        let mut text = format!("DTSTART;VALUE=DATE:{}", first.to_string().replace('-', ""));
        if repeat.len() > 1024 || !repeat.is_ascii() || repeat.lines().count() > 16 {
            return Err(Invalid::Limit);
        }
        let mut rule = false;
        for line in repeat.lines() {
            let (key, value) = line.split_once(':').ok_or(Invalid::Repeat)?;
            if value.is_empty()
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b"=;,+-".contains(&b))
            {
                return Err(Invalid::Repeat);
            }
            match key {
                "RRULE" if !rule => {
                    rule = true;
                    let mut fields = std::collections::BTreeSet::new();
                    for part in value.split(';') {
                        let (name, arg) = part.split_once('=').ok_or(Invalid::Repeat)?;
                        if !fields.insert(name)
                            || !matches!(
                                name,
                                "FREQ"
                                    | "UNTIL"
                                    | "COUNT"
                                    | "INTERVAL"
                                    | "BYDAY"
                                    | "BYMONTHDAY"
                                    | "BYYEARDAY"
                                    | "BYWEEKNO"
                                    | "BYMONTH"
                                    | "BYSETPOS"
                                    | "WKST"
                            )
                        {
                            return Err(Invalid::Repeat);
                        }
                        if name == "FREQ"
                            && !matches!(arg, "DAILY" | "WEEKLY" | "MONTHLY" | "YEARLY")
                        {
                            return Err(Invalid::Repeat);
                        }
                        if name == "UNTIL"
                            && (arg.len() != 8 || arg < first.to_string().replace('-', "").as_str())
                        {
                            return Err(Invalid::Repeat);
                        }
                    }
                    if fields.contains("COUNT") && fields.contains("UNTIL") {
                        return Err(Invalid::Repeat);
                    }
                    text.push_str("\nRRULE:");
                }
                "RDATE" | "EXDATE" | "RDATE;VALUE=DATE" | "EXDATE;VALUE=DATE" => {
                    text.push_str(if key.starts_with('R') {
                        "\nRDATE;VALUE=DATE:"
                    } else {
                        "\nEXDATE;VALUE=DATE:"
                    });
                }
                _ => return Err(Invalid::Repeat),
            }
            text.push_str(value);
        }
        let lower = window.start.checked_sub(span).map_err(|_| Invalid::Date)?;
        let starts = if repeat.is_empty() {
            vec![first]
        } else {
            let set = RecurrenceSet::parse_with(&text, &Options::default().with_step_budget(10000))
                .map_err(|_| Invalid::Repeat)?;
            set.between_limited(&lower.into(), &window.end.into(), 410)
                .map_err(|_| Invalid::Limit)?
                .into_iter()
                .map(|v| match v {
                    Occurrence::Date(d) => d.to_string().parse().map_err(|_| Invalid::Date),
                    _ => Err(Invalid::Repeat),
                })
                .collect::<Result<Vec<Date>, _>>()?
        };
        let mut days = Vec::new();
        for start in starts {
            let mut d = start.max(window.start);
            if let Some(last) = days.last().copied()
                && d <= last
            {
                d = Date::tomorrow(last).map_err(|_| Invalid::Date)?;
            }
            while d < window.end && start.duration_until(d) <= span {
                days.push(d);
                d = d.tomorrow().map_err(|_| Invalid::Date)?;
            }
        }
        Ok(days)
    }
}

impl Rule {
    pub fn validate(&self) -> Result<(), Invalid> {
        if self.art.icon.is_none() && self.art.theme.is_none() {
            return Err(Invalid::Selection);
        }
        match &self.target {
            Target::Date { first, .. } => {
                if self.art.theme.as_deref() == Some("none") {
                    return Err(Invalid::Selection);
                }
                let d = date(first)?;
                self.target
                    .days(d..d.tomorrow().map_err(|_| Invalid::Date)?)?;
            }
            Target::Event { series, occurrence } => {
                if series.len() != 43
                    || !series
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                    || occurrence
                        .as_ref()
                        .is_some_and(|v| v.parse::<i64>().is_err())
                {
                    return Err(Invalid::Selection);
                }
            }
        }
        Ok(())
    }
}

pub(crate) type Days = BTreeMap<String, Art>;

/// Apply attributes independently. A one-off beats a repeating range; the last
/// edited rule wins ties. Events are considered only after explicit choices.
pub(crate) fn scheduled(rules: &[Rule], window: Range<Date>) -> Days {
    let mut days = Days::new();
    for one_off in [false, true] {
        for rule in rules {
            if let Target::Date { repeat, .. } = &rule.target
                && repeat.is_empty() == one_off
                // A rule may exceed its expansion budget in a distant window.
                // Preserve the other schedules and event annotations.
                && let Ok(dates) = rule.target.days(window.clone())
            {
                for d in dates {
                    days.entry(d.to_string()).or_default().overlay(&rule.art);
                }
            }
        }
    }
    days
}

pub(crate) fn event_art(rules: &[Rule], id: &str, instance: Option<&str>) -> Art {
    let mut art = Art::default();
    for specific in [false, true] {
        for rule in rules {
            if let Target::Event { series, occurrence } = &rule.target
                && series == id
                && occurrence.is_some() == specific
                && (!specific || occurrence.as_deref() == instance)
            {
                art.overlay(&rule.art);
            }
        }
    }
    art
}

pub(crate) fn suggest(days: &mut Days, mut day: Date, until: Date, art: &Art) {
    if art.theme.is_none() && art.icon.is_none() {
        return;
    }
    while day < until {
        days.entry(day.to_string()).or_default().suggest(art);
        let Ok(next) = day.tomorrow() else { break };
        day = next;
    }
}

#[cfg(test)]
mod tests;
