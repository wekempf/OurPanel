use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use tokio_rusqlite::rusqlite::{
    self, Connection,
    backup::{Backup, StepResult},
};

use super::{BackupError, read_flags, reserve, write_flags};

const KEEP: usize = 5;

impl From<io::Error> for BackupError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}

impl From<rusqlite::Error> for BackupError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error.sqlite_error_code())
    }
}

fn verify(path: &Path) -> Result<(), BackupError> {
    let db = Connection::open_with_flags(path, read_flags())?;
    db.pragma_update(None, "trusted_schema", false)?;
    let integrity: String = db.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if integrity != "ok" || db.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(BackupError::Verification);
    }
    Ok(())
}

fn copy(source: &Connection, destination: &Path) -> Result<(), BackupError> {
    let mut db = Connection::open_with_flags(destination, write_flags())?;
    db.execute_batch("PRAGMA synchronous=FULL; PRAGMA trusted_schema=OFF;")?;
    let result = Backup::new(source, &mut db)?.step(-1)?;
    if result != StepResult::Done {
        return Err(BackupError::Verification);
    }
    // A closed snapshot must be readable without creating WAL sidecars in the archive.
    db.execute_batch("PRAGMA journal_mode=DELETE;")?;
    db.close().map_err(|(_, error)| error)?;
    verify(destination)
}

pub(super) fn snapshot(source: &Connection, destination: &Path) -> Result<(), BackupError> {
    reserve(destination)?;
    if let Err(error) = copy(source, destination) {
        let _ = fs::remove_file(destination);
        return Err(error);
    }
    Ok(())
}

pub(super) fn check_destination(path: &Path) -> Result<(), BackupError> {
    if timestamp(path).is_some() {
        return Err(BackupError::ReservedName);
    }
    Ok(())
}

fn timestamp(path: &Path) -> Option<u128> {
    let name = path.file_name()?.to_str()?;
    let digits = name.strip_prefix("upgrade-")?.strip_suffix(".sqlite3")?;
    if digits.len() != 20 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

pub(super) fn automatic(source: &Path, root: &Path) -> Result<(), BackupError> {
    let directory = root.join("automatic");
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&directory)?;
    if !directory.symlink_metadata()?.is_dir() {
        return Err(BackupError::Io(io::ErrorKind::NotADirectory));
    }
    let mut previous: Vec<(u128, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && let Some(time) = timestamp(&entry.path())
        {
            previous.push((time, entry.path()));
        }
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| BackupError::Clock)?
        .as_nanos();
    let name = format!("upgrade-{now:020}.sqlite3");
    let pending = directory.join(format!("{name}.partial"));
    // The writer holds BEGIN IMMEDIATE. SQLite backup needs a separate connection
    // without an active write transaction to read the last committed snapshot.
    let reader = Connection::open_with_flags(source, read_flags())?;
    snapshot(&reader, &pending)?;
    let published = fs::hard_link(&pending, directory.join(name));
    fs::remove_file(pending)?;
    published?;
    // Persist the new directory entry before deleting any previous recovery points.
    #[cfg(unix)]
    fs::File::open(&directory)?.sync_all()?;
    previous.sort_unstable_by_key(|(time, _)| std::cmp::Reverse(*time));
    for (_, path) in previous.into_iter().skip(KEEP - 1) {
        fs::remove_file(path)?;
    }
    Ok(())
}
