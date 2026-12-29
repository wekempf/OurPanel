use super::{Database, Error};
use tokio_rusqlite::rusqlite::{OptionalExtension, params};
use uuid::Uuid;

pub(crate) enum Change {
    Delete,
    Restore,
    Purge,
}

impl Database {
    pub(crate) async fn album(
        &self,
        include_deleted: bool,
    ) -> Result<Vec<(String, String, bool)>, Error> {
        self.read(move |db| {
            db.prepare("SELECT id,revision,deleted FROM household_photos WHERE deleted=0 OR ?1 ORDER BY rowid DESC")?
                .query_map([include_deleted], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)))?.collect()
        }).await
    }

    pub(crate) async fn photo(
        &self,
        id: String,
        preview: bool,
        include_deleted: bool,
    ) -> Result<Option<Vec<u8>>, Error> {
        self.read(move |db| db.query_row("SELECT CASE WHEN ?2 THEN preview ELSE jpeg END FROM household_photos WHERE id=?1 AND (deleted=0 OR ?3)", params![id,preview,include_deleted], |row|row.get(0)).optional()).await
    }

    pub(crate) async fn add_photo(&self, jpeg: Vec<u8>, preview: Vec<u8>) -> Result<bool, Error> {
        self.write(move |tx| {
            // Include trash in both limits. Admission and insertion share the writer transaction.
            let fits:bool=tx.query_row("SELECT count(*) < 100 AND coalesce(sum(length(jpeg)+length(preview)),0) + ?1 <= 41943040 FROM household_photos",[(jpeg.len()+preview.len()) as i64],|row|row.get(0))?;
            if !fits {return Ok(false)}
            tx.execute("INSERT INTO household_photos(id,revision,deleted,jpeg,preview) VALUES(?1,?2,0,?3,?4)",params![Uuid::new_v4().to_string(),Uuid::new_v4().to_string(),jpeg,preview])?;
            Ok(true)
        }).await
    }

    pub(crate) async fn change_photo(
        &self,
        id: String,
        revision: String,
        action: Change,
    ) -> Result<bool, Error> {
        self.write(move |tx| {
            let changed=match action {
                Change::Purge=>tx.execute("DELETE FROM household_photos WHERE id=?1 AND revision=?2 AND deleted=1",params![id,revision])?,
                Change::Delete | Change::Restore => tx.execute("UPDATE household_photos SET deleted=?3, revision=?4 WHERE id=?1 AND revision=?2 AND deleted<>?3",params![id,revision,matches!(action, Change::Delete),Uuid::new_v4().to_string()])?,
            };
            Ok(changed==1)
        }).await
    }
}
