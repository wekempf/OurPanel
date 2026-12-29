use super::{Database, Error};
use crate::decorations::{Rule, Target};
use serde::Serialize;
use tokio_rusqlite::rusqlite::{self, params};

#[derive(Serialize)]
pub(crate) struct Rules {
    pub revision: i64,
    pub entries: Vec<(i64, Rule)>,
}

#[derive(PartialEq, Eq, Debug)]
pub(crate) enum Saved {
    Ok,
    Conflict,
    Full,
}

impl Database {
    pub(crate) async fn artwork(&self) -> Result<Rules, Error> {
        self.read(|db| {
            let tx = db.unchecked_transaction()?;
            let revision =
                tx.query_row("SELECT revision FROM calendar_art_version", [], |row| {
                    row.get(0)
                })?;
            let entries = tx
                .prepare("SELECT id,rule FROM calendar_art ORDER BY id")?
                .query_map([], |row| {
                    let raw: String = row.get(1)?;
                    let rule =
                        serde_json::from_str(&raw).map_err(|_| rusqlite::Error::InvalidQuery)?;
                    Ok((row.get(0)?, rule))
                })?
                .collect::<rusqlite::Result<_>>()?;
            tx.commit()?;
            Ok(Rules { revision, entries })
        })
        .await
    }

    pub(crate) async fn change_art(
        &self,
        revision: i64,
        id: Option<i64>,
        rule: Option<Rule>,
    ) -> Result<Saved, Error> {
        self.persist_art(revision, id, rule, false).await
    }
    pub(crate) async fn created_icon(&self, series: String, icon: String) -> Result<Saved, Error> {
        let rule = Rule {
            target: Target::Event {
                series,
                occurrence: None,
            },
            art: crate::decorations::Art {
                icon: Some(icon),
                theme: None,
            },
        };
        self.persist_art(self.artwork().await?.revision, None, Some(rule), true)
            .await
    }
    async fn persist_art(
        &self,
        revision: i64,
        id: Option<i64>,
        rule: Option<Rule>,
        created: bool,
    ) -> Result<Saved, Error> {
        self.write(move |tx| {
            let current: i64 =
                tx.query_row("SELECT revision FROM calendar_art_version", [], |r| {
                    r.get(0)
                })?;
            if current != revision {
                return Ok(Saved::Conflict);
            }
            if !created
                && let Some(Target::Event { series, occurrence }) = rule.as_ref().map(|r| &r.target)
            {
                // Only events from the current household feed are valid targets.
                let found: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM calendar_cache c, json_each(c.events) e
                     WHERE json_extract(e.value,'$.series')=?1
                     AND (?2 IS NULL OR json_extract(e.value,'$.occurrence')=?2))",
                    params![series, occurrence],
                    |r| r.get(0),
                )?;
                if !found {
                    return Ok(Saved::Conflict);
                }
            }
            if let Some(id) = id {
                if tx.execute("DELETE FROM calendar_art WHERE id=?1", [id])? != 1 {
                    return Ok(Saved::Conflict);
                }
            } else if tx.query_row("SELECT count(*)>=256 FROM calendar_art", [], |r| {
                r.get::<_, bool>(0)
            })? {
                return Ok(Saved::Full);
            }
            if let Some(rule) = rule {
                let data =
                    serde_json::to_string(&rule).map_err(|_| rusqlite::Error::InvalidQuery)?;
                tx.execute("INSERT INTO calendar_art(rule) VALUES(?1)", [data])?;
            }
            tx.execute("UPDATE calendar_art_version SET revision=revision+1", [])?;
            Ok(Saved::Ok)
        })
        .await
    }
}
