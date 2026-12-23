//! Bounded installed-calendar projections. UI requests only read local state
//! and signal the server-owned refresh worker.
use super::{
    connection::{Connections, Secrets},
    provider::Provider,
};
use crate::{
    adapters::{
        caldav::{Credentials, Resources},
        ical,
        outbound::{self, Failure},
        sqlite,
    },
    calendar::{Event, Recurrence, When, Window},
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, sync::Mutex, time::Duration};
use tokio::{
    sync::Notify,
    time::{self, MissedTickBehavior},
};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Period {
    pub(crate) first: Date,
    pub(crate) until: Date,
    pub(crate) zone: String,
}
impl Period {
    pub fn parse(first: &str, until: &str, zone: String) -> Option<Self> {
        if zone.len() > 128 || zone.is_empty() {
            return None;
        }
        let start = first.parse::<Date>().ok()?;
        let end = until.parse::<Date>().ok()?;
        if start.to_string() != first || end.to_string() != until {
            return None;
        }
        let key = Self {
            first: start,
            until: end,
            zone,
        };
        key.window()?;
        Some(key)
    }
    fn window(&self) -> Option<Window> {
        Window::new(self.first..self.until, &TimeZone::get(&self.zone).ok()?).ok()
    }
    fn neighbors(&self) -> impl Iterator<Item = Self> + '_ {
        let span = self.first.duration_until(self.until);
        [
            self.first.checked_sub(span).ok().map(|first| Self {
                first,
                until: self.first,
                zone: self.zone.clone(),
            }),
            self.until.checked_add(span).ok().map(|until| Self {
                first: self.until,
                until,
                zone: self.zone.clone(),
            }),
        ]
        .into_iter()
        .flatten()
    }
    fn today() -> Self {
        let first = TimeZone::UTC.to_datetime(Timestamp::now()).date();
        Self {
            first,
            until: first.tomorrow().expect("current date"),
            zone: "UTC".into(),
        }
    }
}

pub struct Cached {
    pub revision: i64,
    pub events: Option<String>,
    pub successful: Option<i64>,
    pub attempted: Option<i64>,
    pub outcome: Option<String>,
}
pub enum Refresh {
    Complete(String),
    Incomplete(String),
    Failed,
    Authentication,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    title: String,
    location: String,
    description: String,
    all_day: bool,
    start: String,
    end: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    recurrence: Option<String>,
}
impl From<Event> for Item {
    fn from(event: Event) -> Self {
        let (all_day, start, end) = match event.when {
            When::AllDay(days) => (true, days.start.to_string(), days.end.to_string()),
            When::Timed(times) => (false, times.start.to_string(), times.end.to_string()),
        };
        let recurrence = match event.recurrence {
            Recurrence::Series { schedule, change } => Some(match change {
                Some(change) => format!("{schedule}\nThis occurrence only: {change}"),
                None => schedule,
            }),
            _ => None,
        };
        Self {
            title: event.title,
            location: event.location,
            description: event.description,
            all_day,
            start,
            end,
            recurrence,
        }
    }
}

#[derive(Serialize)]
pub struct View {
    revision: Option<i64>,
    events: Vec<Item>,
    status: String,
    successful: Option<i64>,
    pending: bool,
}

fn project(report: Resources, window: Window) -> Refresh {
    let mut incomplete = report.incomplete;
    let mut events = Vec::new();
    let mut size = 2;
    for resource in report.calendars {
        let read = ical::normalize(&resource, &window);
        incomplete |= read.incomplete;
        for event in read.events {
            let item = Item::from(event);
            let Ok(data) = serde_json::to_string(&item) else {
                return Refresh::Failed;
            };
            size += data.len() + 1;
            if size > 1_048_576 || events.len() >= 2048 {
                return Refresh::Failed;
            }
            events.push(data);
        }
    }
    let data = format!("[{}]", events.join(","));
    if incomplete {
        Refresh::Incomplete(data)
    } else {
        Refresh::Complete(data)
    }
}

#[derive(Default)]
struct Work {
    active: Option<Period>,
    waiting: VecDeque<Period>,
    recent: VecDeque<Period>,
}
impl Work {
    fn contains(&self, key: &Period) -> bool {
        self.active.as_ref() == Some(key) || self.waiting.contains(key)
    }
    fn schedule(&mut self, key: Period, priority: bool) -> bool {
        if self.contains(&key) || self.waiting.len() >= 16 {
            return false;
        }
        if priority {
            self.waiting.push_front(key);
        } else {
            self.waiting.push_back(key);
        }
        true
    }
    fn take(&mut self) -> Option<Period> {
        let key = self.waiting.pop_front()?;
        self.active = Some(key.clone());
        Some(key)
    }
}

#[derive(Default)]
pub(crate) struct Feed {
    work: Mutex<Work>,
    wake: Notify,
}
impl Feed {
    async fn run_schedule(&self, today: impl Fn() -> Period) {
        let mut timer = time::interval(Duration::from_secs(300));
        timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            timer.tick().await;
            let periods = self
                .work
                .lock()
                .map(|w| w.recent.clone())
                .unwrap_or_default();
            for period in periods {
                self.schedule(period, false);
            }
            self.schedule(today(), false);
        }
    }

    fn schedule(&self, period: Period, priority: bool) {
        if let Ok(mut work) = self.work.lock()
            && work.schedule(period, priority)
        {
            self.wake.notify_one();
        }
    }
}

impl Provider {
    pub async fn view(&self, period: Period, manual: bool) -> Result<View, sqlite::Error> {
        let Some(cached) = self.db.cached(&period).await? else {
            return Ok(View {
                revision: None,
                events: vec![],
                status: "unconnected".into(),
                successful: None,
                pending: false,
            });
        };
        let now = Timestamp::now().as_second();
        let age = cached
            .attempted
            .map_or(i64::MAX, |at| now.saturating_sub(at));
        let mut status = cached.outcome.unwrap_or_else(|| "loading".into());
        if status == "fresh" && !(0..300).contains(&age) {
            status = "stale".into();
        }
        let events = match cached.events {
            None => vec![],
            Some(data) => serde_json::from_str(&data).map_err(|_| sqlite::Error::InvalidHistory)?,
        };
        let mut work = self
            .feed
            .work
            .lock()
            .map_err(|_| sqlite::Error::WorkerStopped)?;
        let first_visit = !work.recent.contains(&period);
        work.recent.retain(|p| p != &period);
        work.recent.push_front(period.clone());
        work.recent.truncate(4);
        if (manual || !(0..300).contains(&age)) && work.schedule(period.clone(), true) {
            self.feed.wake.notify_one();
        }
        if first_visit && self.available() {
            for neighbor in period.neighbors() {
                if work.schedule(neighbor, false) {
                    self.feed.wake.notify_one();
                }
            }
        }
        let pending = work.contains(&period);
        if !pending && status == "loading" {
            status = "failed".into();
        }
        Ok(View {
            revision: Some(cached.revision),
            events,
            status,
            successful: cached.successful,
            pending,
        })
    }

    async fn fetch(&self, period: &Period, selection: super::connection::Selection) -> Refresh {
        let (Some(store), Some(cloud), Some(window)) = (&self.store, &self.cloud, period.window())
        else {
            return Refresh::Failed;
        };
        let Ok(secret) = store.load(selection.secret).await else {
            return Refresh::Failed;
        };
        let Ok(credentials) = Credentials::new(secret.account, secret.password) else {
            return Refresh::Failed;
        };
        match cloud
            .read(&credentials, &selection.reference, &window)
            .await
        {
            Ok(report) => tokio::task::spawn_blocking(move || project(report, window))
                .await
                .unwrap_or(Refresh::Failed),
            Err(outbound::Error::Upstream(Failure::Authentication)) => Refresh::Authentication,
            Err(_) => Refresh::Failed,
        }
    }

    async fn worker(&self) {
        loop {
            let period = self.feed.work.lock().ok().and_then(|mut work| work.take());
            let Some(period) = period else {
                self.feed.wake.notified().await;
                continue;
            };
            if let Ok(snapshot) = self.db.snapshot().await
                && let Some(selection) = snapshot.selection
            {
                let update = self.fetch(&period, selection).await;
                let _ = self
                    .db
                    .save_refresh(
                        period,
                        snapshot.revision,
                        Timestamp::now().as_second(),
                        update,
                    )
                    .await;
            }
            if let Ok(mut work) = self.feed.work.lock() {
                work.active = None;
            }
        }
    }

    async fn schedule(&self) {
        if let Ok(saved) = self.db.cache_periods().await
            && let Ok(mut work) = self.feed.work.lock()
            && work.recent.is_empty()
        {
            work.recent.extend(saved);
        }
        self.feed.run_schedule(Period::today).await;
    }

    pub fn changed(&self) {
        if let Ok(mut work) = self.feed.work.lock() {
            work.waiting.clear();
            work.recent.clear();
        }
        self.feed.schedule(Period::today(), true);
    }

    /// Polled alongside the server, never detached. Dropping this future cancels
    /// network operations and timers before the SQLite shutdown deadline.
    pub async fn supervise(&self) {
        let maintenance = async {
            let mut timer = time::interval(Duration::from_secs(60));
            timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                timer.tick().await;
                self.prune();
                if self.available() {
                    let _ = self.cleanup().await;
                }
            }
        };
        tokio::join!(self.worker(), self.schedule(), maintenance);
    }
}

#[cfg(test)]
mod tests;
