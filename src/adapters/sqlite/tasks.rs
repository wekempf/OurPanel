use super::Database;
use crate::{
    application::tasks::{Board, Change, Done, Error, Open, Tasks},
    tasks::{Repeat, Schedule, Task},
};
use tokio_rusqlite::rusqlite::{self, OptionalExtension, Row, Transaction, params};
use uuid::Uuid;

fn cadence(repeat: Repeat) -> &'static str {
    match repeat {
        Repeat::Once => "once",
        Repeat::Daily => "daily",
        Repeat::Weekly => "weekly",
        Repeat::Monthly => "monthly",
    }
}
fn task(row: &Row<'_>) -> rusqlite::Result<Task> {
    let invalid = || rusqlite::Error::InvalidQuery;
    let repeat = match row.get::<_, String>("cadence")?.as_str() {
        "once" => Repeat::Once,
        "daily" => Repeat::Daily,
        "weekly" => Repeat::Weekly,
        "monthly" => Repeat::Monthly,
        _ => return Err(invalid()),
    };
    let date = row
        .get::<_, Option<String>>("due")?
        .map(|v| v.parse())
        .transpose()
        .map_err(|_| invalid())?;
    let schedule = Schedule::restore(date, repeat, row.get("anchor")?).map_err(|_| invalid())?;
    Task::new(
        &row.get::<_, String>("title")?,
        row.get::<_, Option<String>>("assignee")?
            .as_deref()
            .unwrap_or_default(),
        schedule,
    )
    .map_err(|_| invalid())
}
fn insert(tx: &Transaction<'_>, task: &Task) -> rusqlite::Result<Uuid> {
    let revision = Uuid::new_v4();
    let schedule = task.schedule;
    tx.execute("INSERT INTO household_tasks(revision,title,assignee,due,cadence,anchor) VALUES(?1,?2,?3,?4,?5,?6)",params![revision.as_bytes(),task.title(),task.assignee(),schedule.due().map(|v|v.to_string()),cadence(schedule.repeat()),schedule.anchor()])?;
    Ok(revision)
}
fn current(tx: &Transaction<'_>, revision: Uuid) -> rusqlite::Result<Option<Task>> {
    tx.query_row(
        "SELECT * FROM household_tasks WHERE revision=?1 AND completed IS NULL",
        [revision.as_bytes()],
        task,
    )
    .optional()
}
fn full(tx: &Transaction<'_>) -> rusqlite::Result<bool> {
    tx.query_row(
        "SELECT count(*)>=250 FROM household_tasks WHERE completed IS NULL",
        [],
        |row| row.get(0),
    )
}
fn apply(tx: &Transaction<'_>, change: Change) -> rusqlite::Result<Result<(), Error>> {
    // Reject stale revisions before changing any rows. SQL errors roll back
    // both halves of a completion or undo in the surrounding transaction.
    match change {
        Change::Add(item) => {
            if full(tx)? {
                return Ok(Err(Error::Full));
            }
            insert(tx, &item)?;
        }
        Change::Edit { revision, mut task } => {
            let Some(previous) = current(tx, revision)? else {
                return Ok(Err(Error::Conflict));
            };
            if previous.schedule.due() == task.schedule.due()
                && previous.schedule.repeat() == task.schedule.repeat()
            {
                task.schedule = previous.schedule;
            }
            tx.execute(
                "DELETE FROM household_tasks WHERE revision=?1",
                [revision.as_bytes()],
            )?;
            insert(tx, &task)?;
        }
        Change::Delete(revision) => {
            if tx.execute(
                "DELETE FROM household_tasks WHERE revision=?1 AND completed IS NULL",
                [revision.as_bytes()],
            )? == 0
            {
                return Ok(Err(Error::Conflict));
            }
        }
        Change::Complete {
            revision,
            today,
            at,
        } => {
            let Some(mut item) = current(tx, revision)? else {
                return Ok(Err(Error::Conflict));
            };
            let successor = match item.schedule.next(today) {
                Ok(None) => None,
                Ok(Some(schedule)) => {
                    item.schedule = schedule;
                    Some(insert(tx, &item)?)
                }
                Err(error) => return Ok(Err(Error::Invalid(error))),
            };
            tx.execute("UPDATE household_tasks SET completed=?1,successor=?2,revision=?3 WHERE revision=?4",params![at,successor.as_ref().map(Uuid::as_bytes),Uuid::new_v4().as_bytes(),revision.as_bytes()])?;
            tx.execute("DELETE FROM household_tasks WHERE sequence IN (SELECT sequence FROM household_tasks WHERE completed IS NOT NULL ORDER BY completed DESC,sequence DESC LIMIT -1 OFFSET 100)",[])?;
        }
        Change::Undo(revision) => {
            let Some(next)=tx.query_row("SELECT successor FROM household_tasks WHERE revision=?1 AND completed IS NOT NULL",[revision.as_bytes()],|row|row.get::<_,Option<[u8;16]>>(0)).optional()? else{return Ok(Err(Error::Conflict))};
            if let Some(key) = next {
                if tx.execute(
                    "DELETE FROM household_tasks WHERE revision=?1 AND completed IS NULL",
                    [key],
                )? == 0
                {
                    return Ok(Err(Error::Conflict));
                }
            } else if full(tx)? {
                return Ok(Err(Error::Full));
            }
            tx.execute("UPDATE household_tasks SET revision=?1,completed=NULL,successor=NULL WHERE revision=?2",params![Uuid::new_v4().as_bytes(),revision.as_bytes()])?;
        }
    }
    Ok(Ok(()))
}
impl Tasks for Database {
    async fn board(&self) -> Result<Board, Error> {
        self.read(|db|{
            let mut result=Board{open:vec![],done:vec![]};
            let mut query=db.prepare("SELECT t.*, successor IS NULL OR EXISTS(SELECT 1 FROM household_tasks n WHERE n.revision=t.successor AND n.completed IS NULL) AS undoable FROM household_tasks t ORDER BY completed DESC, due IS NULL, due, title COLLATE NOCASE,sequence")?;
            let mut rows=query.query([])?;
            while let Some(row)=rows.next()? {
                let revision=Uuid::from_bytes(row.get("revision")?);
                let task=task(row)?;
                if let Some(at)=row.get("completed")?{result.done.push(Done{revision,task,at,can_undo:row.get("undoable")?});}
                else {result.open.push(Open{revision,task});}
            }
            Ok(result)
        }).await.map_err(|_|Error::Unavailable)
    }
    async fn change_task(&self, change: Change) -> Result<(), Error> {
        self.write(move |tx| apply(tx, change))
            .await
            .map_err(|_| Error::Unavailable)?
    }
}
