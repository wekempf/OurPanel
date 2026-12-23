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
    SetupCode(io::ErrorKind),
    InvalidState,
    RecoveryUnavailable,
    ActiveAdministratorRequired,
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
    pub openbao: Option<super::bootstrap::OpenBao>,
    pub database: std::sync::Arc<Database>,
    pub setup_code: Option<SetupCode>,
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

pub struct SetupCode(aws_lc_rs::digest::Digest);
impl SetupCode {
    fn read(path: &Path) -> Result<Self, Error> {
        use std::io::Read;
        let file = std::fs::File::open(path).map_err(|e| Error::SetupCode(e.kind()))?;
        let mut text = String::new();
        if !file
            .metadata()
            .map_err(|e| Error::SetupCode(e.kind()))?
            .is_file()
        {
            return Err(Error::SetupCode(io::ErrorKind::InvalidInput));
        }
        file.take(4097)
            .read_to_string(&mut text)
            .map_err(|e| Error::SetupCode(e.kind()))?;
        let code = text.trim_end_matches(['\r', '\n']);
        if text.len() > 4096 || code.trim().is_empty() || code.chars().any(char::is_control) {
            return Err(Error::SetupCode(io::ErrorKind::InvalidData));
        }
        Ok(Self(aws_lc_rs::digest::digest(
            &aws_lc_rs::digest::SHA256,
            code.as_bytes(),
        )))
    }
    pub fn accepts(&self, text: &str) -> bool {
        let supplied = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, text.as_bytes());
        aws_lc_rs::constant_time::verify_slices_are_equal(self.0.as_ref(), supplied.as_ref())
            .is_ok()
    }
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
    let setup_code = if phase == Phase::Awaiting
        && let Some(file) = settings.setup_code_file.clone()
    {
        Some(
            tokio::task::spawn_blocking(move || SetupCode::read(&file))
                .await
                .map_err(|_| Error::Worker)??,
        )
    } else {
        None
    };
    Ok(Installation {
        openbao: settings.openbao.clone(),
        database: std::sync::Arc::new(database),
        setup_code,
        throttle,
        origins,
        phase,
        local_ca,
    })
}

pub async fn recover_admin(settings: Bootstrap, name: &str) -> Result<String, Error> {
    use crate::{
        application::{administration, setup::Setup},
        identity::Username,
    };
    let username =
        Username::new(name.to_owned()).map_err(|_| Error::ActiveAdministratorRequired)?;
    let installation = open(&settings).await?;
    let db = &installation.database;
    let home = db
        .household()
        .await
        .map_err(|_| Error::RecoveryUnavailable)?
        .ok_or(Error::NotProvisioned)?;
    if !installation.origins.contains(&home.origin) {
        return Err(Error::MissingOrigin);
    }
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let token = db
        .recover_admin(username, now)
        .await
        .map_err(|error| match error {
            administration::Error::Invalid => Error::ActiveAdministratorRequired,
            _ => Error::RecoveryUnavailable,
        })?;
    db.shutdown(Duration::from_secs(10)).await?;
    Ok(format!("{}/enroll#{}", home.origin, token.encode()))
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
