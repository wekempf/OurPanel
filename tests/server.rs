use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use axum::{Router, routing::get};
mod support;
use fake::{Fake, Faker};
use ourpanel::{
    adapters::{
        http,
        server::{ServeError, serve},
    },
    application::release::Release,
    telemetry::Telemetry,
};
use support::assert_all;
use test_that::prelude::*;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Notify, oneshot},
    time::timeout,
};

const DEADLINE: Duration = Duration::from_secs(5);

async fn send_get(address: SocketAddr, path: &str) -> TcpStream {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    stream
}

#[tokio::test]
async fn running_server_answers_health_requests() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let shutdown = async {
        stopped.await.unwrap();
        Ok(())
    };
    let server = serve(
        listener,
        http::router(Release::Disabled, Telemetry::default()),
        shutdown,
        DEADLINE,
    );
    let client = async {
        let mut stream = send_get(address, "/health").await;
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        stop.send(()).unwrap();
        response
    };

    let (result, response) = timeout(DEADLINE, async { tokio::join!(server, client) })
        .await
        .unwrap();

    assert_all(
        "the server completes a health request",
        [
            verify_that!(result, ok(anything())),
            verify_that!(response, starts_with("HTTP/1.1 200 OK\r\n")),
            verify_that!(response, ends_with("ok\n")),
        ],
    );
}

#[tokio::test]
async fn shutdown_closes_the_listener() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let shutdown = std::future::ready(Ok(()));

    let result = timeout(DEADLINE, serve(listener, Router::new(), shutdown, DEADLINE))
        .await
        .unwrap();
    let reconnect = timeout(DEADLINE, TcpStream::connect(address))
        .await
        .unwrap();

    assert_all(
        "shutdown closes the listener",
        [
            verify_that!(result, ok(anything())),
            verify_that!(reconnect.is_err(), eq(true)),
        ],
    );
}

#[tokio::test]
async fn shutdown_allows_in_flight_requests_to_complete() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let expected = Faker.fake::<String>();
    let body = expected.clone();
    let started = Arc::new(Notify::new());
    let handler_started = started.clone();
    let release = Arc::new(Notify::new());
    let released = release.clone();
    let router = Router::new().route(
        "/",
        get(move || async move {
            started.notify_one();
            released.notified().await;
            body
        }),
    );
    let shutdown = async {
        handler_started.notified().await;
        release.notify_one();
        Ok(())
    };
    let server = serve(listener, router, shutdown, Duration::from_secs(2));
    let client = async {
        let mut stream = send_get(address, "/").await;
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        response
    };

    let (result, response) = timeout(DEADLINE, async { tokio::join!(server, client) })
        .await
        .unwrap();

    assert_all(
        "shutdown drains the in-flight response",
        [
            verify_that!(result, ok(anything())),
            verify_that!(response, ends_with(expected.as_str())),
        ],
    );
}

#[tokio::test]
async fn stalled_requests_cannot_extend_shutdown_indefinitely() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let started = Arc::new(Notify::new());
    let handler_started = started.clone();
    let router = Router::new().route(
        "/",
        get(move || async move {
            handler_started.notify_one();
            std::future::pending::<()>().await
        }),
    );
    let shutdown = async {
        started.notified().await;
        Ok(())
    };
    let server = serve(listener, router, shutdown, Duration::ZERO);

    let (result, _client) = timeout(DEADLINE, async {
        tokio::join!(server, send_get(address, "/"))
    })
    .await
    .unwrap();

    assert!(matches!(result, Err(ServeError::ShutdownDeadline)));
}

#[tokio::test]
async fn signal_failure_is_a_structured_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let failure = io::Error::other(Faker.fake::<String>());
    let shutdown = std::future::ready(Err(failure));

    let result = timeout(DEADLINE, serve(listener, Router::new(), shutdown, DEADLINE))
        .await
        .unwrap();

    assert!(
        matches!(result, Err(ServeError::ShutdownSignal(error)) if error.kind() == io::ErrorKind::Other)
    );
}
