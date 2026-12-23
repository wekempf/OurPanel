use super::{Database, Error};
use crate::identity::AccountId;
use tokio_rusqlite::rusqlite::{OptionalExtension, params};
use uuid::Uuid;

impl Database {
    pub(crate) async fn picture_revision(&self, id: AccountId) -> Result<Option<String>, Error> {
        self.read(move |db| {
            db.query_row(
                "SELECT revision FROM profile_pictures WHERE account=?1",
                [id.bytes()],
                |row| row.get(0),
            )
            .optional()
        })
        .await
    }
    pub(crate) async fn picture(
        &self,
        id: AccountId,
        revision: String,
    ) -> Result<Option<Vec<u8>>, Error> {
        self.read(move |db| {
            db.query_row(
                "SELECT picture FROM profile_pictures WHERE account=?1 AND revision=?2",
                params![id.bytes(), revision],
                |row| row.get(0),
            )
            .optional()
        })
        .await
    }
    pub(crate) async fn set_picture(
        &self,
        id: AccountId,
        picture: Option<Vec<u8>>,
    ) -> Result<(), Error> {
        self.write(move |tx|{
            if let Some(png)=picture {
                tx.execute("INSERT INTO profile_pictures(account,revision,picture) VALUES(?1,?2,?3) ON CONFLICT(account) DO UPDATE SET revision=excluded.revision,picture=excluded.picture",params![id.bytes(),Uuid::new_v4().to_string(),png])?;
            }else{tx.execute("DELETE FROM profile_pictures WHERE account=?1",[id.bytes()])?;}
            Ok(())
        }).await
    }
}
