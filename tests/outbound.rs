use std::{
    future::pending,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::Duration,
};

use axum::{Router, http::StatusCode, routing::get};
use ourpanel::{
    adapters::outbound::{Connection, Error, Failure, Policy, Replay, client},
    telemetry::Telemetry,
};
use tokio::net::TcpListener;
mod support;
use support::assert_all;
use test_that::prelude::*;

async fn request(server: Router, policy: Policy, replay: Replay) -> Result<(), Error> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let http = client().unwrap();
    let operation = connection.run(replay, move || {
        let request = http.get(&url);
        async move {
            let response = request.send().await?;
            Failure::check(&response)
        }
    });
    tokio::select! {
        result = operation => result,
        result = axum::serve(listener, server) => panic!("unexpected server exit: {result:?}"),
    }
}

#[tokio::test]
async fn refusal_is_classified_without_parsing_a_private_url_or_error_message() {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let url = format!("http://{}/", socket.local_addr().unwrap());
    let client = client().unwrap();

    let error = client.get(url).send().await.unwrap_err();
    let failure = Failure::from(error);

    assert_eq!(failure, Failure::ConnectionRefused);
}

#[tokio::test]
async fn transient_server_failure_recovers_on_the_second_request() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let server = Router::new().route(
        "/",
        get(move || async move {
            if count.fetch_add(1, SeqCst) == 0 {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::OK
            }
        }),
    );
    let policy = Policy {
        initial_delay: Duration::ZERO,
        ..Policy::default()
    };

    let result = request(server, policy, Replay::ReadOnly).await;

    assert_all(
        "a single retry recovers",
        [
            verify_that!(result, eq(Ok(()))),
            verify_that!(calls.load(SeqCst), eq(2)),
        ],
    );
}

#[tokio::test]
async fn rate_limit_longer_than_the_budget_is_not_retried() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let server = Router::new().route(
        "/",
        get(move || async move {
            count.fetch_add(1, SeqCst);
            (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "60")])
        }),
    );

    let result = request(server, Policy::default(), Replay::ReadOnly).await;

    let rate_limit = Failure::Http {
        status: StatusCode::TOO_MANY_REQUESTS,
        retry_after: Some(Duration::from_secs(60)),
    };
    assert_all(
        "return the rate limit without retrying",
        [
            verify_that!(result, eq(Err(Error::Upstream(rate_limit)))),
            verify_that!(calls.load(SeqCst), eq(1)),
        ],
    );
}

#[tokio::test]
async fn unresponsive_server_hits_attempt_timeout_without_replaying_a_single_delivery_operation() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let server = Router::new().route(
        "/",
        get(move || async move {
            count.fetch_add(1, SeqCst);
            pending::<StatusCode>().await
        }),
    );
    let policy = Policy {
        attempt_timeout: Duration::from_millis(250),
        ..Policy::default()
    };

    let result = request(server, policy, Replay::Once).await;

    assert_all(
        "a single delivery times out without replay",
        [
            verify_that!(result, eq(Err(Error::Upstream(Failure::Timeout)))),
            verify_that!(calls.load(SeqCst), eq(1)),
        ],
    );
}
