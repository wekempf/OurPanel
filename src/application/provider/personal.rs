use super::*;
use crate::adapters::sqlite::subscriptions::Choice;
use serde::{Deserialize, Serialize};

pub(super) struct Binding {
    owner: [u8; 16],
    revision: Option<String>,
}
#[derive(Serialize)]
pub(crate) struct Available {
    name: String,
    selected: bool,
    shared: bool,
    color: String,
}
#[derive(Serialize)]
pub(crate) struct Menu {
    ticket: String,
    choices: Vec<Available>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pick {
    index: usize,
    shared: bool,
    color: String,
}
pub(crate) struct Prepared {
    pub expected: Option<String>,
    pub candidate: Option<Uuid>,
    pub family: i64,
    pub choices: Vec<Choice>,
}
impl Provider {
    pub(crate) async fn find_personal(
        &self,
        key: Key,
        owner: [u8; 16],
        input: Option<Secret>,
    ) -> Result<Menu, Error> {
        self.discard(key);
        let login = self
            .db
            .personal_login(owner)
            .await
            .map_err(|_| Error::Database)?;
        let snapshot = self.db.snapshot().await.map_err(|_| Error::Database)?;
        let (secret, revision) = match (login, input) {
            (None, Some(value)) => (value, None),
            (Some(login), None) => (
                self.store
                    .as_ref()
                    .ok_or(Error::Disabled)?
                    .load(login.secret)
                    .await
                    .map_err(|_| Error::Store)?,
                Some(login.revision),
            ),
            _ => return Err(Error::Stale),
        };
        let credentials = Credentials::new(secret.account.clone(), secret.password.clone())
            .map_err(|_| Error::Invalid)?;
        let mut choices = self
            .cloud
            .as_ref()
            .ok_or(Error::Disabled)?
            .discover(&credentials)
            .await
            .map_err(provider)?;
        let mut seen = std::collections::HashSet::new();
        choices.retain(|c| {
            snapshot
                .selection
                .as_ref()
                .is_none_or(|f| f.reference != c.reference())
                && seen.insert(c.reference().to_string())
        });
        let active = self
            .db
            .subscriptions(Some(owner))
            .await
            .map_err(|_| Error::Database)?;
        let palette = [
            "#2676ad", "#a0588f", "#478251", "#c66c21", "#6958ac", "#008383",
        ];
        let menu = choices
            .iter()
            .enumerate()
            .map(|(index, c)| {
                let previous = active
                    .iter()
                    .find(|s| s.mine && s.selection.reference == c.reference());
                Available {
                    name: c.name.clone(),
                    selected: previous.is_some(),
                    shared: previous.is_some_and(|s| s.shared),
                    color: previous.map_or_else(
                        || palette[index % palette.len()].into(),
                        |s| s.color.clone(),
                    ),
                }
            })
            .collect();
        // Partial discovery must not silently unsubscribe a previously selected calendar.
        if active
            .iter()
            .any(|s| s.mine && !seen.contains(&s.selection.reference))
        {
            return Err(Error::Provider);
        }
        let ticket = Uuid::new_v4();
        self.prune();
        let mut drafts = self.drafts.lock().map_err(|_| Error::Capacity)?;
        if drafts.len() >= 16 {
            return Err(Error::Capacity);
        }
        if !choices.is_empty() {
            drafts.insert(
                key,
                Draft {
                    personal: Some(Binding { owner, revision }),
                    created: Instant::now(),
                    ticket,
                    revision: snapshot.revision,
                    secret,
                    choices,
                },
            );
        }
        Ok(Menu {
            ticket: ticket.to_string(),
            choices: menu,
        })
    }
    pub(crate) async fn prepare_personal(
        &self,
        key: Key,
        owner: [u8; 16],
        ticket: Uuid,
        picks: Vec<Pick>,
    ) -> Result<Prepared, Error> {
        self.prune();
        let draft = self
            .drafts
            .lock()
            .map_err(|_| Error::Capacity)?
            .remove(&key)
            .ok_or(Error::Stale)?;
        let binding = draft.personal.ok_or(Error::Stale)?;
        if binding.owner != owner || ticket != draft.ticket {
            return Err(Error::Stale);
        }
        if picks.len() > 22 {
            return Err(Error::Invalid);
        }
        let mut choices = vec![];
        let mut seen = std::collections::HashSet::new();
        for pick in picks {
            let item = draft.choices.get(pick.index).ok_or(Error::Invalid)?;
            if !seen.insert(pick.index)
                || pick.color.len() != 7
                || !pick.color.starts_with('#')
                || !pick.color[1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(Error::Invalid);
            }
            choices.push(Choice {
                reference: item.reference().to_owned(),
                name: item.name.clone(),
                color: pick.color,
                shared: pick.shared,
            });
        }
        let candidate = if binding.revision.is_none() {
            let first = choices.first().ok_or(Error::Invalid)?;
            Some(
                connection::stage(
                    self.db.as_ref(),
                    self.store.as_ref().ok_or(Error::Disabled)?,
                    &draft.secret,
                    first.reference.clone(),
                    first.name.clone(),
                )
                .await
                .map_err(|_| Error::Store)?
                .secret,
            )
        } else {
            None
        };
        Ok(Prepared {
            expected: binding.revision,
            candidate,
            family: draft.revision,
            choices,
        })
    }
}
