use super::{Database, Error};
use crate::application::feed::{Cached, Period, Refresh};
use tokio_rusqlite::rusqlite::{OptionalExtension, params};

impl Database {
    pub async fn cached(&self, period: &Period) -> Result<Option<Cached>, Error> {
        let key = period.clone();
        self.read(move |db| db.query_row(
            "SELECT c.revision,events,successful,attempted,outcome FROM calendar_connection c
             LEFT JOIN calendar_cache r ON r.revision=c.revision AND first=?1 AND until=?2 AND zone=?3
             WHERE singleton=1 AND secret IS NOT NULL",
            params![key.first.to_string(),key.until.to_string(),key.zone],
            |row|Ok(Cached{revision:row.get(0)?,events:row.get(1)?,successful:row.get(2)?,attempted:row.get(3)?,outcome:row.get(4)?})
        ).optional()).await
    }

    pub async fn cache_periods(&self) -> Result<Vec<Period>, Error> {
        self.read(|db| {
            let mut query = db.prepare(
                "SELECT first,until,zone FROM calendar_cache ORDER BY attempted DESC LIMIT 4",
            )?;
            let values = query.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            values
                .map(|row| {
                    let (first, until, zone) = row?;
                    Period::parse(&first, &until, zone)
                        .ok_or(tokio_rusqlite::rusqlite::Error::InvalidQuery)
                })
                .collect()
        })
        .await
    }

    /// A series mutation can affect any window or time zone. Expire the
    /// refresh deadline, but retain the last good projection during outages.
    pub async fn expire_calendar_windows(&self, revision: i64) -> Result<(), Error> {
        self.write(move |tx| {
            tx.execute(
                "UPDATE calendar_cache SET attempted=0 WHERE revision=?1",
                [revision],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn save_refresh(
        &self,
        period: Period,
        revision: i64,
        at: i64,
        refresh: Refresh,
    ) -> Result<(), Error> {
        let (outcome, events) = match refresh {
            Refresh::Complete(data) => ("fresh", Some(data)),
            Refresh::Incomplete(data) => ("incomplete", Some(data)),
            Refresh::Failed => ("failed", None),
            Refresh::Authentication => ("authentication", None),
        };
        self.write(move |tx| {
            // The same transaction checks for a switch and replaces the full
            // window. Only a complete read may delete previously good entries.
            tx.execute("INSERT INTO calendar_cache(revision,first,until,zone,events,successful,attempted,outcome)
                SELECT revision,?2,?3,?4,coalesce(?5,'[]'),CASE WHEN ?7='fresh' THEN ?6 END,?6,?7
                FROM calendar_connection WHERE revision=?1 AND secret IS NOT NULL
                ON CONFLICT(first,until,zone) DO UPDATE SET
                    events=CASE WHEN excluded.outcome='fresh' OR (excluded.outcome='incomplete' AND successful IS NULL) THEN excluded.events ELSE events END,
                    successful=coalesce(excluded.successful,successful),attempted=excluded.attempted,outcome=excluded.outcome",
                params![revision,period.first.to_string(),period.until.to_string(),period.zone,events,at,outcome])?;
            tx.execute("DELETE FROM calendar_cache WHERE rowid NOT IN (SELECT rowid FROM calendar_cache ORDER BY attempted DESC,rowid DESC LIMIT 12)",[])?;
            Ok(())
        }).await
    }
}
