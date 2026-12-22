use super::{Database, Error};
use crate::{
    application::sessions::{Device, Key, Record, Revoke, Store},
    identity::{AccountId, Membership, Role, State},
    session::{CHECKPOINT, ORDINARY},
};
use tokio_rusqlite::rusqlite::{self, OptionalExtension, params};
use uuid::Uuid;

fn integer(value: u64) -> rusqlite::Result<i64> {
    i64::try_from(value).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}
fn unsigned(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<u64> {
    let value: i64 = row.get(index)?;
    u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(index, value))
}

fn device(bytes: [u8; 16]) -> rusqlite::Result<Uuid> {
    let id = Uuid::from_bytes(bytes);
    if id.get_variant() != uuid::Variant::RFC4122 || id.get_version() != Some(uuid::Version::Random)
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(id)
}

impl Store for Database {
    type Failure = Error;
    async fn create(&self, account: AccountId, key: Key, now: u64) -> Result<bool, Error> {
        let id = Uuid::new_v4();
        self.write(move |tx| {
            tx.execute(
                "DELETE FROM sessions WHERE last_active < ?1",
                [integer(now.saturating_sub(ORDINARY + CHECKPOINT))?],
            )?;
            Ok(tx.execute(
                "INSERT INTO sessions(token_hash,device,account,created,last_active)
                SELECT ?1,?2,id,?3,?3 FROM accounts WHERE id=?4 AND state='active'",
                params![key.0, id.as_bytes(), integer(now)?, account.bytes()],
            )? == 1)
        })
        .await
    }

    async fn load(&self, key: Key) -> Result<Option<Record>, Error> {
        self.read(move |db| {
            db.query_row(
                "SELECT account,role,role_revision,last_active,device,
                    (SELECT elevation_minutes FROM household WHERE singleton=1) FROM sessions
             JOIN accounts ON accounts.id=sessions.account WHERE token_hash=?1 AND state='active'",
                [key.0],
                |row| {
                    let role = match row.get::<_, String>(1)?.as_str() {
                        "member" => Role::Member,
                        "administrator" => Role::Administrator,
                        _ => return Err(rusqlite::Error::InvalidQuery),
                    };
                    Ok(Record {
                        policy: row
                            .get::<_, Option<u8>>(5)?
                            .map(|minutes| {
                                crate::session::ElevationPolicy::minutes(minutes)
                                    .ok_or(rusqlite::Error::InvalidQuery)
                            })
                            .transpose()?,
                        account: AccountId::from_bytes(row.get(0)?)
                            .ok_or(rusqlite::Error::InvalidQuery)?,
                        membership: Membership {
                            role,
                            state: State::Active,
                        },
                        revision: unsigned(row, 2)?,
                        last_active: unsigned(row, 3)?,
                        device: device(row.get(4)?)?,
                    })
                },
            )
            .optional()
        })
        .await
    }

    async fn rotate(&self, old: Key, new: Key, revision: u64, now: u64) -> Result<bool, Error> {
        self.write(move |tx| {
            Ok(tx.execute(
                "UPDATE sessions SET token_hash=?1,last_active=max(last_active,?2)
             WHERE token_hash=?3 AND role_revision=?4",
                params![new.0, integer(now)?, old.0, integer(revision)?],
            )? == 1)
        })
        .await
    }

    async fn touch(&self, key: Key, now: u64) -> Result<bool, Error> {
        self.write(move |tx| {
            let updated = tx.execute(
                "UPDATE sessions SET last_active=?1 WHERE token_hash=?2 AND last_active<=?3",
                params![
                    integer(now)?,
                    key.0,
                    integer(now.saturating_sub(CHECKPOINT))?
                ],
            )?;
            if updated == 1 {
                return Ok(true);
            }
            tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions WHERE token_hash=?1)",
                [key.0],
                |r| r.get(0),
            )
        })
        .await
    }

    async fn devices(&self, key: Key) -> Result<Vec<Device>, Error> {
        self.read(move |db| {
            let mut stmt = db.prepare(
                "SELECT device,created,last_active,token_hash FROM sessions
                 WHERE account=(SELECT account FROM sessions WHERE token_hash=?1)
                 ORDER BY last_active DESC",
            )?;
            stmt.query_map([key.0], |r| {
                Ok(Device {
                    id: device(r.get(0)?)?,
                    created: unsigned(r, 1)?,
                    last_active: unsigned(r, 2)?,
                    key: Key(r.get(3)?),
                })
            })?
            .collect()
        })
        .await
    }

    async fn revoke(&self, key: Key, scope: Revoke) -> Result<bool, Error> {
        self.write(move |tx| {
            let Some(account) = tx
                .query_row(
                    "SELECT account FROM sessions WHERE token_hash=?1",
                    [key.0],
                    |row| row.get::<_, [u8; 16]>(0),
                )
                .optional()?
            else {
                return Ok(false);
            };
            let removed = match scope {
                Revoke::Current => {
                    tx.execute("DELETE FROM sessions WHERE token_hash=?1", [key.0])?
                }
                Revoke::Device(id) => tx.execute(
                    "DELETE FROM sessions WHERE device=?1 AND account=?2",
                    params![id.as_bytes(), account],
                )?,
                Revoke::Everywhere => {
                    tx.execute("DELETE FROM sessions WHERE account=?1", [account])?
                }
            };
            Ok(removed > 0)
        })
        .await
    }
}
