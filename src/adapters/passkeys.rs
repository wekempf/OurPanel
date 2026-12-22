//! WebAuthn state stays in this process. Each instance accepts one exact
//! configured origin, even when multiple origins share the same RP ID.
use crate::{
    application::{
        passkeys::{Credential, Error, Registered, Store},
        sessions::{Key, Session},
    },
    identity::{AccountId, DisplayName, Username},
};
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashMap, sync::Mutex};
use webauthn_rs::prelude::*;

const LIMIT: usize = 1024;
const LIFETIME: u64 = 300;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Enrollment {
    Setup,
    Invitation,
    Recovery,
    Add,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Authentication {
    SignIn,
    Personal,
    Administration,
}

#[derive(Serialize)]
pub struct Challenge {
    pub ticket: String,
    pub options: Value,
}

enum State {
    Register(Enrollment, AccountId, PasskeyRegistration),
    Discover(DiscoverableAuthentication),
    Named(Authentication, AccountId, PasskeyAuthentication),
}
struct Pending {
    issued: u64,
    binding: Key,
    state: State,
}

pub struct Ceremonies {
    server: Webauthn,
    pending: Mutex<HashMap<Uuid, Pending>>,
}

fn decode(row: &Credential) -> Result<Passkey, Error> {
    let key: Passkey = serde_json::from_str(&row.data).map_err(|_| Error::Unavailable)?;
    if key.cred_id().as_slice() != row.id {
        return Err(Error::Unavailable);
    }
    Ok(key)
}
fn encode(key: &Passkey) -> Result<Credential, Error> {
    let id = key.cred_id().to_vec();
    let data = serde_json::to_string(key).map_err(|_| Error::Unavailable)?;
    if !(1..=1023).contains(&id.len()) || data.len() > 65536 {
        return Err(Error::Rejected);
    }
    Ok(Credential { id, data })
}

impl Ceremonies {
    pub fn new(rp: &str, origin: &str) -> Result<Self, Error> {
        let url = Url::parse(origin).map_err(|_| Error::Origin)?;
        if url.scheme() != "https"
            || url.origin().ascii_serialization() != origin
            || url.domain().is_none()
            || rp.is_empty()
        {
            return Err(Error::Origin);
        }
        let server = WebauthnBuilder::new(rp, &url)
            .map_err(|_| Error::Origin)?
            .rp_name("OurPanel")
            .build()
            .map_err(|_| Error::Origin)?;
        Ok(Self {
            server,
            pending: Mutex::default(),
        })
    }
    fn issue(
        &self,
        binding: Key,
        now: u64,
        options: Value,
        state: State,
    ) -> Result<Challenge, Error> {
        let mut cache = self.pending.lock().map_err(|_| Error::Unavailable)?;
        cache.retain(|_, value| now.saturating_sub(value.issued) < LIFETIME);
        if cache.len() >= LIMIT {
            return Err(Error::Capacity);
        }
        let id = Uuid::new_v4();
        cache.insert(
            id,
            Pending {
                issued: now,
                binding,
                state,
            },
        );
        Ok(Challenge {
            ticket: id.to_string(),
            options,
        })
    }
    fn take(&self, binding: Key, ticket: &str, now: u64) -> Result<State, Error> {
        let id = Uuid::parse_str(ticket).map_err(|_| Error::Rejected)?;
        let item = self
            .pending
            .lock()
            .map_err(|_| Error::Unavailable)?
            .remove(&id)
            .ok_or(Error::Rejected)?;
        if binding != item.binding || now < item.issued || now - item.issued >= LIFETIME {
            return Err(Error::Rejected);
        }
        Ok(item.state)
    }
    pub fn enroll(
        &self,
        session: &Session,
        purpose: Enrollment,
        subject: Subject<'_>,
        existing: &[Credential],
        now: u64,
    ) -> Result<Challenge, Error> {
        if purpose == Enrollment::Add && session.account() != Some(subject.owner) {
            return Err(Error::Rejected);
        }
        let exclude = existing.iter().map(|row| row.id.clone()).collect();
        let (options, state) = self
            .server
            .start_passkey_registration(
                Uuid::from_bytes(subject.owner.bytes()),
                subject.username.as_str(),
                subject.display.as_str(),
                Some(exclude),
            )
            .map_err(|_| Error::Rejected)?;
        let mut options = serde_json::to_value(options).map_err(|_| Error::Unavailable)?;
        let selection = &mut options["publicKey"]["authenticatorSelection"];
        selection["residentKey"] = Value::from("required");
        selection["requireResidentKey"] = Value::Bool(true);
        self.issue(
            session.binding(),
            now,
            options,
            State::Register(purpose, subject.owner, state),
        )
    }
    pub fn registered(
        &self,
        session: &Session,
        purpose: Enrollment,
        ticket: &str,
        response: Value,
        now: u64,
    ) -> Result<Registered, Error> {
        let State::Register(expected, owner, state) = self.take(session.binding(), ticket, now)?
        else {
            return Err(Error::Rejected);
        };
        if expected != purpose {
            return Err(Error::Rejected);
        }
        let response: RegisterPublicKeyCredential =
            serde_json::from_value(response).map_err(|_| Error::Rejected)?;
        if response.type_ != "public-key"
            || response.extensions.cred_props.as_ref().and_then(|p| p.rk) == Some(false)
        {
            return Err(Error::Rejected);
        }
        let key = self
            .server
            .finish_passkey_registration(&response, &state)
            .map_err(|_| Error::Rejected)?;
        if key.cred_id().as_slice() != response.raw_id {
            return Err(Error::Rejected);
        }
        Ok(Registered {
            owner,
            credential: encode(&key)?,
        })
    }
    pub fn discover(&self, session: &Session, now: u64) -> Result<Challenge, Error> {
        let (options, state) = self
            .server
            .start_discoverable_authentication()
            .map_err(|_| Error::Unavailable)?;
        let mut options = serde_json::to_value(options).map_err(|_| Error::Unavailable)?;
        if let Some(fields) = options.as_object_mut() {
            fields.remove("mediation");
        }
        self.issue(session.binding(), now, options, State::Discover(state))
    }
    pub async fn named(
        &self,
        store: &impl Store,
        session: &Session,
        purpose: Authentication,
        owner: AccountId,
        now: u64,
    ) -> Result<Challenge, Error> {
        if purpose != Authentication::SignIn && session.account() != Some(owner) {
            return Err(Error::Rejected);
        }
        let rows = store.credentials(owner).await?;
        if rows.is_empty() {
            return Err(Error::Rejected);
        }
        let keys = rows.iter().map(decode).collect::<Result<Vec<_>, _>>()?;
        let (options, state) = self
            .server
            .start_passkey_authentication(&keys)
            .map_err(|_| Error::Rejected)?;
        self.issue(
            session.binding(),
            now,
            serde_json::to_value(options).map_err(|_| Error::Unavailable)?,
            State::Named(purpose, owner, state),
        )
    }
    pub async fn authenticate(
        &self,
        store: &impl Store,
        session: &Session,
        purpose: Authentication,
        ticket: &str,
        response: Value,
        now: u64,
    ) -> Result<AccountId, Error> {
        let state = self.take(session.binding(), ticket, now)?;
        let response: PublicKeyCredential =
            serde_json::from_value(response).map_err(|_| Error::Rejected)?;
        if response.type_ != "public-key" {
            return Err(Error::Rejected);
        }
        let owner = match &state {
            State::Discover(_) if purpose == Authentication::SignIn => {
                let (handle, _) = self
                    .server
                    .identify_discoverable_authentication(&response)
                    .map_err(|_| Error::Rejected)?;
                AccountId::from_bytes(*handle.as_bytes()).ok_or(Error::Rejected)?
            }
            State::Named(expected, id, _) if purpose == *expected => *id,
            _ => return Err(Error::Rejected),
        };
        if response
            .response
            .user_handle
            .as_ref()
            .is_some_and(|handle| handle.as_slice() != owner.bytes())
        {
            return Err(Error::Rejected);
        }
        let previous = store
            .credentials(owner)
            .await?
            .into_iter()
            .find(|row| row.id == response.raw_id)
            .ok_or(Error::Rejected)?;
        let mut key = decode(&previous)?;
        let result = match state {
            State::Discover(state) => self
                .server
                .finish_discoverable_authentication_v2(&response, state, &key),
            State::Named(_, _, state) => {
                self.server.finish_passkey_authentication(&response, &state)
            }
            _ => return Err(Error::Rejected),
        }
        .map_err(|_| Error::Rejected)?;
        if !result.user_verified() || key.update_credential(&result).is_none() {
            return Err(Error::Rejected);
        }
        store
            .mark_used(
                owner,
                previous,
                encode(&key)?,
                i64::try_from(now).map_err(|_| Error::Rejected)?,
            )
            .await?;
        Ok(owner)
    }
}

#[cfg(test)]
mod tests;

pub struct Subject<'a> {
    pub owner: AccountId,
    pub username: &'a Username,
    pub display: &'a DisplayName,
}
