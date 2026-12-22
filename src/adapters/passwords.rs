//! Bounded blocking work. Neither password inputs nor verifiers implement Debug.
use crate::{
    identity::Username,
    password::{Password, Policy, Violation},
};
use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use aws_lc_rs::{digest, hmac, rand};
use std::{
    fs,
    io::{self, Read, Write},
    net::IpAddr,
    path::Path,
};
use tokio::sync::Semaphore;

const COMMON: &[u8] = include_bytes!("passwords/common.bin");
static CAPACITY: Semaphore = Semaphore::const_new(2);
const MEMORY: u32 = 65536;
const PASSES: u32 = 3;
const LANES: u32 = 4;

pub fn common(password: &Password) -> bool {
    let hash = digest::digest(&digest::SHA256, password.text().to_lowercase().as_bytes());
    COMMON
        .as_chunks::<32>()
        .0
        .binary_search_by(|entry| entry.as_slice().cmp(hash.as_ref()))
        .is_ok()
}

pub struct ThrottleKey(hmac::Key);
#[derive(Clone, Copy)]
pub struct Bucket(pub(crate) [u8; 32]);
impl ThrottleKey {
    pub fn create(path: &Path) -> io::Result<()> {
        let mut bytes = [0; 32];
        rand::fill(&mut bytes).map_err(|_| io::ErrorKind::Other)?;
        let mut options = fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(path)?;
        file.write_all(&bytes)?;
        file.sync_all()
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        if !fs::symlink_metadata(path)?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut file = fs::File::open(path)?;
        let mut bytes = [0; 32];
        file.read_exact(&mut bytes)?;
        if file.read(&mut [0])? != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self(hmac::Key::new(hmac::HMAC_SHA256, &bytes)))
    }
    fn bucket(&self, value: &str) -> Bucket {
        let mut result = [0; 32];
        result.copy_from_slice(hmac::sign(&self.0, value.as_bytes()).as_ref());
        Bucket(result)
    }
    pub fn source(&self, ip: IpAddr) -> Bucket {
        self.bucket(&format!("source:{}", ip.to_canonical()))
    }
    pub fn unknown(&self, name: &Username) -> Bucket {
        self.bucket(&format!("missing:{}", name.as_str().to_ascii_lowercase()))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Busy,
    Worker,
    Hash,
    InvalidRecord,
    Policy(Violation),
}
pub struct Verifier(pub(crate) String);
pub enum Outcome {
    Rejected,
    Verified,
    Upgrade(Verifier),
}

fn hash(password: &Password) -> Result<Verifier, Error> {
    let params = Params::new(MEMORY, PASSES, LANES, Some(32)).map_err(|_| Error::Hash)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(password.text().as_bytes())
        .map(|v| Verifier(v.to_string()))
        .map_err(|_| Error::Hash)
}
fn parse(value: &str) -> Result<(PasswordHash, bool), Error> {
    if value.len() > 256 {
        return Err(Error::InvalidRecord);
    }
    let phc = PasswordHash::new(value).map_err(|_| Error::InvalidRecord)?;
    let params = Params::try_from(&phc).map_err(|_| Error::InvalidRecord)?;
    if phc.algorithm.as_str() != "argon2id"
        || phc.version != Some(19)
        || params.m_cost() > MEMORY
        || params.t_cost() > PASSES
        || params.p_cost() > LANES
        || params.output_len() != Some(32)
        || phc.salt.as_ref().is_none_or(|salt| salt.len() < 16)
        || !params.keyid().is_empty()
        || !params.data().is_empty()
    {
        return Err(Error::InvalidRecord);
    }
    Ok((
        phc,
        (params.m_cost(), params.t_cost(), params.p_cost()) != (MEMORY, PASSES, LANES),
    ))
}
async fn run<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    let slot = CAPACITY.try_acquire().map_err(|_| Error::Busy)?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        job()
    })
    .await
    .map_err(|_| Error::Worker)?
}

pub async fn prepare(policy: Policy, password: Password) -> Result<Verifier, Error> {
    policy
        .check(&password, policy.reject_common && common(&password))
        .map_err(Error::Policy)?;
    run(move || hash(&password)).await
}

pub async fn verify(password: Password, stored: Option<Verifier>) -> Result<Outcome, Error> {
    run(move || {
        let Some(verifier) = stored else {
            hash(&password)?;
            return Ok(Outcome::Rejected);
        };
        let (phc, upgrade) = parse(&verifier.0)?;
        match Argon2::default().verify_password(password.text().as_bytes(), &phc) {
            Ok(()) if upgrade => Ok(Outcome::Upgrade(hash(&password)?)),
            Ok(()) => Ok(Outcome::Verified),
            Err(argon2::password_hash::Error::PasswordInvalid) => Ok(Outcome::Rejected),
            Err(_) => Err(Error::InvalidRecord),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocklist_comparison_is_case_insensitive() {
        let value = Password::parse("PaSsWoRd").unwrap();

        assert!(common(&value));
    }

    #[test]
    fn verifier_bounds_are_checked_before_allocating_memory() {
        for params in ["m=65537,t=3,p=4", "m=65536,t=4,p=4", "m=65536,t=3,p=5"] {
            let encoded = format!(
                "$argon2id$v=19${params}${}${}",
                "A".repeat(22),
                "A".repeat(43)
            );

            assert!(
                matches!(parse(&encoded), Err(Error::InvalidRecord)),
                "{params}"
            );
        }
    }

    #[tokio::test]
    async fn a_third_operation_is_rejected_without_queueing() {
        let _slots = CAPACITY.try_acquire_many(2).unwrap();

        let result = run(|| Ok(())).await;

        assert_eq!(result, Err(Error::Busy));
    }
}
