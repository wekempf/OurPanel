//! One shared budget and breaker per configured connection. Dropping `run` cancels
//! the in-flight attempt or wait; the operation must not detach network work.
use std::{future::pending, sync::Arc, time::Duration};

use tokio::{
    sync::{Semaphore, oneshot},
    time::{Instant, sleep_until, timeout, timeout_at},
};
use tower::{Layer, ServiceExt, service_fn};
use tower_resilience_circuitbreaker::{
    CircuitBreakerError, CircuitBreakerHandle, CircuitBreakerLayer, CircuitState,
};
use tower_resilience_retry::{ExponentialRandomBackoff, FnInterval, IntervalFunction, RetryLayer};

use crate::telemetry::Telemetry;

mod failure;
pub(crate) use failure::client_with;
pub use failure::{Failure, client};

#[derive(Clone, Copy, Debug)]
pub enum Replay {
    Once,
    ReadOnly,
    /// The caller guarantees repeat delivery cannot duplicate a side effect.
    IdempotentWrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    CircuitOpen,
    CapacityTimeout,
    Deadline,
    Upstream(Failure),
}

#[derive(Clone, Copy)]
pub struct Policy {
    pub concurrency: usize,
    pub attempts: usize,
    pub attempt_timeout: Duration,
    pub total_timeout: Duration,
    pub initial_delay: Duration,
    pub maximum_delay: Duration,
    pub multiplier: f64,
    pub jitter: f64,
    pub consecutive_failures: usize,
    pub open_duration: Duration,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            concurrency: 4,
            attempts: 3,
            attempt_timeout: Duration::from_secs(5),
            total_timeout: Duration::from_secs(15),
            initial_delay: Duration::from_millis(250),
            maximum_delay: Duration::from_secs(2),
            multiplier: 2.0,
            jitter: 0.25,
            consecutive_failures: 3,
            open_duration: Duration::from_secs(30),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidPolicy {
    Concurrency,
    Attempts,
    Deadline,
    Backoff,
    Breaker,
}

#[derive(Clone)]
pub struct Connection(Arc<Shared>);

struct Shared {
    policy: Policy,
    capacity: Semaphore,
    breaker: CircuitBreakerLayer,
    handle: CircuitBreakerHandle,
    backoff: ExponentialRandomBackoff,
    telemetry: Telemetry,
}

impl Connection {
    pub fn new(policy: Policy, telemetry: Telemetry) -> Result<Self, InvalidPolicy> {
        if !(1..=Semaphore::MAX_PERMITS).contains(&policy.concurrency) {
            return Err(InvalidPolicy::Concurrency);
        }
        if policy.attempts == 0 {
            return Err(InvalidPolicy::Attempts);
        }
        if policy.attempt_timeout.is_zero()
            || policy.total_timeout.is_zero()
            || Instant::now().checked_add(policy.total_timeout).is_none()
        {
            return Err(InvalidPolicy::Deadline);
        }
        let backoff = ExponentialRandomBackoff::new(policy.initial_delay, policy.jitter)
            .and_then(|backoff| backoff.multiplier(policy.multiplier))
            .map_err(|_| InvalidPolicy::Backoff)?
            .max_interval(policy.maximum_delay);
        let events = telemetry.clone();
        let (breaker, handle) = CircuitBreakerLayer::builder()
            .consecutive_failures(policy.consecutive_failures)
            .wait_duration_in_open(policy.open_duration)
            .permitted_calls_in_half_open(1)
            .on_state_transition(move |_, state| events.breaker_transition(state))
            .build_with_handle()
            .map_err(|_| InvalidPolicy::Breaker)?;
        Ok(Self(Arc::new(Shared {
            policy,
            capacity: Semaphore::new(policy.concurrency),
            breaker,
            handle,
            backoff,
            telemetry,
        })))
    }

    /// Supply one fresh, cancellation-safe attempt, including reading the response.
    pub async fn run<T, F, Fut>(&self, replay: Replay, attempt: F) -> Result<T, Error>
    where
        T: Send + 'static,
        F: Fn() -> Fut + Clone + Send + 'static,
        Fut: Future<Output = Result<T, Failure>> + Send + 'static,
    {
        let deadline = Instant::now() + self.0.policy.total_timeout;
        let work = self.clone().retry(replay, attempt, deadline);
        self.0
            .telemetry
            .outbound(self.execute(deadline, work))
            .await
    }

    async fn execute<T: Send + 'static>(
        &self,
        deadline: Instant,
        work: impl Future<Output = Result<T, Failure>> + Send + 'static,
    ) -> Result<T, Error> {
        let shared = &self.0;
        // Never queue behind an open circuit. Tower decides whether its cooldown
        // has expired and atomically reserves the single recovery probe.
        let _slot = match shared.handle.state() {
            CircuitState::Closed => timeout_at(deadline, shared.capacity.acquire())
                .await
                .map_err(|_| Error::CapacityTimeout)?
                .expect("connection semaphore is never closed"),
            _ => shared
                .capacity
                .try_acquire()
                .map_err(|_| Error::CircuitOpen)?,
        };
        if Instant::now() >= deadline {
            return Err(Error::CapacityTimeout);
        }

        let (ignore, ignored) = oneshot::channel();
        let operation = async move {
            let result = tokio::select! {
                biased;
                _ = sleep_until(deadline) => return Err(Error::Deadline),
                result = work => result,
            };
            match result {
                Ok(value) => Ok(value),
                Err(failure) if failure.transient() => Err(Error::Upstream(failure)),
                Err(terminal) => {
                    // Tower only counts success/failure. Drop the admission instead
                    // of recording a terminal error as evidence of recovery.
                    let _ = ignore.send(terminal);
                    pending().await
                }
            }
        };
        let breaker = shared.breaker.layer(service_fn(|work| work));
        tokio::select! {
            Ok(terminal) = ignored => Err(Error::Upstream(terminal)),
            result = breaker.oneshot(operation) => match result {
                Err(CircuitBreakerError::OpenCircuit) => Err(Error::CircuitOpen),
                Err(CircuitBreakerError::Inner(error)) => Err(error),
                Ok(value) => Ok(value),
            },
        }
    }

    async fn retry<T, F, Fut>(
        self,
        replay: Replay,
        attempt: F,
        deadline: Instant,
    ) -> Result<T, Failure>
    where
        T: Send + 'static,
        F: Fn() -> Fut + Clone + Send + 'static,
        Fut: Future<Output = Result<T, Failure>> + Send + 'static,
    {
        let shared = self.0;
        let policy = shared.policy;
        let attempts =
            if matches!(replay, Replay::Once) || shared.handle.state() == CircuitState::HalfOpen {
                1
            } else {
                policy.attempts
            };
        let telemetry = shared.telemetry.clone();
        let service = service_fn(move |()| {
            let telemetry = telemetry.clone();
            let attempt = attempt.clone();
            async move {
                telemetry
                    .outbound_attempt(async move {
                        timeout(policy.attempt_timeout, async move { attempt().await })
                            .await
                            .unwrap_or(Err(Failure::Timeout))
                    })
                    .await
            }
        });
        // The predicate and interval callbacks are synchronous and local to this call.
        let minimum = Arc::new(std::sync::Mutex::new(Duration::ZERO));
        let requested = minimum.clone();
        RetryLayer::builder()
            .max_attempts(attempts)
            .retry_on(move |failure: &Failure| {
                let delay = failure.retry_after();
                *requested.lock().expect("retry delay") = delay;
                failure.transient() && delay < deadline.saturating_duration_since(Instant::now())
            })
            .backoff(FnInterval::new(move |index| {
                let delay = shared
                    .backoff
                    .next_interval(index)
                    .min(policy.maximum_delay);
                delay.max(*minimum.lock().expect("retry delay"))
            }))
            .build()
            .layer(service)
            .oneshot(())
            .await
    }
}

#[cfg(test)]
mod tests;
