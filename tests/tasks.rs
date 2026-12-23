use fake::Fake;
use jiff::civil::date;
use ourpanel::{
    adapters::sqlite::SCHEMA,
    application::tasks::{Change, Error, Tasks},
    tasks::{Repeat, Schedule, Task},
};
use std::time::Duration;

#[tokio::test]
async fn two_screens_cannot_complete_one_chore_twice_and_undo_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let db = SCHEMA.create(&path).await.unwrap();
    let first = date(2027, 1, 31);
    let schedule = Schedule::new(Some(first), Repeat::Monthly).unwrap();
    let task = Task::new(
        &15_usize.fake::<String>(),
        &10_usize.fake::<String>(),
        schedule,
    )
    .unwrap();
    db.change_task(Change::Add(task)).await.unwrap();
    let revision = db.board().await.unwrap().open[0].revision;
    let finish = || Change::Complete {
        revision,
        today: first,
        at: 1,
    };

    db.change_task(finish()).await.unwrap();
    let replay = db.change_task(finish()).await;
    db.shutdown(Duration::from_secs(2)).await.unwrap();
    let db = SCHEMA.open(&path, None).await.unwrap();
    let after = db.board().await.unwrap();
    let next = after
        .open
        .iter()
        .map(|item| item.task.schedule.due())
        .collect::<Vec<_>>();
    db.change_task(Change::Undo(after.done[0].revision))
        .await
        .unwrap();
    let restored = db.board().await.unwrap();
    let remaining = restored
        .open
        .iter()
        .map(|item| item.task.schedule.due())
        .collect::<Vec<_>>();

    assert_eq!(
        (replay, next, remaining, restored.done.len()),
        (
            Err(Error::Conflict),
            vec![Some(date(2027, 2, 28))],
            vec![Some(first)],
            0
        )
    );
}

#[tokio::test]
async fn undo_never_deletes_someone_elses_edit_to_the_next_occurrence() {
    let dir = tempfile::tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let today = date(2027, 1, 31);
    let schedule = Schedule::new(Some(today), Repeat::Monthly).unwrap();
    let task = Task::new(&10_usize.fake::<String>(), "", schedule).unwrap();
    db.change_task(Change::Add(task)).await.unwrap();
    let revision = db.board().await.unwrap().open[0].revision;
    db.change_task(Change::Complete {
        revision,
        today,
        at: 1,
    })
    .await
    .unwrap();
    let board = db.board().await.unwrap();
    let february = date(2027, 2, 28);
    let revised = Task::new(
        &20_usize.fake::<String>(),
        "",
        Schedule::new(Some(february), Repeat::Monthly).unwrap(),
    )
    .unwrap();

    db.change_task(Change::Edit {
        revision: board.open[0].revision,
        task: revised,
    })
    .await
    .unwrap();
    let undo = db.change_task(Change::Undo(board.done[0].revision)).await;
    let edited = db.board().await.unwrap();
    db.change_task(Change::Complete {
        revision: edited.open[0].revision,
        today: february,
        at: 2,
    })
    .await
    .unwrap();
    let next = db.board().await.unwrap().open[0].task.schedule.due();

    assert_eq!(
        (undo, edited.done[0].can_undo, next),
        (Err(Error::Conflict), false, Some(date(2027, 3, 31)))
    );
}

#[tokio::test]
async fn deleting_an_open_task_prevents_a_stale_update_from_recreating_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let schedule = Schedule::new(None, Repeat::Once).unwrap();
    let task = Task::new(&12_usize.fake::<String>(), "", schedule).unwrap();
    db.change_task(Change::Add(task)).await.unwrap();
    let open = db.board().await.unwrap().open.pop().unwrap();

    db.change_task(Change::Delete(open.revision)).await.unwrap();
    let result = db
        .change_task(Change::Edit {
            revision: open.revision,
            task: open.task,
        })
        .await;

    assert_eq!(result, Err(Error::Conflict));
}
