//! Real loopback adapter tests with explicit readiness and completion signals.
use std::{io, sync::Arc, time::Duration};

use axum::{Router, routing::get};
use ourpanel::adapters::{
    http,
    server::{ServeError, serve},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Notify, oneshot},
    time::timeout,
};

#[tokio::test]
async fn serves_http_and_stops_when_signaled() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(serve(
            listener,
            http::router(),
            async {
                stopped.await.unwrap();
                Ok(())
            },
            Duration::from_secs(1),
        ));

        let mut client = TcpStream::connect(address).await.unwrap();
        client
            .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(response.ends_with("ok\n"));

        stop.send(()).unwrap();
        task.await.unwrap().unwrap();
        assert!(TcpStream::connect(address).await.is_err());
    })
    .await
    .expect("server did not complete within the test deadline");
}

async fn in_flight_request(grace: Duration, finish: bool) -> Result<(), ServeError> {
    let started = Arc::new(Notify::new());
    let released = Arc::new(Notify::new());
    let handler_started = started.clone();
    let handler_released = released.clone();
    let router = Router::new().route(
        "/",
        get(move || async move {
            handler_started.notify_one();
            handler_released.notified().await;
            "completed"
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let acknowledged = Arc::new(Notify::new());
    let signal_acknowledged = acknowledged.clone();
    let task = tokio::spawn(serve(
        listener,
        router,
        async move {
            stopped.await.unwrap();
            signal_acknowledged.notify_one();
            Ok(())
        },
        grace,
    ));

    let mut client = TcpStream::connect(address).await.unwrap();
    client
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    started.notified().await;
    stop.send(()).unwrap();
    acknowledged.notified().await;
    if finish {
        released.notify_one();
        let mut response = String::new();
        client.read_to_string(&mut response).await.unwrap();
        assert!(response.ends_with("completed"));
    }
    task.await.unwrap()
}

#[tokio::test]
async fn shutdown_allows_in_flight_requests_to_complete() {
    timeout(
        Duration::from_secs(5),
        in_flight_request(Duration::from_secs(2), true),
    )
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn stalled_requests_cannot_extend_shutdown_indefinitely() {
    let result = timeout(
        Duration::from_secs(5),
        in_flight_request(Duration::ZERO, false),
    )
    .await
    .unwrap();
    assert!(matches!(result, Err(ServeError::ShutdownDeadline)));
}

#[tokio::test]
async fn signal_failure_is_a_structured_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let result = timeout(
        Duration::from_secs(5),
        serve(
            listener,
            http::router(),
            async { Err(io::Error::other("synthetic signal failure")) },
            Duration::from_secs(1),
        ),
    )
    .await
    .unwrap();
    assert!(
        matches!(result, Err(ServeError::ShutdownSignal(error)) if error.kind() == io::ErrorKind::Other)
    );
}
