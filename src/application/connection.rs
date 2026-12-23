//! Calendar connection metadata and the private credential-store boundary.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Secret {
    pub account: String,
    pub password: String,
}

pub struct Selection {
    pub secret: Uuid,
    pub reference: String,
    pub name: String,
}

pub struct Snapshot {
    pub revision: i64,
    pub selection: Option<Selection>,
}

pub trait Connections {
    type Error;
    fn snapshot(&self) -> impl Future<Output = Result<Snapshot, Self::Error>> + Send;
    fn reserve(&self, id: Uuid) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn replace(
        &self,
        expected: i64,
        next: Option<Selection>,
    ) -> impl Future<Output = Result<bool, Self::Error>> + Send;
    fn retired(&self) -> impl Future<Output = Result<Vec<Uuid>, Self::Error>> + Send;
    fn forget(&self, id: Uuid) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

#[derive(Debug, PartialEq, Eq)]
pub enum StageError<D, S> {
    Database(D),
    Store(S),
    Verification,
}

/// Stage only after the provider has accepted the credentials and selected
/// calendar. The caller must recheck access and the revision before activation.
pub async fn stage<D: Connections, S: Secrets>(
    db: &D,
    store: &S,
    value: &Secret,
    reference: String,
    name: String,
) -> Result<Selection, StageError<D::Error, S::Error>> {
    let secret = Uuid::new_v4();
    db.reserve(secret).await.map_err(StageError::Database)?;
    store
        .create(secret, value)
        .await
        .map_err(StageError::Store)?;
    let saved = store.load(secret).await.map_err(StageError::Store)?;
    if saved.account != value.account || saved.password != value.password {
        return Err(StageError::Verification);
    }
    Ok(Selection {
        secret,
        reference,
        name,
    })
}

/// Never roll back an active selection because its predecessor could not be
/// deleted. Leave failed work durable for the next cleanup pass.
pub async fn cleanup<D: Connections, S: Secrets>(
    db: &D,
    store: &S,
) -> Result<(), StageError<D::Error, S::Error>> {
    for id in db.retired().await.map_err(StageError::Database)? {
        store.remove(id).await.map_err(StageError::Store)?;
        db.forget(id).await.map_err(StageError::Database)?;
    }
    Ok(())
}

pub trait Secrets {
    type Error;
    fn create(
        &self,
        id: Uuid,
        secret: &Secret,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    fn load(&self, id: Uuid) -> impl Future<Output = Result<Secret, Self::Error>> + Send;
    fn remove(&self, id: Uuid) -> impl Future<Output = Result<(), Self::Error>> + Send;
}
