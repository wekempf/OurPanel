use super::Database;
use crate::{
    application::passkeys::{Credential, Error, Label, Metadata, Methods, Registered, Store},
    identity::AccountId,
};
use tokio_rusqlite::rusqlite::{self, Connection, params};

fn storage(error: super::Error) -> Error {
    match error {
        super::Error::Sqlite(Some(rusqlite::ErrorCode::ConstraintViolation)) => Error::Duplicate,
        super::Error::AtCapacity => Error::Capacity,
        _ => Error::Unavailable,
    }
}
fn changed(count: usize) -> Result<(), Error> {
    if count == 1 {
        Ok(())
    } else {
        Err(Error::Rejected)
    }
}

pub(super) fn insert(
    tx: &Connection,
    key: Registered,
    label: Label,
    now: i64,
) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO passkeys(id,account,label,credential,created)
         SELECT ?1,id,?3,?4,?5 FROM accounts WHERE id=?2 AND state='active'",
        params![
            key.credential.id,
            key.owner.bytes(),
            label.as_str(),
            key.credential.data,
            now
        ],
    )
}
impl Store for Database {
    async fn list_passkeys(&self, owner: AccountId) -> Result<Vec<Metadata>, Error> {
        self.read(move|db|{
            db.prepare("SELECT id,label,created,last_used FROM passkeys WHERE account=?1 ORDER BY created,label")?
              .query_map([owner.bytes()],|row|{
                  Ok(Metadata{
                      id:row.get(0)?,
                      label:Label::new(&row.get::<_,String>(1)?).map_err(|_|rusqlite::Error::InvalidQuery)?,
                      created:row.get(2)?,last_used:row.get(3)?,
                  })
              })?.collect()
        }).await.map_err(storage)
    }
    async fn credentials(&self, owner: AccountId) -> Result<Vec<Credential>, Error> {
        self.read(move |db| {
            db.prepare(
                "SELECT p.id,p.credential FROM passkeys p JOIN accounts a ON a.id=p.account
                        WHERE a.id=?1 AND a.state='active'",
            )?
            .query_map([owner.bytes()], |row| {
                Ok(Credential {
                    id: row.get(0)?,
                    data: row.get(1)?,
                })
            })?
            .collect()
        })
        .await
        .map_err(storage)
    }
    async fn add_passkey(&self, key: Registered, label: Label, now: i64) -> Result<(), Error> {
        changed(
            self.write(move |tx| insert(tx, key, label, now))
                .await
                .map_err(storage)?,
        )
    }
    async fn mark_used(
        &self,
        owner: AccountId,
        previous: Credential,
        updated: Credential,
        now: i64,
    ) -> Result<(), Error> {
        if previous.id != updated.id {
            return Err(Error::Rejected);
        }
        let count = self
            .write(move |tx| {
                tx.execute(
                    "UPDATE passkeys SET credential=?1,last_used=max(coalesce(last_used,0),?2)
                 WHERE id=?3 AND account=?4 AND credential=?5
                 AND EXISTS(SELECT 1 FROM accounts WHERE id=?4 AND state='active')",
                    params![updated.data, now, previous.id, owner.bytes(), previous.data],
                )
            })
            .await
            .map_err(storage)?;
        changed(count)
    }
    async fn rename_passkey(
        &self,
        owner: AccountId,
        id: Vec<u8>,
        label: Label,
    ) -> Result<(), Error> {
        let count = self
            .write(move |tx| {
                tx.execute(
                    "UPDATE passkeys SET label=?1 WHERE account=?2 AND id=?3",
                    params![label.as_str(), owner.bytes(), id],
                )
            })
            .await
            .map_err(storage)?;
        changed(count)
    }
    async fn remove_passkey(
        &self,
        owner: AccountId,
        id: Vec<u8>,
        methods: Methods,
    ) -> Result<(), Error> {
        self.write(move |tx| {
            let account = owner.bytes();
            let (password, others): (bool, u32) = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM passwords WHERE account=?1),
                 (SELECT count(*) FROM passkeys WHERE account=?1 AND id<>?2)",
                params![account, id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let current: bool = tx.query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM household WHERE methods<>?1)",
                [super::setup::method_name(methods)],
                |row| row.get(0),
            )?;
            if !current || !methods.permits(password, others as usize) {
                return Ok(Err(Error::LastMethod));
            }
            let count = tx.execute(
                "DELETE FROM passkeys WHERE account=?1 AND id=?2",
                params![account, id],
            )?;
            Ok(changed(count))
        })
        .await
        .map_err(storage)?
    }
}
