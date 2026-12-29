//! Edit only ordinary appointments. Never reconstruct a provider object from a
//! calendar projection: keep unrelated properties, alarms and exceptions.
use super::*;
#[cfg(test)]
mod tests;
use jiff::{civil::Time, tz::TimeZone};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Draft {
    pub title: String,
    pub location: String,
    pub description: String,
    pub start: String,
    pub end: String,
    pub zone: String,
    pub all_day: bool,
    pub repeat: String,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    Invalid,
    Unsupported,
    Exceptions,
    Missing,
}
type ResultOf<T> = Result<T, Problem>;

pub(crate) fn fingerprint(reference: &str, value: &str) -> String {
    use aws_lc_rs::digest::{SHA256, digest};
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    URL_SAFE_NO_PAD.encode(digest(&SHA256, format!("{reference}\0{value}").as_bytes()).as_ref())
}
fn escape(input: &str) -> ResultOf<String> {
    if input.chars().any(|c| c.is_control() && c != '\n') {
        return Err(Problem::Invalid);
    }
    let value = input
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;");
    if value.len() > MAX_TEXT {
        return Err(Problem::Invalid);
    }
    Ok(value)
}
fn fold(lines: Vec<String>) -> ResultOf<String> {
    let mut out = String::new();
    for line in lines {
        if line.contains(['\n', '\r', '\0']) {
            return Err(Problem::Invalid);
        }
        let mut width = 0;
        for c in line.chars() {
            if width + c.len_utf8() > 75 {
                out.push_str("\r\n ");
                width = 1;
            }
            out.push(c);
            width += c.len_utf8();
        }
        out.push_str("\r\n");
    }
    if out.len() > 65536 {
        return Err(Problem::Unsupported);
    }
    Ok(out)
}
fn zone(name: &str) -> ResultOf<TimeZone> {
    if name.len() > 96
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_/+-".contains(&b))
    {
        return Err(Problem::Invalid);
    }
    TimeZone::get(name).map_err(|_| Problem::Invalid)
}
fn suffix(day: bool, tz: &str, dt: DateTime) -> String {
    if day {
        format!(";VALUE=DATE:{}", dt.strftime("%Y%m%d"))
    } else if tz == "UTC" {
        format!(":{}Z", dt.strftime("%Y%m%dT%H%M%S"))
    } else if tz == "floating" {
        format!(":{}", dt.strftime("%Y%m%dT%H%M%S"))
    } else {
        format!(";TZID={tz}:{}", dt.strftime("%Y%m%dT%H%M%S"))
    }
}
impl Draft {
    fn fields(&self) -> ResultOf<Vec<String>> {
        let bad = Problem::Invalid;
        if self.title.trim().is_empty()
            || self.title.chars().count() > 240
            || self.title.contains('\n')
            || self.location.chars().count() > 512
        {
            return Err(bad);
        }
        let tz = if self.zone == "floating" {
            TimeZone::UTC
        } else {
            zone(&self.zone)?
        };
        let parse = |s: &str| -> ResultOf<DateTime> {
            let dt = if self.all_day {
                s.parse::<Date>()
                    .map_err(|_| Problem::Invalid)?
                    .to_datetime(Time::MIN)
            } else {
                s.parse::<DateTime>().map_err(|_| Problem::Invalid)?
            };
            if dt.year() < 1
                || dt.subsec_nanosecond() != 0
                || !self.all_day && tz.to_ambiguous_timestamp(dt).unambiguous().is_err()
            {
                return Err(Problem::Invalid);
            }
            Ok(dt)
        };
        let start = parse(&self.start)?;
        let end = parse(&self.end)?;
        if end <= start || start.duration_until(end).as_secs() > 366 * 86400 {
            return Err(bad);
        }
        let mut lines = vec![
            format!("SUMMARY:{}", escape(self.title.trim())?),
            format!("LOCATION:{}", escape(&self.location)?),
            format!("DESCRIPTION:{}", escape(&self.description)?),
            format!("DTSTART{}", suffix(self.all_day, &self.zone, start)),
            format!("DTEND{}", suffix(self.all_day, &self.zone, end)),
        ];
        if !self.repeat.is_empty() {
            if self.repeat.len() > 1024
                || !self.repeat.starts_with("RRULE:FREQ=")
                || !self.repeat[6..]
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b"=;,+-".contains(&b))
            {
                return Err(bad);
            }
            let mut parts = Vec::new();
            let mut names = HashSet::new();
            for part in self.repeat[6..].split(';') {
                let (key, value) = part.split_once('=').ok_or(Problem::Invalid)?;
                if !names.insert(key)
                    || value.is_empty()
                    || !matches!(
                        key,
                        "FREQ"
                            | "INTERVAL"
                            | "COUNT"
                            | "UNTIL"
                            | "BYDAY"
                            | "BYMONTH"
                            | "BYMONTHDAY"
                            | "BYSETPOS"
                            | "BYYEARDAY"
                            | "BYWEEKNO"
                            | "WKST"
                            | "BYHOUR"
                            | "BYMINUTE"
                            | "BYSECOND"
                    )
                {
                    return Err(bad);
                }
                if self.all_day
                    && (matches!(key, "BYHOUR" | "BYMINUTE" | "BYSECOND")
                        || key == "FREQ"
                            && !matches!(value, "DAILY" | "WEEKLY" | "MONTHLY" | "YEARLY"))
                {
                    return Err(bad);
                }
                if key == "UNTIL" && value.len() == 8 && !self.all_day {
                    let date = Date::strptime("%Y%m%d", value).map_err(|_| Problem::Invalid)?;
                    if date < start.date() {
                        return Err(bad);
                    }
                    let dt = date.at(23, 59, 59, 0);
                    if self.zone == "floating" {
                        parts.push(format!("UNTIL={value}T235959"))
                    } else {
                        let last = tz.to_timestamp(dt).map_err(|_| Problem::Invalid)?;
                        parts.push(format!("UNTIL={}", last.strftime("%Y%m%dT%H%M%SZ")));
                    }
                } else {
                    parts.push(part.to_owned());
                }
            }
            if names.contains("COUNT") && names.contains("UNTIL") {
                return Err(bad);
            }
            let rule = format!("RRULE:{}", parts.join(";"));
            let set = RecurrenceSet::parse_with(
                &format!("{}\n{rule}", lines[3]),
                &Options::default().with_step_budget(10000),
            )
            .map_err(|_| Problem::Invalid)?;
            let limit = start
                .checked_add(jiff::Span::new().days(45))
                .map_err(|_| Problem::Invalid)?;
            let stamp = |dt| {
                parse_dtstart(suffix(self.all_day, &self.zone, dt).trim_start_matches([';', ':']))
                    .map_err(|_| Problem::Invalid)
            };
            let values = set
                .between_limited(&stamp(start)?, &stamp(limit)?, MAX_INSTANCES + 1)
                .map_err(|_| Problem::Invalid)?;
            if values.is_empty() || values.len() > MAX_INSTANCES {
                return Err(bad);
            }
            lines.push(rule);
        }
        Ok(lines)
    }
}

struct Block {
    start: usize,
    end: usize,
    data: Component,
}
pub(crate) struct Document {
    lines: Vec<String>,
    master: Block,
    others: Vec<Block>,
}
fn name(line: &str) -> String {
    line.split([';', ':'])
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}
impl Document {
    pub fn new(uid: &str) -> ResultOf<Self> {
        Self::parse(&format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//OurPanel//Calendar//EN\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        ))
    }
    pub fn parse(raw: &str) -> ResultOf<Self> {
        if raw.len() > 65536 {
            return Err(Problem::Unsupported);
        }
        let mut lines = vec![];
        let mut blocks = vec![];
        let mut active = None;
        let mut alarm = false;
        for line in vparser::Parser::new(raw) {
            let text = line.unfolded().into_owned();
            match text.to_ascii_uppercase().as_str() {
                "BEGIN:VEVENT" if active.is_none() => {
                    active = Some(Block {
                        start: lines.len(),
                        end: 0,
                        data: Component::default(),
                    })
                }
                "END:VEVENT" if !alarm => {
                    let mut block = active.take().ok_or(Problem::Unsupported)?;
                    block.end = lines.len();
                    blocks.push(block);
                }
                "BEGIN:VALARM" if !alarm => alarm = true,
                "END:VALARM" => alarm = false,
                _ if alarm => (),
                _ if matches!(
                    name(&text).as_str(),
                    "ATTENDEE" | "ORGANIZER" | "METHOD" | "EXRULE" | "REQUEST-STATUS"
                ) =>
                {
                    return Err(Problem::Unsupported);
                }
                _ => {
                    if let Some(block) = &mut active {
                        block
                            .data
                            .property(&line)
                            .map_err(|_| Problem::Unsupported)?;
                    }
                }
            }
            lines.push(text);
        }
        let index = blocks
            .iter()
            .position(|b| b.data.original.is_none())
            .ok_or(Problem::Unsupported)?;
        let master = blocks.remove(index);
        if active.is_some()
            || alarm
            || master.data.uid.is_empty()
            || master.data.cancelled
            || blocks
                .iter()
                .any(|b| b.data.uid != master.data.uid || b.data.original.is_none())
            || !lines
                .last()
                .is_some_and(|l| l.eq_ignore_ascii_case("END:VCALENDAR"))
        {
            return Err(Problem::Unsupported);
        }
        Ok(Self {
            lines,
            master,
            others: blocks,
        })
    }
    pub fn uid(&self) -> &str {
        &self.master.data.uid
    }
    pub fn draft(&self, window: &Window) -> ResultOf<Draft> {
        let base = &self.master.data;
        let start = occurrence(base.start.as_ref().ok_or(Problem::Unsupported)?)
            .map_err(|_| Problem::Unsupported)?;
        let length = Length::read(base, window, None).map_err(|_| Problem::Unsupported)?;
        let zone = match &start {
            Occurrence::Floating(_) => "floating".into(),
            Occurrence::Zoned(_) => base
                .start_line
                .split("TZID=")
                .nth(1)
                .and_then(|v| v.split([';', ':']).next())
                .ok_or(Problem::Unsupported)?
                .trim_matches('"')
                .to_owned(),
            _ => "UTC".into(),
        };
        let (all_day, first, last) = match length
            .interval(&start, window)
            .map_err(|_| Problem::Unsupported)?
        {
            When::AllDay(r) => (true, r.start.to_string(), r.end.to_string()),
            When::Timed(r) => {
                let tz = if zone == "floating" {
                    window.zone().clone()
                } else {
                    self::zone(&zone)?
                };
                (
                    false,
                    tz.to_datetime(r.start).to_string(),
                    tz.to_datetime(r.end).to_string(),
                )
            }
        };
        Ok(Draft {
            title: base.title.clone().unwrap_or_default(),
            location: base.location.clone().unwrap_or_default(),
            description: base.description.clone().unwrap_or_default(),
            start: first,
            end: last,
            zone,
            all_day,
            repeat: base
                .rules
                .iter()
                .find(|s| name(s) == "RRULE")
                .cloned()
                .unwrap_or_default(),
        })
    }
    pub fn change(
        mut self,
        draft: Option<&Draft>,
        instance: Option<i64>,
        now: Timestamp,
        window: &Window,
    ) -> ResultOf<Option<String>> {
        if instance.is_none() && draft.is_none() {
            return Ok(None);
        }
        let mut index = None;
        let mut recurrence = None;
        if let Some(key) = instance {
            let base = self.draft(window)?;
            if base.repeat.is_empty()
                || draft.is_some_and(|d| !d.repeat.is_empty() || d.all_day != base.all_day)
            {
                return Err(Problem::Invalid);
            }
            let time = Timestamp::from_second(key).map_err(|_| Problem::Invalid)?;
            let tz = if base.zone == "floating" {
                TimeZone::UTC
            } else {
                zone(&base.zone)?
            };
            recurrence = Some(suffix(base.all_day, &base.zone, tz.to_datetime(time)));
            index = self.others.iter().find(|b| {
                b.data
                    .original
                    .as_ref()
                    .and_then(|o| occurrence(o).ok())
                    .is_some_and(|o| o.key() == key)
            });
        } else if draft.is_some()
            && (!self.others.is_empty()
                || self.master.data.rules.iter().any(|s| name(s) != "RRULE"))
        {
            let base = self.draft(window)?;
            if draft.is_some_and(|d| {
                (if base.all_day {
                    d.start != base.start
                } else {
                    d.start.parse::<DateTime>().ok() != base.start.parse::<DateTime>().ok()
                }) || d.zone != base.zone
                    || d.repeat != base.repeat
                    || d.all_day != base.all_day
            }) {
                return Err(Problem::Exceptions);
            }
        }
        let block = index.unwrap_or(&self.master);
        let mut updated = vec!["BEGIN:VEVENT".to_owned()];
        let mut nested = false;
        for line in &self.lines[block.start + 1..block.end] {
            let key = name(line);
            if key == "BEGIN" {
                nested = true;
            }
            if nested
                || !matches!(
                    key.as_str(),
                    "SUMMARY"
                        | "DESCRIPTION"
                        | "LOCATION"
                        | "DTSTART"
                        | "DTEND"
                        | "DURATION"
                        | "RRULE"
                        | "RECURRENCE-ID"
                        | "DTSTAMP"
                        | "LAST-MODIFIED"
                ) && !(instance.is_some() && matches!(key.as_str(), "EXDATE" | "RDATE"))
            {
                updated.push(line.clone())
            }
            if key == "END" {
                nested = false;
            }
        }
        if let Some(draft) = draft {
            let mut fields = draft.fields()?;
            fields.push(format!("DTSTAMP:{}", now.strftime("%Y%m%dT%H%M%SZ")));
            if let Some(suffix) = &recurrence {
                fields.push(format!("RECURRENCE-ID{suffix}"));
            }
            // Calendar properties precede nested VALARM components.
            updated.splice(1..1, fields);
            updated.push("END:VEVENT".into());
        } else {
            updated.clear();
        }
        if instance.is_none() || index.is_some() {
            self.lines.splice(block.start..=block.end, updated);
        } else {
            self.lines
                .splice(self.lines.len() - 1..self.lines.len() - 1, updated);
        }
        if draft.is_none()
            && let Some(suffix) = recurrence
        {
            let i = self
                .lines
                .iter()
                .position(|s| s == &self.master.data.start_line)
                .ok_or(Problem::Unsupported)?;
            self.lines.insert(i + 1, format!("EXDATE{suffix}"));
        }
        fold(self.lines).map(Some)
    }
}
