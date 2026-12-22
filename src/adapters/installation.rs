//! Operator commands never start an HTTP listener. Only explicit initialization
//! creates a claimable installation, and the marker is written last.
mod issuance;
use super::{
    bootstrap::{Bootstrap, Storage, Transport},
    passwords::ThrottleKey,
    sqlite::{self, Database, SCHEMA},
};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Debug)]
pub enum Error {
    MissingStorage,
    RequiresHttps,
    MissingOrigin,
    NotProvisioned,
    InvalidState,
    Database(sqlite::Error),
    Key(io::ErrorKind),
    Certificate(io::ErrorKind),
    LocalCaConfiguration,
    InvalidCertificate,
    Worker,
}
impl From<sqlite::Error> for Error {
    fn from(error: sqlite::Error) -> Self {
        Self::Database(error)
    }
}

pub struct Installation {
    pub database: Database,
    pub throttle: ThrottleKey,
    pub origins: Vec<String>,
    pub phase: Phase,
    pub local_ca: Option<PublicCa>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Awaiting,
    Complete,
}
pub struct PublicCa {
    pub der: Vec<u8>,
    pub fingerprint: String,
}

fn storage(settings: &Bootstrap) -> Result<&Storage, Error> {
    let storage = settings.storage.as_ref().ok_or(Error::MissingStorage)?;
    if matches!(settings.lan.transport, Transport::Http) {
        return Err(Error::RequiresHttps);
    }
    if settings.lan.origins.is_empty() {
        return Err(Error::MissingOrigin);
    }
    Ok(storage)
}
fn key_path(storage: &Storage) -> PathBuf {
    storage
        .throttle_key
        .clone()
        .unwrap_or_else(|| storage.database.with_file_name("throttle.key"))
}
fn vacant(path: &Path) -> Result<(), io::ErrorKind> {
    match path.symlink_metadata() {
        Ok(_) => Err(io::ErrorKind::AlreadyExists),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.kind()),
    }
}

pub async fn initialize(
    settings: Bootstrap,
    signing_key: Option<PathBuf>,
) -> Result<Option<PublicCa>, Error> {
    let files = storage(&settings)?;
    let key = key_path(files);
    vacant(&key).map_err(Error::Key)?;
    vacant(&files.database).map_err(|kind| Error::Database(sqlite::Error::Io(kind)))?;
    if let Some(path) = &signing_key {
        issuance::preflight(&settings, path)?;
    }
    let database = SCHEMA.create(&files.database).await?;
    let ca = tokio::task::spawn_blocking(move || {
        ThrottleKey::create(&key).map_err(|e| Error::Key(e.kind()))?;
        signing_key
            .map(|path| issuance::create(&settings, &path))
            .transpose()
    })
    .await
    .map_err(|_| Error::Worker)??;
    let digest = ca.as_ref().map(|ca| issuance::fingerprint(&ca.der));
    database
        .write(move |tx| tx.execute("INSERT INTO installation VALUES(1,'awaiting',?1)", [digest]))
        .await?;
    database.shutdown(Duration::from_secs(10)).await?;
    Ok(ca)
}

async fn existing(settings: &Bootstrap) -> Result<(Database, Phase, Option<PublicCa>), Error> {
    let files = storage(settings)?;
    let database = SCHEMA
        .open(&files.database, files.backups.as_deref())
        .await?;
    let state = database
        .read(|db| {
            use tokio_rusqlite::rusqlite::OptionalExtension;
            db.query_row(
                "SELECT phase,local_ca_sha256,EXISTS(SELECT 1 FROM accounts)
             FROM installation WHERE singleton=1",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<[u8; 32]>>(1)?,
                        row.get::<_, bool>(2)?,
                    ))
                },
            )
            .optional()
        })
        .await?
        .ok_or(Error::NotProvisioned)?;
    let phase = match (state.0.as_str(), state.2) {
        ("awaiting", false) => Phase::Awaiting,
        ("complete", true) => Phase::Complete,
        _ => return Err(Error::InvalidState),
    };
    let ca = state
        .1
        .map(|digest| issuance::load(settings, digest))
        .transpose()?;
    Ok((database, phase, ca))
}

pub async fn open(settings: &Bootstrap) -> Result<Installation, Error> {
    let path = key_path(storage(settings)?);
    let throttle = tokio::task::spawn_blocking(move || ThrottleKey::load(&path))
        .await
        .map_err(|_| Error::Worker)?
        .map_err(|e| Error::Key(e.kind()))?;
    let (database, phase, local_ca) = existing(settings).await?;
    let origins = settings
        .lan
        .origins
        .iter()
        .map(|origin| origin.https())
        .collect();
    Ok(Installation {
        database,
        throttle,
        origins,
        phase,
        local_ca,
    })
}

pub async fn renew(settings: Bootstrap, signing_key: PathBuf) -> Result<(), Error> {
    storage(&settings)?;
    tokio::task::spawn_blocking(move || issuance::renew(&settings, &signing_key))
        .await
        .map_err(|_| Error::Worker)?
}

pub async fn replace_missing_key(settings: Bootstrap) -> Result<(), Error> {
    let path = key_path(storage(&settings)?);
    let (database, _, _) = existing(&settings).await?;
    tokio::task::spawn_blocking(move || ThrottleKey::create(&path))
        .await
        .map_err(|_| Error::Worker)?
        .map_err(|e| Error::Key(e.kind()))?;
    database
        .write(|tx| tx.execute("DELETE FROM password_failures WHERE length(bucket)=32", []))
        .await?;
    database.shutdown(Duration::from_secs(10)).await?;
    Ok(())
}
