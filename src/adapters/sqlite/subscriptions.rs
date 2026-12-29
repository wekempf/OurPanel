use super::{
    Database, Error,
    events::{Owner, Saved},
};
use crate::application::connection::Selection;
use std::collections::HashMap;
use tokio_rusqlite::rusqlite::{self, OptionalExtension, params};
use uuid::Uuid;

pub(crate) struct Subscription {
    pub id: String,
    pub selection: Selection,
    pub shared: bool,
    pub mine: bool,
    pub color: String,
}
pub(crate) struct Choice {
    pub reference: String,
    pub name: String,
    pub shared: bool,
    pub color: String,
}
pub(crate) struct Login {
    pub secret: Uuid,
    pub revision: String,
}
fn secret(value: Vec<u8>) -> rusqlite::Result<Uuid> {
    Uuid::from_slice(&value).map_err(|_| rusqlite::Error::InvalidQuery)
}
impl Database {
    pub(crate) async fn personal_login(&self, owner: [u8; 16]) -> Result<Option<Login>, Error> {
        self.read(move |db| {
            db.query_row(
                "SELECT secret,revision FROM personal_icloud WHERE owner=?1",
                [owner],
                |row| {
                    Ok(Login {
                        secret: secret(row.get(0)?)?,
                        revision: row.get(1)?,
                    })
                },
            )
            .optional()
        })
        .await
    }

    // Linking a login doesn't give another administrator permission to discover
    // its other collections, even after the owner removes personal calendars.
    pub(crate) async fn may_reuse_family(
        &self,
        owner: [u8; 16],
        revision: i64,
    ) -> Result<bool, Error> {
        self.read(move |db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM calendar_connection WHERE revision=?1
             AND secret IS NOT NULL AND (linked_owner IS NULL OR linked_owner=?2))",
                params![revision, owner],
                |r| r.get(0),
            )
        })
        .await
    }

    pub(crate) async fn link_family(&self, owner: [u8; 16], revision: i64) -> Result<bool, Error> {
        self.write(move |tx| {
            let linked=tx.execute(
                "INSERT OR IGNORE INTO personal_icloud(owner,secret,revision)
                 SELECT ?1,secret,?2 FROM calendar_connection WHERE revision=?3
                 AND secret IS NOT NULL AND (linked_owner IS NULL OR linked_owner=?1)
                 AND EXISTS(SELECT 1 FROM accounts WHERE id=?1 AND state='active' AND role='administrator')",
                params![owner,Uuid::new_v4().to_string(),revision],
            )?;
            if linked!=1 {return Ok(false)}
            tx.execute("UPDATE calendar_connection SET linked_owner=?1 WHERE singleton=1",[owner])?;
            Ok(true)
        }).await
    }
    pub(crate) async fn unlink_personal(
        &self,
        owner: [u8; 16],
        revision: String,
    ) -> Result<bool, Error> {
        self.write(move |tx| {
            Ok(tx.execute(
                "DELETE FROM personal_icloud WHERE owner=?1 AND revision=?2",
                params![owner, revision],
            )? == 1)
        })
        .await
    }
    pub(crate) async fn subscriptions(&self, user: Owner) -> Result<Vec<Subscription>, Error> {
        self.read(move |db| {
            let mut query=db.prepare(
                "SELECT s.id,p.secret,s.reference,s.name,s.shared,coalesce(s.owner=?1,0),s.color
                 FROM selected_icloud s JOIN personal_icloud p USING(owner) JOIN accounts a ON a.id=s.owner
                 WHERE a.state='active' AND (s.owner=?1 OR s.shared=1)
                 AND NOT EXISTS(SELECT 1 FROM calendar_connection WHERE reference=s.reference) ORDER BY s.id",
            )?;
            query.query_map([user],|row|Ok(Subscription{
                id:row.get(0)?, selection:Selection{secret:secret(row.get(1)?)?,reference:row.get(2)?,name:row.get(3)?},
                shared:row.get(4)?, mine:row.get(5)?, color:row.get(6)?,
            }))?.collect()
        }).await
    }
    pub(crate) async fn select_icloud(
        &self,
        owner: [u8; 16],
        expected: Option<String>,
        candidate: Option<Uuid>,
        family: i64,
        choices: Vec<Choice>,
    ) -> Result<Saved, Error> {
        self.write(move |tx| {
            let current:Option<String>=tx.query_row(
                "SELECT revision FROM personal_icloud WHERE owner=?1",[owner],|r|r.get(0),
            ).optional()?;
            let active=tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM calendar_connection WHERE revision=?1)
                 AND EXISTS(SELECT 1 FROM accounts WHERE id=?2 AND state='active')",
                params![family,owner],|r|r.get::<_,bool>(0),
            )?;
            if current!=expected || !active {return Ok(Saved::Conflict)}
            let count:i64=tx.query_row(
                "SELECT (SELECT count(*) FROM local_calendars)+(SELECT count(*) FROM selected_icloud WHERE owner<>?1)",
                [owner],|r|r.get(0),
            )?;
            if count+choices.len() as i64>23 {return Ok(Saved::Full)}
            let revision=Uuid::new_v4().to_string();
            match (current,candidate){
                (None,Some(id))=>{
                    let staged=tx.execute(
                        "DELETE FROM calendar_cleanup WHERE secret=?1 AND eligible>unixepoch()",[id.as_bytes()],
                    )?;
                    if staged!=1{return Ok(Saved::Conflict)}
                    tx.execute("INSERT INTO personal_icloud VALUES(?1,?2,?3)",params![owner,id.as_bytes(),revision])?;
                }
                (Some(_),None)=>{tx.execute("UPDATE personal_icloud SET revision=?2 WHERE owner=?1",params![owner,revision])?;}
                _=>return Ok(Saved::Conflict),
            }
            let mut old=tx.prepare("SELECT reference,id FROM selected_icloud WHERE owner=?1")?
                .query_map([owner],|r|Ok((r.get(0)?,r.get(1)?)))?
                .collect::<rusqlite::Result<HashMap<String,String>>>()?;
            tx.execute("DELETE FROM selected_icloud WHERE owner=?1",[owner])?;
            for choice in choices {
                let id=old.remove(&choice.reference).unwrap_or_else(||format!("icloud-{}",Uuid::new_v4()));
                tx.execute(
                    "INSERT INTO selected_icloud(id,owner,reference,name,color,shared) VALUES(?1,?2,?3,?4,?5,?6)",
                    params![id,owner,choice.reference,choice.name,choice.color,choice.shared],
                )?;
            }
            Ok(Saved::Ok)
        }).await
    }
}
