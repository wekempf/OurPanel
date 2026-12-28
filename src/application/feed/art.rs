use super::{Item, Period, View};
use crate::decorations::{self, Days, Invalid, Rule};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use std::ops::Range;

impl Item {
    fn dates(&self, zone: &TimeZone) -> Option<Range<Date>> {
        if self.all_day {
            return Some(self.start.parse().ok()?..self.end.parse().ok()?);
        }
        let first = zone
            .to_datetime(self.start.parse::<Timestamp>().ok()?)
            .date();
        let last = zone
            .to_datetime(
                self.end
                    .parse::<Timestamp>()
                    .ok()?
                    .checked_sub(jiff::SignedDuration::from_nanos(1))
                    .ok()?,
            )
            .date();
        Some(first..last.max(first).tomorrow().ok()?)
    }
}

impl View {
    pub(crate) fn decorate(&mut self, period: &Period, rules: &[Rule]) -> Result<(), Invalid> {
        let mut days = decorations::scheduled(rules, period.first..period.until);
        self.suggestions(period, rules, &mut days)?;
        self.days = Some(days);
        Ok(())
    }

    fn suggestions(
        &mut self,
        period: &Period,
        rules: &[Rule],
        days: &mut Days,
    ) -> Result<(), Invalid> {
        let zone = TimeZone::get(&period.zone).map_err(|_| Invalid::Date)?;
        // Don't reorder the feed itself. Tie-break on stable provider identity,
        // never REPORT order, translated labels or a mutable event title.
        let mut candidates = Vec::new();
        for event in &mut self.events {
            let Some(series) = event.series.as_deref() else {
                continue;
            };
            let art = event.artwork.take().unwrap_or_else(|| {
                decorations::event_art(rules, series, event.occurrence.as_deref())
            });
            if art.theme.is_none() && art.icon.is_none() {
                continue;
            }
            event.artwork = Some(art);
            candidates.push(event);
        }
        candidates.sort_by(|a, b| {
            b.all_day
                .cmp(&a.all_day)
                .then_with(|| a.start.cmp(&b.start))
                .then_with(|| a.series.cmp(&b.series))
                .then_with(|| a.occurrence.cmp(&b.occurrence))
        });
        for item in candidates {
            if let Some(range) = item.dates(&zone)
                && let Some(art) = &item.artwork
            {
                decorations::suggest(
                    days,
                    range.start.max(period.first),
                    range.end.min(period.until),
                    art,
                );
            }
        }
        Ok(())
    }
}
