//! Installed calendar connection lifecycle. The ordinary dashboard never sees
//! credentials, provider URLs or discovery tickets.
use super::{
    connection::{self, Connections, Secret, Secrets, Selection},
    sessions::Key,
};
use crate::{
    adapters::{
        bootstrap::OpenBao,
        caldav::{Collection, Credentials, ICloud},
        openbao::Store,
        outbound::{self, Connection, Failure, Policy},
        sqlite::Database,
    },
    calendar::Window,
    telemetry::Telemetry,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Disabled,
    Store,
    Database,
    Authentication,
    Provider,
    Stale,
    Capacity,
    Invalid,
}

fn provider(error: outbound::Error) -> Error {
    match error {
        outbound::Error::Upstream(Failure::Authentication) => Error::Authentication,
        _ => Error::Provider,
    }
}

pub(crate) mod personal;
struct Draft {
    personal: Option<personal::Binding>,
    created: Instant,
    ticket: Uuid,
    revision: i64,
    secret: Secret,
    choices: Vec<Collection>,
}

pub struct Options {
    pub ticket: Uuid,
    pub names: Vec<String>,
}

pub struct Provider {
    pub(crate) db: Arc<Database>,
    pub(crate) cloud: Option<ICloud>,
    pub(crate) store: Option<Store>,
    pub(crate) feed: super::feed::Feed,
    drafts: Mutex<HashMap<Key, Draft>>,
}

pub fn client(telemetry: Telemetry, builder: reqwest::ClientBuilder) -> Result<ICloud, Error> {
    let connection = Connection::new(Policy::default(), telemetry).map_err(|_| Error::Provider)?;
    ICloud::new(connection, builder).map_err(|_| Error::Provider)
}

impl Provider {
    pub async fn new(
        db: Arc<Database>,
        config: Option<&OpenBao>,
        cloud: Option<ICloud>,
        telemetry: Telemetry,
    ) -> Self {
        let store = match (config, Connection::new(Policy::default(), telemetry)) {
            (Some(config), Ok(connection)) => Store::new(config, connection).await.ok(),
            _ => None,
        };
        Self {
            db,
            store,
            cloud,
            feed: Default::default(),
            drafts: Mutex::default(),
        }
    }
    pub fn available(&self) -> bool {
        self.store.is_some() && self.cloud.is_some()
    }
    pub(crate) fn prune(&self) {
        if let Ok(mut drafts) = self.drafts.lock() {
            drafts.retain(|_, item| item.created.elapsed() < Duration::from_secs(300));
        }
    }
    pub(crate) fn discard(&self, key: Key) {
        if let Ok(mut drafts) = self.drafts.lock() {
            drafts.remove(&key);
        }
    }
    pub(crate) async fn discover(
        &self,
        key: Key,
        input: Option<Secret>,
        revision: i64,
    ) -> Result<Options, Error> {
        self.discard(key);
        let store = self.store.as_ref().ok_or(Error::Disabled)?;
        let snapshot = self.db.snapshot().await.map_err(|_| Error::Database)?;
        if snapshot.revision != revision {
            return Err(Error::Stale);
        }
        let secret = match input {
            Some(input) => input,
            None => store
                .load(snapshot.selection.ok_or(Error::Stale)?.secret)
                .await
                .map_err(|_| Error::Store)?,
        };
        let credentials = Credentials::new(secret.account.clone(), secret.password.clone())
            .map_err(|_| Error::Invalid)?;
        let choices = self
            .cloud
            .as_ref()
            .ok_or(Error::Disabled)?
            .discover(&credentials)
            .await
            .map_err(provider)?;
        let ticket = Uuid::new_v4();
        let names = choices.iter().map(|item| item.name.clone()).collect();
        self.prune();
        let mut drafts = self.drafts.lock().map_err(|_| Error::Capacity)?;
        if drafts.len() >= 16 {
            return Err(Error::Capacity);
        }
        if !choices.is_empty() {
            drafts.insert(
                key,
                Draft {
                    personal: None,
                    created: Instant::now(),
                    ticket,
                    revision,
                    secret,
                    choices,
                },
            );
        }
        Ok(Options { ticket, names })
    }
    pub(crate) async fn prepare(
        &self,
        key: Key,
        ticket: &str,
        index: usize,
    ) -> Result<(i64, Selection), Error> {
        self.prune();
        let draft = self
            .drafts
            .lock()
            .map_err(|_| Error::Capacity)?
            .remove(&key)
            .ok_or(Error::Stale)?;
        if draft.personal.is_some() || draft.ticket.to_string() != ticket {
            return Err(Error::Stale);
        }
        let choice = draft.choices.get(index).ok_or(Error::Invalid)?;
        let now = jiff::Timestamp::now()
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .date();
        let window = Window::new(
            now..now.tomorrow().map_err(|_| Error::Invalid)?,
            &jiff::tz::TimeZone::UTC,
        )
        .map_err(|_| Error::Invalid)?;
        let credentials =
            Credentials::new(draft.secret.account.clone(), draft.secret.password.clone())
                .map_err(|_| Error::Invalid)?;
        let probe = self
            .cloud
            .as_ref()
            .ok_or(Error::Disabled)?
            .read(&credentials, choice.reference(), &window)
            .await
            .map_err(provider)?;
        if probe.incomplete {
            return Err(Error::Provider);
        }
        let selection = connection::stage(
            self.db.as_ref(),
            self.store.as_ref().ok_or(Error::Disabled)?,
            &draft.secret,
            choice.reference().to_owned(),
            choice.name.clone(),
        )
        .await
        .map_err(|_| Error::Store)?;
        Ok((draft.revision, selection))
    }
    pub async fn cleanup(&self) -> Result<(), Error> {
        self.prune();
        connection::cleanup(
            self.db.as_ref(),
            self.store.as_ref().ok_or(Error::Disabled)?,
        )
        .await
        .map_err(|_| Error::Store)
    }
}
