use super::{Invalid, Parsed};

/// Describe the series, never infer a schedule from matching titles.
pub(super) fn describe(lines: &[String]) -> Parsed<String> {
    let Some(rule) = lines
        .iter()
        .find(|s| s.to_ascii_uppercase().starts_with("RRULE:"))
    else {
        return Ok("Repeats on selected dates".into());
    };
    let upper = rule[6..].to_ascii_uppercase();
    let field = |key: &str| {
        upper
            .split(';')
            .filter_map(|s| s.split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    };
    let unit = match field("FREQ") {
        Some("SECONDLY") => "second",
        Some("MINUTELY") => "minute",
        Some("HOURLY") => "hour",
        Some("DAILY") => "day",
        Some("WEEKLY") => "week",
        Some("MONTHLY") => "month",
        Some("YEARLY") => "year",
        _ => return Err(Invalid::Rule),
    };
    let interval = field("INTERVAL")
        .unwrap_or("1")
        .parse::<u32>()
        .map_err(|_| Invalid::Rule)?;
    let mut summary = if interval == 1 {
        format!("Every {unit}")
    } else {
        format!("Every {interval} {unit}s")
    };
    if let Some(days) = field("BYDAY") {
        let labels = days.split(',').map(weekday).collect::<Parsed<Vec<_>>>()?;
        summary.push_str(" on ");
        summary.push_str(&labels.join(", "));
    }
    if let Some(days) = field("BYMONTHDAY") {
        summary.push_str(" on day ");
        summary.push_str(days);
    }
    for (key, label) in [
        ("BYHOUR", "hours"),
        ("BYMINUTE", "minutes"),
        ("BYSECOND", "seconds"),
        ("BYMONTH", "months"),
        ("BYWEEKNO", "weeks"),
        ("BYYEARDAY", "days of year"),
        ("BYSETPOS", "positions"),
        ("UNTIL", "until"),
    ] {
        if let Some(value) = field(key) {
            summary.push_str(&format!(" · {label} {value}"));
        }
    }
    if let Some(count) = field("COUNT") {
        summary.push_str(&format!(" · {count} occurrences"));
    }
    Ok(summary)
}

fn weekday(value: &str) -> Parsed<String> {
    let (index, day) = value
        .split_at_checked(value.len().saturating_sub(2))
        .ok_or(Invalid::Rule)?;
    let day = match day {
        "MO" => "Monday",
        "TU" => "Tuesday",
        "WE" => "Wednesday",
        "TH" => "Thursday",
        "FR" => "Friday",
        "SA" => "Saturday",
        "SU" => "Sunday",
        _ => return Err(Invalid::Rule),
    };
    Ok(match index {
        "" => day.into(),
        "1" => format!("the first {day}"),
        "2" => format!("the second {day}"),
        "3" => format!("the third {day}"),
        "4" => format!("the fourth {day}"),
        "-1" => format!("the last {day}"),
        n => format!("{day} number {n}"),
    })
}
