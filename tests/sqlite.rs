use std::{fs, io::ErrorKind, sync::Arc, time::Duration};

use fake::{Fake, Faker};
use ourpanel::adapters::sqlite::{BackupError, Database, Error, SCHEMA, Schema};
use tempfile::tempdir;
use tokio::sync::{Barrier, oneshot};
use tokio_rusqlite::rusqlite::{Connection, ErrorCode};

const DEADLINE: Duration = Duration::from_secs(5);
const ITEMS: &str = "CREATE TABLE items(id INTEGER PRIMARY KEY);";
const WITH_ITEMS: Schema = Schema::new(&[ITEMS]);

#[tokio::test]
async fn provisioning_requires_an_unused_path() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("existing.db");
    fs::write(&path, []).unwrap();

    let result = SCHEMA.create(&path).await;

    assert!(matches!(result, Err(Error::Io(ErrorKind::AlreadyExists))));
}

#[tokio::test]
async fn opening_a_missing_installation_does_not_create_it() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("missing.db");

    let result = SCHEMA.open(&path, None).await;

    assert!(matches!(
        result,
        Err(Error::Sqlite(Some(ErrorCode::CannotOpen)))
    ));
    assert!(!path.exists());
}

#[tokio::test]
async fn version_zero_is_not_an_invitation_to_initialize() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("unknown.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch(ITEMS)
        .unwrap();

    let result = SCHEMA.open(&path, None).await;

    assert!(matches!(result, Err(Error::InvalidHistory)));
}

#[tokio::test]
async fn current_schema_reopens_without_backup_access_across_line_endings() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("current.db");
    let original = Schema::new(&["CREATE TABLE items(\r\nid INTEGER);\r\n"]);
    original
        .create(&path)
        .await
        .unwrap()
        .shutdown(DEADLINE)
        .await
        .unwrap();
    let same = Schema::new(&["CREATE TABLE items(\nid INTEGER);\n"]);

    let result = same.open(&path, Some(&path)).await;

    result.unwrap().shutdown(DEADLINE).await.unwrap();
}

#[tokio::test]
async fn changed_applied_script_prevents_upgrade() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("changed.db");
    WITH_ITEMS
        .create(&path)
        .await
        .unwrap()
        .shutdown(DEADLINE)
        .await
        .unwrap();
    let edited = Schema::new(&["CREATE TABLE other(id INTEGER);", ITEMS]);

    let result = edited.open(&path, None).await;

    assert!(matches!(result, Err(Error::InvalidHistory)));
}

#[tokio::test]
async fn inconsistent_history_prevents_startup() {
    for damage in [
        "DROP TABLE migration_history",
        "DELETE FROM migration_history WHERE version=1",
        "UPDATE migration_history SET version=3 WHERE version=2",
        "PRAGMA user_version=1",
    ] {
        let directory = tempdir().unwrap();
        let path = directory.path().join("damaged.db");
        WITH_ITEMS
            .create(&path)
            .await
            .unwrap()
            .shutdown(DEADLINE)
            .await
            .unwrap();
        Connection::open(&path)
            .unwrap()
            .execute_batch(damage)
            .unwrap();

        let result = WITH_ITEMS.open(&path, None).await;

        assert!(matches!(result, Err(Error::InvalidHistory)), "{damage}");
    }
}

#[tokio::test]
async fn older_binary_refuses_newer_schema() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("newer.db");
    WITH_ITEMS
        .create(&path)
        .await
        .unwrap()
        .shutdown(DEADLINE)
        .await
        .unwrap();

    let result = Schema::new(&[]).open(&path, None).await;

    assert!(matches!(
        result,
        Err(Error::NewerSchema {
            found: 2,
            supported: 1
        })
    ));
}

#[tokio::test]
async fn failing_last_step_rolls_back_the_whole_batch() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("rollback.db");
    WITH_ITEMS
        .create(&path)
        .await
        .unwrap()
        .shutdown(DEADLINE)
        .await
        .unwrap();
    let failing = Schema::new(&[
        ITEMS,
        "INSERT INTO items VALUES (1); CREATE TABLE extra(id INTEGER);",
        "INSERT INTO items VALUES (1);",
    ]);

    let result = failing.open(&path, None).await;
    let db = Connection::open(&path).unwrap();
    let state = db
        .query_row(
            "SELECT user_version, (SELECT count(*) FROM migration_history),
        (SELECT count(*) FROM items), (SELECT count(*) FROM sqlite_schema WHERE name='extra')
        FROM pragma_user_version",
            [],
            |r| {
                Ok((
                    r.get::<_, i32>(0)?,
                    r.get::<_, i32>(1)?,
                    r.get::<_, i32>(2)?,
                    r.get::<_, i32>(3)?,
                ))
            },
        )
        .unwrap();

    assert!(matches!(
        result,
        Err(Error::Migration {
            version: 4,
            code: Some(ErrorCode::ConstraintViolation)
        })
    ));
    assert_eq!(state, (2, 2, 0, 0));
}

#[tokio::test]
async fn unusable_backup_directory_blocks_migration_without_touching_existing_state() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("original.db");
    WITH_ITEMS
        .create(&path)
        .await
        .unwrap()
        .shutdown(DEADLINE)
        .await
        .unwrap();
    let blocked = directory.path().join("not-a-directory");
    fs::write(&blocked, []).unwrap();
    let update = Schema::new(&[ITEMS, "DROP TABLE items;"]);

    let result = update.open(&path, Some(&blocked)).await;
    let old = WITH_ITEMS.open(&path, None).await.unwrap();
    let items = old.read(|db| db.table_exists(None, "items")).await.unwrap();

    assert!(matches!(result, Err(Error::Backup(BackupError::Io(_)))));
    assert!(items);
}

#[tokio::test]
async fn pre_upgrade_snapshot_restores_the_previous_schema_and_committed_data() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("upgrade.db");
    let item: i32 = Faker.fake();
    let old = WITH_ITEMS.create(&path).await.unwrap();
    old.write(move |tx| tx.execute("INSERT INTO items VALUES (?)", [item]))
        .await
        .unwrap();
    old.shutdown(DEADLINE).await.unwrap();
    let update = Schema::new(&[ITEMS, "DROP TABLE items;"]);
    let target = directory.path().join("restored.db");

    let upgraded = update.open(&path, None).await.unwrap();
    let removed = upgraded
        .read(|db| db.table_exists(None, "items"))
        .await
        .unwrap();
    let backups = fs::read_dir(directory.path().join("backups/automatic"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    let [backup] = backups.as_slice() else {
        panic!("expected one upgrade snapshot")
    };
    WITH_ITEMS.restore(backup, &target).await.unwrap();
    let restored = WITH_ITEMS.open(&target, None).await.unwrap();
    let saved = restored
        .read(|db| db.query_row("SELECT id FROM items", [], |r| r.get::<_, i32>(0)))
        .await
        .unwrap();

    assert_eq!((removed, saved), (false, item));
}

#[tokio::test]
async fn manual_snapshot_includes_committed_wal_data() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("live.db");
    let backup = directory.path().join("manual.db");
    let db = WITH_ITEMS.create(&path).await.unwrap();
    db.write(|tx| tx.execute("INSERT INTO items VALUES (1)", []))
        .await
        .unwrap();

    db.backup(backup.clone()).await.unwrap();
    db.write(|tx| tx.execute("DELETE FROM items", []))
        .await
        .unwrap();
    let saved: i32 = Connection::open(&backup)
        .unwrap()
        .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .unwrap();
    let live = db
        .read(|db| db.query_row("SELECT count(*) FROM items", [], |r| r.get::<_, i32>(0)))
        .await
        .unwrap();

    assert_eq!((saved, live), (1, 0));
}

#[tokio::test]
async fn restore_never_replaces_an_existing_database() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("live.db");
    let backup = directory.path().join("manual.db");
    let db = WITH_ITEMS.create(&path).await.unwrap();
    db.backup(backup.clone()).await.unwrap();

    let result = WITH_ITEMS.restore(&backup, &path).await;

    assert_eq!(
        result,
        Err(Error::Backup(BackupError::Io(ErrorKind::AlreadyExists)))
    );
}

#[tokio::test]
async fn manual_backup_cannot_be_mistaken_for_an_automatic_snapshot() {
    let directory = tempdir().unwrap();
    let db = SCHEMA
        .create(&directory.path().join("live.db"))
        .await
        .unwrap();
    let reserved = directory
        .path()
        .join("upgrade-00000000000000000001.sqlite3");

    let result = db.backup(reserved).await;

    assert_eq!(result, Err(Error::Backup(BackupError::ReservedName)));
}

#[tokio::test]
async fn referential_damage_blocks_upgrade_before_publishing_a_snapshot() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("invalid.db");
    const LINK: &str = "CREATE TABLE child(item REFERENCES items(id));";
    let schema = Schema::new(&[ITEMS, LINK]);
    schema
        .create(&path)
        .await
        .unwrap()
        .shutdown(DEADLINE)
        .await
        .unwrap();
    Connection::open(&path)
        .unwrap()
        .execute_batch("PRAGMA foreign_keys=OFF; INSERT INTO child VALUES (1);")
        .unwrap();
    let upgrade = Schema::new(&[ITEMS, LINK, "DROP TABLE child;"]);

    let result = upgrade.open(&path, None).await;
    let snapshots = fs::read_dir(directory.path().join("backups/automatic"))
        .unwrap()
        .count();

    assert!(matches!(
        result,
        Err(Error::Backup(BackupError::Verification))
    ));
    assert_eq!(snapshots, 0);
}

#[tokio::test]
async fn writer_uses_full_durability_with_wal_and_foreign_keys() {
    let directory = tempdir().unwrap();
    let db = SCHEMA
        .create(&directory.path().join("settings.db"))
        .await
        .unwrap();

    let settings = db
        .write(|tx| {
            let journal: String = tx.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
            let synchronous: i32 = tx.query_row("PRAGMA synchronous", [], |row| row.get(0))?;
            let foreign_keys: bool = tx.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
            Ok((journal, synchronous, foreign_keys))
        })
        .await
        .unwrap();

    assert_eq!(settings, ("wal".to_owned(), 2, true));
}

#[tokio::test]
async fn rotation_only_prunes_the_oldest_automatic_snapshot_in_the_configured_archive() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("rotate.db");
    let archive = tempdir().unwrap();
    let automatic = archive.path().join("automatic");
    fs::create_dir(&automatic).unwrap();
    let db = Schema::new(&[]).create(&path).await.unwrap();
    let manual = archive.path().join("manual.sqlite3");
    db.backup(manual.clone()).await.unwrap();
    for time in 1..=5 {
        fs::copy(
            &manual,
            automatic.join(format!("upgrade-{time:020}.sqlite3")),
        )
        .unwrap();
    }
    db.shutdown(DEADLINE).await.unwrap();

    WITH_ITEMS.open(&path, Some(archive.path())).await.unwrap();
    let files = fs::read_dir(&automatic)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();

    assert_eq!(files.len(), 5);
    assert!(
        !automatic
            .join("upgrade-00000000000000000001.sqlite3")
            .exists()
    );
    assert!(
        automatic
            .join("upgrade-00000000000000000002.sqlite3")
            .exists()
    );
    assert!(manual.is_file());
}

#[tokio::test]
async fn simultaneous_claim_transactions_have_exactly_one_winner() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("claim.db");
    let schema = Schema::new(&["CREATE TABLE claim(slot INTEGER PRIMARY KEY CHECK(slot=1));"]);
    let first = schema.create(&path).await.unwrap();
    let second = schema.open(&path, None).await.unwrap();
    let start = Barrier::new(2);
    let claim = async |db: &Database| {
        start.wait().await;
        db.write(|tx| tx.execute("INSERT INTO claim VALUES(1) ON CONFLICT DO NOTHING", []))
            .await
            .unwrap()
    };

    let (left, right) = tokio::join!(claim(&first), claim(&second));

    assert_eq!(left + right, 1);
}

#[tokio::test]
async fn readers_cannot_write() {
    let directory = tempdir().unwrap();
    let db = WITH_ITEMS
        .create(&directory.path().join("reader.db"))
        .await
        .unwrap();

    let result = db.read(|conn| conn.execute("DELETE FROM items", [])).await;

    assert_eq!(result, Err(Error::Sqlite(Some(ErrorCode::ReadOnly))));
}

#[tokio::test]
async fn two_busy_readers_reject_a_third_but_leave_the_writer_available() {
    let directory = tempdir().unwrap();
    let db = Arc::new(
        WITH_ITEMS
            .create(&directory.path().join("busy.db"))
            .await
            .unwrap(),
    );
    let mut readers = Vec::new();
    for _ in 0..2 {
        let (started, ready) = oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let reader = db.clone();
        let task = tokio::spawn(async move {
            reader
                .read(move |_| {
                    started.send(()).unwrap();
                    wait.recv_timeout(DEADLINE).unwrap();
                    Ok(())
                })
                .await
        });
        ready.await.unwrap();
        readers.push((release, task));
    }

    let extra = db.read(|_| Ok(())).await;
    let written = db
        .write(|tx| tx.execute("INSERT INTO items VALUES (1)", []))
        .await;
    for (release, task) in readers {
        release.send(()).unwrap();
        task.await.unwrap().unwrap();
    }

    assert_eq!((extra, written), (Err(Error::AtCapacity), Ok(1)));
}

#[tokio::test]
async fn canceled_caller_keeps_writer_busy_and_shutdown_drains_the_accepted_write() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("cancel.db");
    let db = Arc::new(WITH_ITEMS.create(&path).await.unwrap());
    let (started, ready) = oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let writer = db.clone();
    let task = tokio::spawn(async move {
        writer
            .write(move |tx| {
                started.send(()).unwrap();
                wait.recv_timeout(DEADLINE).unwrap();
                tx.execute("INSERT INTO items VALUES (1)", [])
            })
            .await
    });
    ready.await.unwrap();

    task.abort();
    let canceled = task.await.unwrap_err();
    let extra = db.write(|_| Ok(())).await;
    let deadline = db.shutdown(Duration::ZERO).await;
    let stopped = db.read(|_| Ok(())).await;
    release.send(()).unwrap();
    db.shutdown(DEADLINE).await.unwrap();
    let count: i32 = Connection::open(&path)
        .unwrap()
        .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .unwrap();

    assert!(canceled.is_cancelled());
    assert_eq!(
        (extra, deadline, stopped, count),
        (
            Err(Error::AtCapacity),
            Err(Error::ShutdownDeadline),
            Err(Error::ShuttingDown),
            1
        )
    );
}
