//! Verify outside the database, then recheck the credential and both counters
//! under a write transaction. A delayed attempt never extends a lockout.
use crate::{
    adapters::passwords::{self, Bucket, Outcome, ThrottleKey, Verifier},
    identity::{AccountId, Username},
    password::Password,
};
use std::net::IpAddr;

pub struct Attempt {
    pub(crate) account: Option<AccountId>,
    pub(crate) unknown: Bucket,
    pub(crate) source: Bucket,
    pub(crate) revision: Option<[u8; 16]>,
}
pub enum Admission {
    Delayed,
    Allowed(Attempt, Option<Verifier>),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Denied,
    Busy,
    Unavailable,
}

pub trait Passwords: Sync {
    fn admit(
        &self,
        name: Username,
        unknown: Bucket,
        source: Bucket,
        now: i64,
    ) -> impl Future<Output = Result<Admission, Error>> + Send;
    fn finish(
        &self,
        attempt: Attempt,
        outcome: Outcome,
        now: i64,
    ) -> impl Future<Output = Result<AccountId, Error>> + Send;
    fn has_password(&self, id: AccountId) -> impl Future<Output = Result<bool, Error>> + Send;
    fn set_password(
        &self,
        id: AccountId,
        verifier: Verifier,
    ) -> impl Future<Output = Result<(), Error>> + Send;
}

pub async fn authenticate(
    db: &impl Passwords,
    key: &ThrottleKey,
    source: IpAddr,
    name: Username,
    input: &str,
    now: i64,
) -> Result<AccountId, Error> {
    let password = Password::parse(input).map_err(|_| Error::Denied)?;
    let unknown = key.unknown(&name);
    let Admission::Allowed(attempt, verifier) =
        db.admit(name, unknown, key.source(source), now).await?
    else {
        return Err(Error::Denied);
    };
    let outcome = passwords::verify(password, verifier)
        .await
        .map_err(|e| match e {
            passwords::Error::Busy => Error::Busy,
            _ => Error::Unavailable,
        })?;
    db.finish(attempt, outcome, now).await
}
