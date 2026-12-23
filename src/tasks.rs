//! Household tasks use civil dates. A chore has only one outstanding occurrence;
//! finishing late skips missed dates rather than creating a backlog.
use jiff::{ToSpan, civil::Date};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    Once,
    Daily,
    Weekly,
    Monthly,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Invalid {
    Title,
    Assignee,
    Date,
    MissingDate,
    EndOfCalendar,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Schedule(Kind);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Once(Option<Date>),
    Daily(Date),
    Weekly(Date),
    Monthly { due: Date, anchor: i8 },
}
impl Schedule {
    pub fn new(due: Option<Date>, repeat: Repeat) -> Result<Self, Invalid> {
        if due.is_some_and(|date| date.year() < 1) {
            return Err(Invalid::Date);
        }
        Ok(Self(match (repeat, due) {
            (Repeat::Once, date) => Kind::Once(date),
            (Repeat::Daily, Some(date)) => Kind::Daily(date),
            (Repeat::Weekly, Some(date)) => Kind::Weekly(date),
            (Repeat::Monthly, Some(due)) => Kind::Monthly {
                due,
                anchor: due.day(),
            },
            (_, None) => return Err(Invalid::MissingDate),
        }))
    }
    pub(crate) fn restore(
        due: Option<Date>,
        repeat: Repeat,
        anchor: Option<i8>,
    ) -> Result<Self, Invalid> {
        let schedule = Self::new(due, repeat)?;
        match (schedule.0, anchor) {
            (Kind::Monthly { due, .. }, Some(day))
                if (1..=31).contains(&day) && due.day() == day.min(due.days_in_month()) =>
            {
                Ok(Self(Kind::Monthly { due, anchor: day }))
            }
            (Kind::Monthly { .. }, _) | (_, Some(_)) => Err(Invalid::Date),
            _ => Ok(schedule),
        }
    }
    pub fn due(self) -> Option<Date> {
        match self.0 {
            Kind::Once(date) => date,
            Kind::Daily(date) | Kind::Weekly(date) | Kind::Monthly { due: date, .. } => Some(date),
        }
    }
    pub fn repeat(self) -> Repeat {
        match self.0 {
            Kind::Once(_) => Repeat::Once,
            Kind::Daily(_) => Repeat::Daily,
            Kind::Weekly(_) => Repeat::Weekly,
            Kind::Monthly { .. } => Repeat::Monthly,
        }
    }
    pub(crate) fn anchor(self) -> Option<i8> {
        if let Kind::Monthly { anchor, .. } = self.0 {
            Some(anchor)
        } else {
            None
        }
    }
    pub fn next(self, today: Date) -> Result<Option<Self>, Invalid> {
        let end = |_| Invalid::EndOfCalendar;
        Ok(Some(Self(match self.0 {
            Kind::Once(_) => return Ok(None),
            Kind::Daily(due) => Kind::Daily(due.max(today).tomorrow().map_err(end)?),
            Kind::Weekly(due) => {
                let elapsed = due.duration_until(today.max(due)).as_secs() / 86400;
                Kind::Weekly(
                    due.checked_add(((elapsed / 7 + 1) * 7).days())
                        .map_err(end)?,
                )
            }
            Kind::Monthly { due, anchor } => {
                let cutoff = due.max(today);
                let mut month = cutoff.first_of_month();
                if anchor.min(month.days_in_month()) <= cutoff.day() {
                    month = month.checked_add(1.month()).map_err(end)?;
                }
                Kind::Monthly {
                    due: month
                        .with()
                        .day(anchor.min(month.days_in_month()))
                        .build()
                        .map_err(end)?,
                    anchor,
                }
            }
        })))
    }
}

pub struct Task {
    title: String,
    assignee: Option<String>,
    pub schedule: Schedule,
}
impl Task {
    pub fn new(title: &str, assignee: &str, schedule: Schedule) -> Result<Self, Invalid> {
        let title = title.trim();
        let assignee = assignee.trim();
        if title.is_empty() || title.chars().count() > 120 || title.chars().any(char::is_control) {
            return Err(Invalid::Title);
        }
        if assignee.chars().count() > 40 || assignee.chars().any(char::is_control) {
            return Err(Invalid::Assignee);
        }
        Ok(Self {
            title: title.into(),
            assignee: (!assignee.is_empty()).then(|| assignee.into()),
            schedule,
        })
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn assignee(&self) -> Option<&str> {
        self.assignee.as_deref()
    }
}

#[cfg(test)]
mod tests;
