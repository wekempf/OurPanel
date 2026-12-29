use super::{Database, Error};
use crate::application::connection::{Connections, Selection, Snapshot};
use tokio_rusqlite::rusqlite::{self, params};
use uuid::Uuid;

fn id(bytes: Vec<u8>) -> rusqlite::Result<Uuid> {
    Uuid::from_slice(&bytes).map_err(|_| rusqlite::Error::InvalidQuery)
}

impl Connections for Database {
    type Error = Error;

    async fn snapshot(&self) -> Result<Snapshot, Error> {
        self.read(|db| {
            db.query_row(
                "SELECT revision,secret,reference,name FROM calendar_connection WHERE singleton=1",
                [],
                |row| {
                    let selection = match row.get::<_, Option<Vec<u8>>>(1)? {
                        Some(bytes) => Some(Selection {
                            secret: id(bytes)?,
                            reference: row.get(2)?,
                            name: row.get(3)?,
                        }),
                        None => None,
                    };
                    Ok(Snapshot {
                        revision: row.get(0)?,
                        selection,
                    })
                },
            )
        })
        .await
    }

    async fn reserve(&self, candidate: Uuid) -> Result<(), Error> {
        self.write(move |tx| {
            let count = tx.execute("INSERT INTO calendar_cleanup(secret,eligible) SELECT ?1,unixepoch()+3600 WHERE NOT EXISTS (SELECT 1 FROM calendar_connection WHERE secret=?1) AND NOT EXISTS (SELECT 1 FROM personal_icloud WHERE secret=?1)", [candidate.as_bytes()])?;
            if count != 1 { return Err(rusqlite::Error::InvalidQuery); }
            Ok(())
        }).await
    }

    async fn replace(&self, expected: i64, next: Option<Selection>) -> Result<bool, Error> {
        self.write(move |tx| {
            let (revision,old): (i64,Option<Vec<u8>>) = tx.query_row("SELECT revision,secret FROM calendar_connection WHERE singleton=1",[],|row|Ok((row.get(0)?,row.get(1)?)))?;
            if revision != expected { return Ok(false); }
            if let Some(selection) = &next {
                // Never activate a secret that a cleanup worker can already delete.
                if tx.execute("DELETE FROM calendar_cleanup WHERE secret=?1 AND eligible>unixepoch()", [selection.secret.as_bytes()])? != 1 { return Ok(false); }
            }
            if let Some(bytes) = old {
                tx.execute("INSERT INTO calendar_cleanup(secret,eligible) VALUES(?1,0)", [bytes])?;
            }
            tx.execute("UPDATE calendar_connection SET revision=revision+1,secret=?1,reference=?2,name=?3 WHERE singleton=1",params![next.as_ref().map(|s|s.secret.as_bytes()),next.as_ref().map(|s|&s.reference),next.as_ref().map(|s|&s.name)])?;
            Ok(true)
        }).await
    }

    async fn retired(&self) -> Result<Vec<Uuid>, Error> {
        self.write(|db| {
            // Once claimed, a candidate stays ineligible for activation even
            // if the host clock moves backwards during the network request.
            let mut query = db.prepare("UPDATE calendar_cleanup SET eligible=0 WHERE secret IN (SELECT secret FROM calendar_cleanup WHERE eligible<=unixepoch() ORDER BY eligible LIMIT 16) RETURNING secret")?;
            query.query_map([], |row|id(row.get(0)?))?.collect()
        }).await
    }

    async fn forget(&self, secret: Uuid) -> Result<(), Error> {
        self.write(move |tx| {
            tx.execute(
                "DELETE FROM calendar_cleanup WHERE secret=?1 AND eligible<=unixepoch()",
                [secret.as_bytes()],
            )?;
            Ok(())
        })
        .await
    }
}
