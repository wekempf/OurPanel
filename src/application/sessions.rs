//! Server-owned browser sessions. Only hashes cross the persistence port.
use crate::{
    identity::{AccountId, Membership},
    session::{self, Activity, ElevationPolicy, Grants, Requirement},
};
use aws_lc_rs::{constant_time, digest, rand};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[derive(Clone)]
pub struct Token([u8; 32]);

impl Token {
    pub(crate) fn generate() -> Result<Self, Error> {
        let mut bytes = [0; 32];
        rand::fill(&mut bytes).map_err(|_| Error::Randomness)?;
        Ok(Self(bytes))
    }
    pub fn parse(value: &str) -> Option<Self> {
        if value.len() != 43 {
            return None;
        }
        let mut bytes = [0; 32];
        URL_SAFE_NO_PAD.decode_slice(value, &mut bytes).ok()?;
        Some(Self(bytes))
    }
    pub fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0)
    }
    fn matches(&self, other: &Self) -> bool {
        constant_time::verify_slices_are_equal(&self.0, &other.0).is_ok()
    }
    pub(crate) fn key(&self) -> Key {
        let mut hash = [0; 32];
        hash.copy_from_slice(digest::digest(&digest::SHA256, &self.0).as_ref());
        Key(hash)
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub struct Key(pub(crate) [u8; 32]);

#[derive(Clone, Copy)]
pub struct Record {
    pub policy: Option<ElevationPolicy>,
    pub account: AccountId,
    pub membership: Membership,
    pub revision: u64,
    pub last_active: u64,
    pub device: Uuid,
}

pub struct Device {
    pub(crate) key: Key,
    pub id: Uuid,
    pub created: u64,
    pub last_active: u64,
}

#[derive(Clone, Copy)]
pub enum Revoke {
    Current,
    Device(Uuid),
    Everywhere,
}

pub trait Store: Send + Sync {
    type Failure;
    fn create(
        &self,
        account: AccountId,
        key: Key,
        now: u64,
    ) -> impl Future<Output = Result<bool, Self::Failure>> + Send;
    fn load(&self, key: Key) -> impl Future<Output = Result<Option<Record>, Self::Failure>> + Send;
    fn rotate(
        &self,
        old: Key,
        new: Key,
        revision: u64,
        now: u64,
    ) -> impl Future<Output = Result<bool, Self::Failure>> + Send;
    fn touch(&self, key: Key, now: u64)
    -> impl Future<Output = Result<bool, Self::Failure>> + Send;
    fn devices(&self, key: Key) -> impl Future<Output = Result<Vec<Device>, Self::Failure>> + Send;
    fn revoke(
        &self,
        key: Key,
        scope: Revoke,
    ) -> impl Future<Output = Result<bool, Self::Failure>> + Send;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Randomness,
    Unavailable,
    Unauthorized,
    Forbidden,
    Csrf,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Guest {
    Http,
    Https,
    RemoteSignIn,
}

#[derive(Clone)]
struct Local {
    csrf: Token,
    document: Option<Token>,
    grants: Grants,
    last: u64,
    revision: u64,
}

impl Local {
    fn new(last: u64, revision: u64) -> Result<Self, Error> {
        Ok(Self {
            csrf: Token::generate()?,
            document: None,
            grants: Grants::default(),
            last,
            revision,
        })
    }
}

#[derive(Default)]
struct Memory {
    guests: HashMap<Key, (Guest, Local)>,
    users: HashMap<Key, Local>,
}

const CAPACITY: usize = 1024;

impl Memory {
    fn remember(&mut self, key: Key, local: Local) {
        if self.users.len() >= CAPACITY
            && !self.users.contains_key(&key)
            && let Some(oldest) = self
                .users
                .iter()
                .min_by_key(|(_, v)| v.last)
                .map(|(k, _)| *k)
        {
            self.users.remove(&oldest);
        }
        self.users.insert(key, local);
    }
}

/// A one-request snapshot, not a bearer credential. Never cache across requests.
#[derive(Clone)]
pub struct Session {
    key: Key,
    local: Local,
    record: Option<Record>,
}

impl Session {
    pub(crate) fn binding(&self) -> Key {
        self.key
    }

    fn check_lifetime(&self, now: u64) -> Result<(), Error> {
        let limit = if self.record.is_some() {
            session::ORDINARY
        } else {
            session::ANONYMOUS
        };
        if session::live(self.local.last, now, limit) {
            Ok(())
        } else {
            Err(Error::Unauthorized)
        }
    }

    pub fn account(&self) -> Option<AccountId> {
        self.record.map(|r| r.account)
    }
    pub fn recently_elevated(&self, now: u64) -> bool {
        self.local.grants.recently_elevated(now)
    }
    pub fn device(&self) -> Option<Uuid> {
        self.record.map(|r| r.device)
    }
    pub fn csrf(&self) -> String {
        self.local.csrf.encode()
    }
    pub fn check_csrf(&self, supplied: &Token) -> Result<(), Error> {
        if self.local.csrf.matches(supplied) {
            Ok(())
        } else {
            Err(Error::Csrf)
        }
    }
}

pub struct Issued {
    pub cookie: Token,
    pub csrf: String,
    pub document: Option<String>,
}

pub enum Transition {
    PersonalReauthentication,
    Elevate,
    Exit,
}

pub struct Sessions<S> {
    store: Arc<S>,
    policy: ElevationPolicy,
    memory: Mutex<Memory>,
}

impl<S: Store> Sessions<S> {
    pub fn new(store: Arc<S>, policy: ElevationPolicy) -> Self {
        Self {
            store,
            policy,
            memory: Mutex::default(),
        }
    }
    fn memory(&self) -> Result<std::sync::MutexGuard<'_, Memory>, Error> {
        self.memory.lock().map_err(|_| Error::Unavailable)
    }

    pub fn anonymous(&self, transport: Guest, now: u64) -> Result<Issued, Error> {
        let cookie = Token::generate()?;
        let local = Local::new(now, 0)?;
        let csrf = local.csrf.encode();
        let mut memory = self.memory()?;
        let guests = &mut memory.guests;
        if guests.len() >= CAPACITY
            && let Some(oldest) = guests
                .iter()
                .min_by_key(|(_, (_, v))| v.last)
                .map(|(k, _)| *k)
        {
            guests.remove(&oldest);
        }
        guests.insert(cookie.key(), (transport, local));
        Ok(Issued {
            cookie,
            csrf,
            document: None,
        })
    }

    pub fn guest(&self, cookie: &Token, transport: Guest, now: u64) -> Result<Session, Error> {
        let key = cookie.key();
        let memory = self.memory()?;
        let (_, local) = memory
            .guests
            .get(&key)
            .filter(|(kind, v)| {
                *kind == transport && session::live(v.last, now, session::ANONYMOUS)
            })
            .ok_or(Error::Unauthorized)?;
        Ok(Session {
            key,
            local: local.clone(),
            record: None,
        })
    }

    /// Called only after a credential verifier succeeds, never from a supplied account ID alone.
    pub async fn login(&self, account: AccountId, now: u64) -> Result<Issued, Error> {
        let cookie = Token::generate()?;
        let local = Local::new(now, 0)?;
        let csrf = local.csrf.encode();
        if !self
            .store
            .create(account, cookie.key(), now)
            .await
            .map_err(|_| Error::Unavailable)?
        {
            return Err(Error::Unauthorized);
        }
        self.memory()?.remember(cookie.key(), local);
        Ok(Issued {
            cookie,
            csrf,
            document: None,
        })
    }

    pub async fn authenticated(&self, cookie: &Token, now: u64) -> Result<Session, Error> {
        let key = cookie.key();
        let record = self
            .store
            .load(key)
            .await
            .map_err(|_| Error::Unavailable)?
            .ok_or(Error::Unauthorized)?;
        let mut memory = self.memory()?;
        let cached = memory.users.get(&key);
        let last = cached.map_or(record.last_active, |v| v.last.max(record.last_active));
        if !session::live(last, now, session::ORDINARY)
            || record.membership.ordinary_access().is_none()
        {
            return Err(Error::Unauthorized);
        }
        let local = match cached {
            Some(local) if local.revision == record.revision => local.clone(),
            Some(local) if local.revision > record.revision => return Err(Error::Unauthorized),
            _ => {
                let local = Local::new(last, record.revision)?;
                memory.remember(key, local.clone());
                local
            }
        };
        Ok(Session {
            key,
            local,
            record: Some(record),
        })
    }

    pub fn authorize(
        &self,
        session: &Session,
        requirement: Requirement,
        document: Option<&Token>,
        now: u64,
    ) -> Result<(), Error> {
        session.check_lifetime(now)?;
        let Some(record) = session.record else {
            return if requirement == Requirement::Dashboard {
                Ok(())
            } else {
                Err(Error::Unauthorized)
            };
        };
        let local = &session.local;
        let proof = local
            .document
            .as_ref()
            .zip(document)
            .is_some_and(|(a, b)| a.matches(b));
        let access = local
            .grants
            .access(
                record.membership,
                record.policy.unwrap_or(self.policy),
                now,
                proof,
            )
            .ok_or(Error::Unauthorized)?;
        if !requirement.allowed(access, local.grants.fresh(now)) {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    /// Only verified deliberate actions may call this. Administrative events require
    /// a currently valid grant, including the document proof in zero mode.
    pub async fn activity(
        &self,
        session: &Session,
        activity: Activity,
        document: Option<&Token>,
        now: u64,
    ) -> Result<(), Error> {
        session.check_lifetime(now)?;
        if activity == Activity::Background {
            return Ok(());
        }
        if activity == Activity::Administration {
            self.authorize(session, Requirement::Users, document, now)?;
        }
        {
            let mut memory = self.memory()?;
            let local = if session.record.is_some() {
                memory.users.get_mut(&session.key)
            } else {
                memory.guests.get_mut(&session.key).map(|(_, v)| v)
            }
            .ok_or(Error::Unauthorized)?;
            if !local.csrf.matches(&session.local.csrf) {
                return Err(Error::Unauthorized);
            }
            local.last = local.last.max(now);
            if activity == Activity::Administration {
                local.grants.administrative_activity(now);
            }
        }
        if let Some(record) = session.record
            && now.saturating_sub(record.last_active) >= session::CHECKPOINT
            && !self
                .store
                .touch(session.key, now)
                .await
                .map_err(|_| Error::Unavailable)?
        {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }

    /// Elevate and personal reauthentication require fresh credential verification by the caller.
    pub async fn transition(
        &self,
        session: &Session,
        change: Transition,
        now: u64,
    ) -> Result<Issued, Error> {
        session.check_lifetime(now)?;
        let record = session.record.ok_or(Error::Unauthorized)?;
        let mut local = session.local.clone();
        let mut document = None;
        match change {
            Transition::PersonalReauthentication => local.grants.reauthenticate(now),
            Transition::Elevate => {
                record
                    .membership
                    .elevated_access()
                    .ok_or(Error::Forbidden)?;
                local.grants.elevate(now);
                local.document = if record.policy.unwrap_or(self.policy).document_only() {
                    Some(Token::generate()?)
                } else {
                    None
                };
                document = local.document.as_ref().map(Token::encode);
            }
            Transition::Exit => {
                local.grants.exit();
                local.document = None;
            }
        }
        local.last = now;
        local.csrf = Token::generate()?;
        let cookie = Token::generate()?;
        let issued = Issued {
            csrf: local.csrf.encode(),
            document,
            cookie,
        };
        if !self
            .store
            .rotate(session.key, issued.cookie.key(), record.revision, now)
            .await
            .map_err(|_| Error::Unavailable)?
        {
            return Err(Error::Unauthorized);
        }
        let mut memory = self.memory()?;
        memory.users.remove(&session.key);
        memory.remember(issued.cookie.key(), local);
        Ok(issued)
    }

    pub async fn devices(&self, session: &Session, now: u64) -> Result<Vec<Device>, Error> {
        self.authorize(session, Requirement::Account, None, now)?;
        let mut devices = self
            .store
            .devices(session.key)
            .await
            .map_err(|_| Error::Unavailable)?;
        let memory = self.memory()?;
        for device in &mut devices {
            if let Some(local) = memory.users.get(&device.key) {
                device.last_active = device.last_active.max(local.last);
            }
        }
        devices.retain(|d| session::live(d.last_active, now, session::ORDINARY));
        Ok(devices)
    }

    pub async fn revoke(&self, session: &Session, scope: Revoke, now: u64) -> Result<(), Error> {
        let required = match scope {
            Revoke::Current => Requirement::Account,
            _ => Requirement::FreshAccount,
        };
        self.authorize(session, required, None, now)?;
        if !self
            .store
            .revoke(session.key, scope)
            .await
            .map_err(|_| Error::Unavailable)?
        {
            return Err(Error::Unauthorized);
        }
        if matches!(scope, Revoke::Current | Revoke::Everywhere) {
            self.memory()?.users.remove(&session.key);
        }
        Ok(())
    }
}
