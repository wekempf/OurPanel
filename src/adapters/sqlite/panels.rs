use super::Database;
use crate::{
    application::{
        panels::{Error, Panel, Panels},
        sessions::Token,
    },
    identity::DisplayName,
};
use tokio_rusqlite::rusqlite::{self, OptionalExtension, params};
use uuid::Uuid;

impl Panels for Database {
    async fn designate(
        &self,
        current: Option<&Token>,
        name: Option<DisplayName>,
        now: i64,
    ) -> Result<Token, Error> {
        let previous = current.map(|token| token.key().0);
        let token = Token::generate().map_err(|_| Error::Unavailable)?;
        let key = token.key();
        let id = Uuid::new_v4();
        let changed = self
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO panels(id,token_hash,name,registered) SELECT ?1,?2,?3,?4
             WHERE NOT EXISTS(SELECT 1 FROM panels WHERE token_hash=?5)",
                    params![
                        id.as_bytes(),
                        key.0,
                        name.as_ref().map(DisplayName::as_str),
                        now,
                        previous
                    ],
                )
            })
            .await
            .map_err(|_| Error::Unavailable)?;
        if changed == 1 {
            Ok(token)
        } else {
            Err(Error::AlreadyRegistered)
        }
    }
    async fn panel(&self, token: &Token) -> Result<Option<Uuid>, Error> {
        let key = token.key();
        self.read(move |db| {
            db.query_row(
                "SELECT id FROM panels WHERE token_hash=?1",
                [key.0],
                |row| Ok(Uuid::from_bytes(row.get(0)?)),
            )
            .optional()
        })
        .await
        .map_err(|_| Error::Unavailable)
    }
    async fn panels(&self) -> Result<Vec<Panel>, Error> {
        self.read(|db| {
            db.prepare("SELECT id,name,registered FROM panels ORDER BY registered,id")?
                .query_map([], |row| {
                    let name = row
                        .get::<_, Option<String>>(1)?
                        .map(DisplayName::new)
                        .transpose()
                        .map_err(|_| rusqlite::Error::InvalidQuery)?;
                    Ok(Panel {
                        id: Uuid::from_bytes(row.get(0)?),
                        name,
                        registered: row.get(2)?,
                    })
                })?
                .collect()
        })
        .await
        .map_err(|_| Error::Unavailable)
    }
    async fn revoke_panel(&self, id: Uuid) -> Result<(), Error> {
        self.write(move |tx| tx.execute("DELETE FROM panels WHERE id=?1", [id.as_bytes()]))
            .await
            .map_err(|_| Error::Unavailable)?;
        Ok(())
    }
}
