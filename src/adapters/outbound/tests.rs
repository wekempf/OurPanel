use super::*;
use crate::tests::assert_all;
use reqwest::StatusCode;
use std::{
    future::ready,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};
use test_that::prelude::*;

#[test]
fn invalid_connection_limits_are_rejected_before_serving_requests() {
    let defaults = Policy::default();
    let cases = [
        (
            Policy {
                concurrency: 0,
                ..defaults
            },
            InvalidPolicy::Concurrency,
        ),
        (
            Policy {
                concurrency: Semaphore::MAX_PERMITS + 1,
                ..defaults
            },
            InvalidPolicy::Concurrency,
        ),
        (
            Policy {
                attempts: 0,
                ..defaults
            },
            InvalidPolicy::Attempts,
        ),
        (
            Policy {
                total_timeout: Duration::ZERO,
                ..defaults
            },
            InvalidPolicy::Deadline,
        ),
        (
            Policy {
                attempt_timeout: Duration::ZERO,
                ..defaults
            },
            InvalidPolicy::Deadline,
        ),
        (
            Policy {
                jitter: 1.1,
                ..defaults
            },
            InvalidPolicy::Backoff,
        ),
        (
            Policy {
                consecutive_failures: 0,
                ..defaults
            },
            InvalidPolicy::Breaker,
        ),
    ];

    for (policy, expected) in cases {
        let rejected = Connection::new(policy, Telemetry::default()).err();

        assert_eq!(rejected, Some(expected));
    }
}

#[test]
fn only_transient_http_statuses_are_retried() {
    let retryable: Vec<_> = (100..=599)
        .filter(|code| {
            Failure::Http {
                status: StatusCode::from_u16(*code).unwrap(),
                retry_after: None,
            }
            .transient()
        })
        .collect();

    assert_eq!(retryable, [408, 429, 500, 502, 503, 504]);
}

#[test]
fn transport_classification_fails_closed_for_unknown_or_permanent_errors() {
    let transient = [
        Failure::Timeout,
        Failure::ConnectionReset,
        Failure::ConnectionRefused,
        Failure::TemporaryDns,
    ];
    let terminal = [
        Failure::Authentication,
        Failure::Configuration,
        Failure::Certificate,
        Failure::MalformedResponse,
        Failure::Transport,
    ];

    let retryable: Vec<_> = transient
        .into_iter()
        .chain(terminal)
        .filter(|failure| failure.transient())
        .collect();

    assert_eq!(retryable, transient);
}

#[tokio::test(start_paused = true)]
async fn transient_errors_back_off_exponentially_before_success() {
    let policy = Policy {
        jitter: 0.0,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let start = Instant::now();

    let result = connection
        .run(Replay::IdempotentWrite, move || {
            ready(if calls.fetch_add(1, SeqCst) < 2 {
                Err(Failure::ConnectionReset)
            } else {
                Ok(())
            })
        })
        .await;

    assert_all(
        "success after 250 ms and 500 ms retries",
        [
            verify_that!(result, eq(Ok(()))),
            verify_that!(start.elapsed(), eq(Duration::from_millis(750))),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn jitter_is_bounded_and_capped_after_randomization() {
    let policy = Policy {
        attempts: 2,
        maximum_delay: Duration::from_millis(275),
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let start = Instant::now();

    let result = connection
        .run(Replay::ReadOnly, || {
            ready(Err::<(), _>(Failure::TemporaryDns))
        })
        .await;

    // Tokio rounds the wake-up to the next millisecond.
    assert_all(
        "one jittered retry within the cap",
        [
            verify_that!(result, eq(Err(Error::Upstream(Failure::TemporaryDns)))),
            verify_that!(start.elapsed().as_millis(), all!(ge(188), le(276))),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn non_idempotent_write_is_not_replayed_after_attempt_timeout() {
    let connection = Connection::new(Policy::default(), Telemetry::default()).unwrap();
    let start = Instant::now();

    let result = connection.run::<(), _, _>(Replay::Once, pending).await;

    assert_all(
        "the write stops at its first timeout",
        [
            verify_that!(result, eq(Err(Error::Upstream(Failure::Timeout)))),
            verify_that!(start.elapsed(), eq(Duration::from_secs(5))),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn total_deadline_interrupts_the_last_attempt() {
    let connection = Connection::new(Policy::default(), Telemetry::default()).unwrap();
    let start = Instant::now();

    let result = connection.run::<(), _, _>(Replay::ReadOnly, pending).await;

    assert_all(
        "the deadline bounds all attempts together",
        [
            verify_that!(result, eq(Err(Error::Deadline))),
            verify_that!(start.elapsed(), eq(Duration::from_secs(15))),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn exceeding_the_total_deadline_counts_as_a_breaker_failure() {
    let policy = Policy {
        consecutive_failures: 1,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    connection
        .run::<(), _, _>(Replay::ReadOnly, pending)
        .await
        .unwrap_err();

    let next = connection.run(Replay::ReadOnly, || ready(Ok(()))).await;

    assert_eq!(next, Err(Error::CircuitOpen));
}

#[tokio::test(start_paused = true)]
async fn retry_after_over_budget_returns_the_original_failure_without_waiting() {
    let connection = Connection::new(Policy::default(), Telemetry::default()).unwrap();
    let failure = Failure::Http {
        status: StatusCode::TOO_MANY_REQUESTS,
        retry_after: Some(Duration::from_secs(16)),
    };
    let start = Instant::now();

    let result = connection
        .run(Replay::ReadOnly, move || ready(Err::<(), _>(failure)))
        .await;

    assert_all(
        "reject the unaffordable retry immediately",
        [
            verify_that!(result, eq(Err(Error::Upstream(failure)))),
            verify_that!(start.elapsed(), eq(Duration::ZERO)),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn server_delay_takes_precedence_over_local_backoff_cap() {
    let policy = Policy {
        attempts: 2,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let failure = Failure::Http {
        status: StatusCode::SERVICE_UNAVAILABLE,
        retry_after: Some(Duration::from_secs(3)),
    };
    let start = Instant::now();

    let result = connection
        .run(Replay::ReadOnly, move || ready(Err::<(), _>(failure)))
        .await;

    assert_all(
        "honor the full server delay before the final failure",
        [
            verify_that!(result, eq(Err(Error::Upstream(failure)))),
            verify_that!(start.elapsed(), eq(Duration::from_secs(3))),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn breaker_counts_exhausted_operations_across_clones_not_attempts_or_terminal_errors() {
    let connection = Connection::new(Policy::default(), Telemetry::default()).unwrap();
    let fail = || ready(Err::<(), _>(Failure::ConnectionRefused));
    let auth = || ready(Err::<(), _>(Failure::Authentication));

    let first = connection.run(Replay::ReadOnly, fail).await;
    let second = connection.clone().run(Replay::ReadOnly, fail).await;
    let terminal = connection.run(Replay::ReadOnly, auth).await;
    let third = connection.run(Replay::ReadOnly, fail).await;
    let blocked = connection.clone().run(Replay::ReadOnly, fail).await;

    let refused = Err(Error::Upstream(Failure::ConnectionRefused));
    assert_eq!(
        [first, second, terminal, third, blocked],
        [
            refused,
            refused,
            Err(Error::Upstream(Failure::Authentication)),
            refused,
            Err(Error::CircuitOpen)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn opening_one_breaker_does_not_block_an_independent_connection() {
    let policy = Policy {
        consecutive_failures: 1,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let other = Connection::new(policy, Telemetry::default()).unwrap();
    connection
        .run(Replay::Once, || {
            ready(Err::<(), _>(Failure::ConnectionRefused))
        })
        .await
        .unwrap_err();

    let independent = other.run(Replay::ReadOnly, || ready(Ok(()))).await;

    assert_eq!(independent, Ok(()));
}

#[tokio::test(start_paused = true)]
async fn failed_half_open_probe_does_not_retry_and_reopens_the_breaker() {
    let policy = Policy {
        consecutive_failures: 1,
        open_duration: Duration::ZERO,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let fail = || ready(Err::<(), _>(Failure::ConnectionReset));
    connection.run(Replay::Once, fail).await.unwrap_err();
    let start = Instant::now();

    let probe = connection.run(Replay::ReadOnly, fail).await;

    assert_all(
        "the first failed probe immediately reopens the breaker",
        [
            verify_that!(probe, eq(Err(Error::Upstream(Failure::ConnectionReset)))),
            verify_that!(start.elapsed(), eq(Duration::ZERO)),
            verify_that!(connection.0.handle.state(), eq(CircuitState::Open)),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn cancelled_probe_releases_the_only_slot_and_success_restores_service() {
    let policy = Policy {
        consecutive_failures: 1,
        open_duration: Duration::ZERO,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    connection
        .run(Replay::Once, || ready(Err::<(), _>(Failure::Timeout)))
        .await
        .unwrap_err();
    let mut probe = Box::pin(connection.run::<(), _, _>(Replay::ReadOnly, pending));

    tokio::select! { biased; _ = &mut probe => panic!("expected pending probe"), _ = tokio::task::yield_now() => {} }
    let blocked = connection.run(Replay::ReadOnly, || ready(Ok(()))).await;
    drop(probe);
    let recovered = connection.run(Replay::ReadOnly, || ready(Ok(()))).await;

    assert_all(
        "cancellation frees the sole probe slot for recovery",
        [
            verify_that!(blocked, eq(Err(Error::CircuitOpen))),
            verify_that!(recovered, eq(Ok(()))),
            verify_that!(connection.0.handle.state(), eq(CircuitState::Closed)),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn cancelling_backoff_releases_capacity_and_prevents_further_attempts() {
    let policy = Policy {
        concurrency: 1,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let mut waiting = Box::pin(connection.run(Replay::ReadOnly, move || {
        count.fetch_add(1, SeqCst);
        ready(Err::<(), _>(Failure::ConnectionReset))
    }));

    tokio::select! { biased; _ = &mut waiting => panic!("expected backoff"), _ = tokio::task::yield_now() => {} }
    drop(waiting);
    let next = connection.run(Replay::Once, || ready(Ok(()))).await;
    tokio::time::advance(Duration::from_secs(15)).await;

    assert_all(
        "the cancelled operation leaves no pending work",
        [
            verify_that!(next, eq(Ok(()))),
            verify_that!(calls.load(SeqCst), eq(1)),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn queued_request_checks_the_breaker_again_after_capacity_is_released() {
    let policy = Policy {
        concurrency: 1,
        consecutive_failures: 1,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let first = connection.run(Replay::Once, || async {
        tokio::task::yield_now().await;
        Err::<(), _>(Failure::Timeout)
    });
    let queued = connection.run(Replay::ReadOnly, || ready(Ok(())));

    let (completed, rejected) = tokio::join!(biased; first, queued);

    assert_all(
        "the first timeout blocks the queued operation",
        [
            verify_that!(completed, eq(Err(Error::Upstream(Failure::Timeout)))),
            verify_that!(rejected, eq(Err(Error::CircuitOpen))),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn coincident_backoff_and_total_deadline_never_start_another_attempt() {
    let policy = Policy {
        jitter: 0.0,
        total_timeout: Duration::from_millis(250),
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();

    let result = connection
        .run(Replay::ReadOnly, move || {
            count.fetch_add(1, SeqCst);
            ready(Err::<(), _>(Failure::ConnectionReset))
        })
        .await;

    assert_all(
        "the deadline wins over the retry",
        [
            verify_that!(result, eq(Err(Error::Deadline))),
            verify_that!(calls.load(SeqCst), eq(1)),
        ],
    );
}

#[tokio::test(start_paused = true)]
async fn queued_operation_expires_without_network_or_breaker_failure() {
    let policy = Policy {
        concurrency: 1,
        consecutive_failures: 1,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let mut first = Box::pin(connection.run::<(), _, _>(Replay::Once, pending));
    tokio::select! { biased; _ = &mut first => panic!("expected pending attempt"), _ = tokio::task::yield_now() => {} }
    let start = Instant::now();

    let queued = connection.run(Replay::Once, || ready(Ok(()))).await;
    drop(first);
    let next = connection.run(Replay::Once, || ready(Ok(()))).await;

    assert_all(
        "capacity expiry leaves the breaker available",
        [
            verify_that!(queued, eq(Err(Error::CapacityTimeout))),
            verify_that!(start.elapsed(), eq(Duration::from_secs(15))),
            verify_that!(next, eq(Ok(()))),
        ],
    );
}
