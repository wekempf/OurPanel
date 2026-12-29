//! Local SQLite infrastructure. SQL closures belong in adapters, not domain APIs.
pub mod accounts;
mod administration;
pub(crate) mod art;
mod backup;
mod cache;
mod connection;
pub(crate) mod events;
mod migrations;
mod panels;
mod passkeys;
mod passwords;
pub(crate) mod photos;
mod pictures;
mod sessions;
mod setup;
pub(crate) mod subscriptions;
mod tasks;

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::{sync::Mutex, time::timeout};
use tokio_rusqlite::{
    Connection as Worker,
    rusqlite::{self, Connection, OpenFlags, Transaction, TransactionBehavior},
};

pub use migrations::{SCHEMA, Schema};

/// Diagnostic categories deliberately omit paths, statements and SQLite error messages.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Io(io::ErrorKind),
    Sqlite(Option<rusqlite::ErrorCode>),
    WorkerStopped,
    WalUnavailable,
    InvalidHistory,
    NewerSchema {
        found: i64,
        supported: usize,
    },
    Migration {
        version: usize,
        code: Option<rusqlite::ErrorCode>,
    },
    Backup(BackupError),
    AtCapacity,
    ShuttingDown,
    ShutdownDeadline,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BackupError {
    Io(io::ErrorKind),
    Sqlite(Option<rusqlite::ErrorCode>),
    Verification,
    ReservedName,
    Clock,
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error.sqlite_error_code())
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}

impl From<tokio_rusqlite::Error> for Error {
    fn from(error: tokio_rusqlite::Error) -> Self {
        match error {
            tokio_rusqlite::Error::Close((_, e)) | tokio_rusqlite::Error::Error(e) => e.into(),
            _ => Self::WorkerStopped,
        }
    }
}

fn read_flags() -> OpenFlags {
    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW
}

fn write_flags() -> OpenFlags {
    OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW
}

fn reserve(path: &Path) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?;
    Ok(())
}

fn configure(db: &Connection) -> Result<(), Error> {
    db.busy_timeout(Duration::from_secs(2))?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL; PRAGMA trusted_schema=OFF;",
    )?;
    Ok(())
}

type Slot = Arc<Mutex<Worker>>;

/// One in-flight operation per worker. A busy pool rejects rather than queueing callers.
pub struct Database {
    writer: Slot,
    readers: [Slot; 2],
    stopping: AtomicBool,
}

async fn reader(path: &Path) -> Result<Slot, Error> {
    let worker = Worker::open_with_flags(path, read_flags()).await?;
    worker.call_raw(|db| configure(db)).await??;
    Ok(Arc::new(Mutex::new(worker)))
}

impl Database {
    async fn connect(writer: Worker, path: &Path) -> Result<Self, Error> {
        Ok(Self {
            writer: Arc::new(Mutex::new(writer)),
            readers: [reader(path).await?, reader(path).await?],
            stopping: AtomicBool::new(false),
        })
    }

    async fn run<T: Send + 'static>(
        &self,
        slots: &[Slot],
        operation: impl FnOnce(&mut Connection) -> Result<T, Error> + Send + 'static,
    ) -> Result<T, Error> {
        let slot = slots.iter().find_map(|s| s.clone().try_lock_owned().ok());
        // Check after acquiring the slot: shutdown must either see this guard or reject us.
        if self.stopping.load(Ordering::Acquire) {
            return Err(Error::ShuttingDown);
        }
        let guard = slot.ok_or(Error::AtCapacity)?;
        let worker = guard.clone();
        worker
            .call_raw(move |db| {
                // Cancellation drops the reply receiver, not the worker's queued operation.
                let _capacity = guard;
                operation(db)
            })
            .await?
    }

    pub async fn read<T: Send + 'static>(
        &self,
        query: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, Error> {
        self.run(&self.readers, move |db| Ok(query(db)?)).await
    }

    pub async fn write<T: Send + 'static>(
        &self,
        change: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, Error> {
        self.run(std::slice::from_ref(&self.writer), move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let result = change(&tx)?;
            tx.commit()?;
            Ok(result)
        })
        .await
    }

    /// Create an independent manual snapshot without replacing an existing file.
    pub async fn backup(&self, destination: PathBuf) -> Result<(), Error> {
        let destination = std::path::absolute(destination)?;
        backup::check_destination(&destination).map_err(Error::Backup)?;
        self.run(&self.readers, move |db| {
            backup::snapshot(db, &destination).map_err(Error::Backup)
        })
        .await
    }

    /// A timeout leaves admission closed. Existing operations may still finish; retry to drain.
    pub async fn shutdown(&self, deadline: Duration) -> Result<(), Error> {
        self.stopping.store(true, Ordering::Release);
        timeout(deadline, async {
            for slot in self.readers.iter().chain([&self.writer]) {
                let worker = slot.lock().await;
                worker.clone().close().await?;
            }
            Ok(())
        })
        .await
        .map_err(|_| Error::ShutdownDeadline)?
    }
}
