//! Bounded, per-source projections. The cache never establishes visibility:
//! each request supplies subscriptions selected by the account-aware query.
use super::*;
use crate::adapters::sqlite::subscriptions::Subscription;
use crate::application::connection::Selection;
use std::time::Instant;
use uuid::Uuid;

struct Entry {
    calendar: String,
    period: Period,
    attempt: Option<Instant>,
    data: Option<String>,
    status: &'static str,
    state: State,
}
enum State {
    Idle,
    Waiting(Selection),
    Reading(Uuid),
}
#[derive(Default)]
pub(super) struct Cache(VecDeque<Entry>);
impl Cache {
    fn take(&mut self) -> Option<(Uuid, Period, Selection)> {
        let entry = self
            .0
            .iter_mut()
            .find(|e| matches!(e.state, State::Waiting(_)))?;
        let token = Uuid::new_v4();
        let State::Waiting(selection) = std::mem::replace(&mut entry.state, State::Reading(token))
        else {
            return None;
        };
        Some((token, entry.period.clone(), selection))
    }
    fn finish(&mut self, token: Uuid, result: Refresh) {
        // An edit or eviction invalidates the read even if the same range is reopened.
        let Some(entry) = self
            .0
            .iter_mut()
            .find(|e| matches!(e.state,State::Reading(id) if id==token))
        else {
            return;
        };
        entry.state = State::Idle;
        entry.attempt = Some(Instant::now());
        entry.status = match result {
            Refresh::Complete(data) => {
                entry.data = Some(data);
                "fresh"
            }
            Refresh::Incomplete(data) => {
                if entry.data.is_none() {
                    entry.data = Some(data)
                }
                "incomplete"
            }
            Refresh::Failed => "failed",
            Refresh::Authentication => "authentication",
        };
    }
}
impl Provider {
    pub(super) async fn personal_worker(&self) {
        loop {
            let work = self
                .feed
                .personal
                .lock()
                .ok()
                .and_then(|mut cache| cache.take());
            let Some((token, period, selection)) = work else {
                self.feed.personal_wake.notified().await;
                continue;
            };
            let result = self.fetch(&period, selection).await;
            if let Ok(mut cache) = self.feed.personal.lock() {
                cache.finish(token, result);
            }
        }
    }
    pub(crate) fn expire_personal(&self, id: &str) {
        if let Ok(mut cache) = self.feed.personal.lock() {
            for entry in cache.0.iter_mut().filter(|e| e.calendar == id) {
                entry.attempt = None;
                entry.state = State::Idle;
                entry.status = "stale";
            }
        }
    }
    pub(crate) fn include_personal(
        &self,
        period: &Period,
        manual: bool,
        source: Subscription,
        view: &mut View,
        budget: &mut usize,
    ) -> Result<&'static str, sqlite::Error> {
        let mut cache = self
            .feed
            .personal
            .lock()
            .map_err(|_| sqlite::Error::WorkerStopped)?;
        let entries = &mut cache.0;
        let mut entry = entries
            .iter()
            .position(|e| e.calendar == source.id && &e.period == period)
            .and_then(|i| entries.remove(i))
            .unwrap_or_else(|| Entry {
                calendar: source.id.clone(),
                period: period.clone(),
                attempt: None,
                data: None,
                status: "loading",
                state: State::Idle,
            });
        if matches!(entry.state, State::Idle)
            && (manual
                || entry
                    .attempt
                    .is_none_or(|at| at.elapsed() >= Duration::from_secs(300)))
        {
            entry.state = State::Waiting(source.selection);
            self.feed.personal_wake.notify_one();
        }
        let pending = !matches!(entry.state, State::Idle);
        view.pending |= pending;
        let status = if pending { "loading" } else { entry.status };
        let data = entry.data.clone();
        entries.push_back(entry);
        if entries.len() > 48 {
            entries.pop_front();
        }
        drop(cache);
        if let Some(data) = data {
            if data.len() > *budget {
                return Ok("incomplete");
            }
            *budget -= data.len();
            let items: Vec<Item> =
                serde_json::from_str(&data).map_err(|_| sqlite::Error::InvalidHistory)?;
            for mut item in items {
                if view.events.len() >= 4096 {
                    return Ok("incomplete");
                }
                item.calendar = Some(source.id.clone());
                view.events.push(item);
            }
        }
        Ok(status)
    }
}
impl View {
    pub(crate) fn hide_family(&mut self) {
        self.events.clear();
    }
}
