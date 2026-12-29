use super::{Database, Error};
use serde::Serialize;
use std::collections::BTreeMap;
use tokio_rusqlite::rusqlite::{OptionalExtension, params};
use uuid::Uuid;

pub(crate) type Owner = Option<[u8; 16]>;
#[derive(Serialize)]
pub(crate) struct Calendar {
    pub id: String,
    pub name: String,
    pub shared: bool,
    pub mine: bool,
    pub writable: bool,
}
pub(crate) struct Resource {
    pub calendar: String,
    pub series: String,
    pub version: String,
    pub data: String,
    pub icons: BTreeMap<String, String>,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Saved {
    Ok,
    Conflict,
    Full,
    Denied,
}
impl Database {
    pub(crate) async fn calendars(&self, user: Owner, panel: bool) -> Result<Vec<Calendar>, Error> {
        self.read(move |db| {
            let mut query = db.prepare(
                "SELECT id,name,shared,coalesce(owner=?1,0) FROM local_calendars
                 WHERE (shared=1 OR owner=?1) AND (owner IS NULL OR owner IN (SELECT id FROM accounts WHERE state='active')) ORDER BY owner IS NOT NULL,name,id",
            )?;
            query
                .query_map([user], |r| {
                    let id: String = r.get(0)?;
                    let mine: bool = r.get(3)?;
                    Ok(Calendar {
                        writable: mine || id == "family" && (user.is_some() || panel),
                        id,
                        name: r.get(1)?,
                        shared: r.get(2)?,
                        mine,
                    })
                })?
                .collect()
        })
        .await
    }
    pub(crate) async fn personal(
        &self,
        user: [u8; 16],
        id: Option<String>,
        name: String,
        shared: bool,
    ) -> Result<Saved, Error> {
        self.write(move |tx| {
            if let Some(id) = id {
                if tx.execute(
                    "UPDATE local_calendars SET name=?1,shared=?2 WHERE id=?3 AND owner=?4",
                    params![name, shared, id, user],
                )? != 1
                {
                    return Ok(Saved::Denied);
                }
            } else {
                if tx.query_row("SELECT (SELECT count(*) FROM local_calendars)+(SELECT count(*) FROM selected_icloud)", [], |r| {
                    r.get::<_, i64>(0)
                })? >= 23
                {
                    return Ok(Saved::Full);
                }
                tx.execute(
                    "INSERT INTO local_calendars VALUES (?1,?2,?3,?4)",
                    params![Uuid::new_v4().to_string(), user, name, shared],
                )?;
            }
            Ok(Saved::Ok)
        })
        .await
    }
    pub(crate) async fn local_events(
        &self,
        user: Owner,
        key: Option<String>,
    ) -> Result<Vec<Resource>, Error> {
        self.read(move |db| {
            let mut query = db.prepare(
                "SELECT calendar,series,version,resource,icons FROM local_events
                 JOIN local_calendars ON calendar=id
                 WHERE (shared=1 OR owner=?1) AND (owner IS NULL OR owner IN (SELECT id FROM accounts WHERE state='active')) AND (?2 IS NULL OR series=?2)",
            )?;
            query
                .query_map(params![user, key], |row| {
                    let raw: String = row.get(4)?;
                    Ok(Resource {
                        calendar: row.get(0)?,
                        series: row.get(1)?,
                        version: row.get(2)?,
                        data: row.get(3)?,
                        icons: serde_json::from_str(&raw)
                            .map_err(|_| tokio_rusqlite::rusqlite::Error::InvalidQuery)?,
                    })
                })?
                .collect()
        })
        .await
    }
    pub(crate) async fn save_event(
        &self,
        user: Owner,
        panel: bool,
        entry: Resource,
        expected: Option<String>,
        remove: bool,
    ) -> Result<Saved, Error> {
        self.write(move |tx| {
            let editable = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM local_calendars WHERE id=?3 AND
                 (owner=?1 OR (owner IS NULL AND (?1 IS NOT NULL OR
                  (?2 AND NOT EXISTS(SELECT 1 FROM calendar_connection WHERE secret IS NOT NULL))))))",
                params![user,panel,entry.calendar], |r| r.get::<_,bool>(0),
            )?;
            if !editable { return Ok(Saved::Denied); }
            let current: Option<String> = tx.query_row(
                "SELECT version FROM local_events WHERE series=?1 AND calendar=?2",
                params![entry.series,entry.calendar], |r| r.get(0),
            ).optional()?;
            if current != expected || remove && current.is_none() { return Ok(Saved::Conflict); }
            if remove {
                tx.execute("DELETE FROM local_events WHERE series=?1",[entry.series])?;
            } else {
                let (count,size): (i64,i64) = tx.query_row(
                    "SELECT count(*),coalesce(sum(length(CAST(resource AS BLOB))),0)
                     FROM local_events WHERE series<>?1", [&entry.series], |r| Ok((r.get(0)?,r.get(1)?)),
                )?;
                if count >= 2048 || size + entry.data.len() as i64 > 4*1024*1024 { return Ok(Saved::Full); }
                let icons = serde_json::to_string(&entry.icons).map_err(|_|tokio_rusqlite::rusqlite::Error::InvalidQuery)?;
                tx.execute(
                    "INSERT INTO local_events VALUES(?1,?2,?3,?4,?5) ON CONFLICT(series)
                     DO UPDATE SET resource=excluded.resource,version=excluded.version,icons=excluded.icons",
                    params![entry.calendar,entry.series,entry.data,entry.version,icons],
                )?;
            }
            Ok(Saved::Ok)
        }).await
    }
}
