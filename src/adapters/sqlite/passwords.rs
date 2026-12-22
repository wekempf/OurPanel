use super::Database;
use crate::{
    adapters::passwords::{Bucket, Outcome, Verifier},
    application::passwords::{Admission, Attempt, Error, Passwords},
    identity::{AccountId, Username},
    password::{Failures, WINDOW},
};
use tokio_rusqlite::rusqlite::{self, Connection, OptionalExtension, params};

fn storage(error: super::Error) -> Error {
    match error {
        super::Error::AtCapacity => Error::Busy,
        _ => Error::Unavailable,
    }
}
fn counters(db: &Connection, attempt: &Attempt) -> rusqlite::Result<[Option<Failures>; 2]> {
    let account = attempt.account.map(AccountId::bytes);
    let targets = [
        account
            .as_ref()
            .map_or(attempt.unknown.0.as_slice(), |id| id.as_slice()),
        &attempt.source.0,
    ];
    let mut counters = [None; 2];
    for (counter, key) in counters.iter_mut().zip(targets) {
        *counter = db
            .query_row(
                "SELECT failures,last_failure FROM password_failures WHERE bucket=?1",
                [key],
                |r| {
                    Ok(Failures {
                        count: r.get(0)?,
                        last: r.get(1)?,
                    })
                },
            )
            .optional()?;
    }
    Ok(counters)
}
fn delayed(counters: [Option<Failures>; 2], now: i64) -> bool {
    counters.into_iter().flatten().any(|c| c.remaining(now) > 0)
}

impl Passwords for Database {
    async fn admit(
        &self,
        name: Username,
        unknown: Bucket,
        source: Bucket,
        now: i64,
    ) -> Result<Admission, Error> {
        self.read(move |db| {
            let candidate = db
                .query_row(
                    "SELECT a.id,p.revision,p.verifier FROM accounts a LEFT JOIN passwords p
                 ON p.account=a.id AND a.state='active' WHERE a.username=?1",
                    [name.as_str()],
                    |row| {
                        let id = AccountId::from_bytes(row.get(0)?)
                            .ok_or(rusqlite::Error::InvalidQuery)?;
                        Ok((
                            Some(id),
                            row.get(1)?,
                            row.get::<_, Option<String>>(2)?.map(Verifier),
                        ))
                    },
                )
                .optional()?
                .unwrap_or_default();
            let (account, revision, verifier) = candidate;
            let attempt = Attempt {
                account,
                unknown,
                source,
                revision,
            };
            if delayed(counters(db, &attempt)?, now) {
                return Ok(Admission::Delayed);
            }
            Ok(Admission::Allowed(attempt, verifier))
        })
        .await
        .map_err(storage)
    }

    async fn finish(
        &self,
        attempt: Attempt,
        outcome: Outcome,
        now: i64,
    ) -> Result<AccountId, Error> {
        self.write(move |tx| {
            let counts = counters(tx, &attempt)?;
            if delayed(counts, now) {
                return Ok(None);
            }
            if matches!(outcome, Outcome::Rejected) {
                tx.execute(
                    "DELETE FROM password_failures WHERE last_failure<=?1",
                    [now.saturating_sub(WINDOW)],
                )?;
                let id = attempt.account.map(AccountId::bytes);
                let account = id
                    .as_ref()
                    .map_or(attempt.unknown.0.as_slice(), |id| id.as_slice());
                for (bucket, previous) in [account, &attempt.source.0].into_iter().zip(counts) {
                    let failure = Failures::next(previous, now);
                    tx.execute(
                        "INSERT INTO password_failures VALUES(?1,?2,?3)
                         ON CONFLICT(bucket) DO UPDATE SET failures=excluded.failures,
                            last_failure=excluded.last_failure",
                        params![bucket, failure.count, failure.last],
                    )?;
                }
                return Ok(None);
            }
            let (Some(id), Some(revision)) = (attempt.account, attempt.revision) else {
                return Ok(None);
            };
            let valid: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM passwords p JOIN accounts a ON a.id=p.account
                    WHERE a.id=?1 AND a.state='active' AND p.revision=?2)",
                params![id.bytes(), revision],
                |r| r.get(0),
            )?;
            if !valid {
                return Ok(None);
            }
            if let Outcome::Upgrade(verifier) = outcome {
                tx.execute(
                    "UPDATE passwords SET verifier=?1,revision=randomblob(16) WHERE account=?2",
                    params![verifier.0, id.bytes()],
                )?;
            }
            tx.execute(
                "DELETE FROM password_failures WHERE bucket=?1",
                [id.bytes()],
            )?;
            Ok(Some(id))
        })
        .await
        .map_err(storage)?
        .ok_or(Error::Denied)
    }

    async fn has_password(&self, id: AccountId) -> Result<bool, Error> {
        self.read(move |db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM passwords WHERE account=?1)",
                [id.bytes()],
                |row| row.get(0),
            )
        })
        .await
        .map_err(storage)
    }

    async fn set_password(&self, id: AccountId, verifier: Verifier) -> Result<(), Error> {
        let changed = self
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO passwords(account,verifier)
                 SELECT id,?2 FROM accounts WHERE id=?1 AND state='active'
                 ON CONFLICT(account) DO UPDATE SET verifier=excluded.verifier,
                    revision=randomblob(16)",
                    params![id.bytes(), verifier.0],
                )
            })
            .await
            .map_err(storage)?;
        if changed == 1 {
            Ok(())
        } else {
            Err(Error::Denied)
        }
    }
}
