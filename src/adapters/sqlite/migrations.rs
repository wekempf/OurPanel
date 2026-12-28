use std::path::{Path, PathBuf, absolute};

use tokio_rusqlite::{
    Connection as Worker,
    rusqlite::{self, Connection, TransactionBehavior},
};

use super::{Database, Error, backup, configure, read_flags, reserve, write_flags};

const HISTORY: &str = include_str!("migrations/0001_history.sql");

/// Append numbered include_str! entries here. The history table is always version 1.
pub const SCHEMA: Schema = Schema::new(&[
    include_str!("migrations/0002_accounts.sql"),
    include_str!("migrations/0003_sessions.sql"),
    include_str!("migrations/0004_passwords.sql"),
    include_str!("migrations/0005_passkeys.sql"),
    include_str!("migrations/0006_installation.sql"),
    include_str!("migrations/0007_household.sql"),
    include_str!("migrations/0008_enrollment.sql"),
    include_str!("migrations/0009_panels.sql"),
    include_str!("migrations/0010_calendar.sql"),
    include_str!("migrations/0011_calendar_cache.sql"),
    include_str!("migrations/0012_pictures.sql"),
    include_str!("migrations/0013_tasks.sql"),
    include_str!("migrations/0014_calendar_art.sql"),
    include_str!("migrations/0015_events.sql"),
    include_str!("migrations/0016_photos.sql"),
    include_str!("migrations/0017_personal_icloud.sql"),
]);

#[derive(Clone, Copy)]
pub struct Schema {
    steps: &'static [&'static str],
}

impl Schema {
    pub const fn new(steps: &'static [&'static str]) -> Self {
        Self { steps }
    }

    fn scripts(self) -> impl Iterator<Item = &'static str> {
        std::iter::once(HISTORY).chain(self.steps.iter().copied())
    }

    fn current(self, db: &Connection) -> Result<usize, Error> {
        let found: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let supported = self.steps.len() + 1;
        let version = usize::try_from(found).map_err(|_| Error::InvalidHistory)?;
        if version > supported {
            return Err(Error::NewerSchema { found, supported });
        }
        if version == 0 || !db.table_exists(None, "migration_history")? {
            return Err(Error::InvalidHistory);
        }
        let mut statement =
            db.prepare("SELECT version, source FROM migration_history ORDER BY version")?;
        let mut history = statement.query([])?;
        for (index, sql) in self.scripts().take(version).enumerate() {
            let row = history.next()?.ok_or(Error::InvalidHistory)?;
            if row.get::<_, i64>(0)? != (index + 1) as i64
                || row.get::<_, String>(1)? != sql.replace("\r\n", "\n")
            {
                return Err(Error::InvalidHistory);
            }
        }
        if history.next()?.is_some() {
            return Err(Error::InvalidHistory);
        }
        Ok(version)
    }

    fn migrate(
        self,
        db: &mut Connection,
        path: &Path,
        existing: Option<PathBuf>,
    ) -> Result<(), Error> {
        configure(db)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = if let Some(directory) = existing {
            let version = self.current(&tx)?;
            if version < self.steps.len() + 1 {
                backup::automatic(path, &directory).map_err(Error::Backup)?;
            }
            version
        } else {
            0
        };
        for (index, sql) in self.scripts().enumerate().skip(current) {
            let version = index + 1;
            let source = sql.replace("\r\n", "\n");
            tx.execute_batch(&source).map_err(|e| Error::Migration {
                version,
                code: e.sqlite_error_code(),
            })?;
            let number = i32::try_from(version).map_err(|_| Error::InvalidHistory)?;
            tx.execute(
                "INSERT INTO migration_history(version, source) VALUES (?, ?)",
                rusqlite::params![number, source],
            )?;
            tx.pragma_update(None, "user_version", number)?;
        }
        tx.commit()?;
        let mode: String = db.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        if mode != "wal" {
            return Err(Error::WalUnavailable);
        }
        Ok(())
    }

    /// Explicit provisioning only. An existing file, even an empty one, is never initialized.
    pub async fn create(self, path: &Path) -> Result<Database, Error> {
        let path = absolute(path)?;
        backup::check_destination(&path).map_err(Error::Backup)?;
        let target = path.clone();
        tokio::task::spawn_blocking(move || reserve(&target))
            .await
            .map_err(|_| Error::WorkerStopped)??;
        self.start(path, None).await
    }

    /// Only open an existing installation. The backup root defaults to a sibling backups/ directory.
    pub async fn open(self, path: &Path, backups: Option<&Path>) -> Result<Database, Error> {
        let path = absolute(path)?;
        backup::check_destination(&path).map_err(Error::Backup)?;
        let root = match backups {
            Some(directory) => absolute(directory)?,
            None => path.with_file_name("backups"),
        };
        self.start(path, Some(root)).await
    }

    async fn start(self, path: PathBuf, existing: Option<PathBuf>) -> Result<Database, Error> {
        let writer = Worker::open_with_flags(&path, write_flags()).await?;
        let source = path.clone();
        writer
            .call_raw(move |db| self.migrate(db, &source, existing))
            .await??;
        Database::connect(writer, &path).await
    }

    /// Restore the saved version to an unused path. Never migrate or replace a live installation here.
    pub async fn restore(self, source: &Path, destination: &Path) -> Result<(), Error> {
        let reader = Worker::open_with_flags(absolute(source)?, read_flags()).await?;
        let target = absolute(destination)?;
        backup::check_destination(&target).map_err(Error::Backup)?;
        reader
            .call_raw(move |db| {
                let tx = db.transaction()?;
                self.current(&tx)?;
                backup::snapshot(&tx, &target).map_err(Error::Backup)
            })
            .await??;
        reader.close().await?;
        Ok(())
    }
}
