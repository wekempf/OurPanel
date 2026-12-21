#[cfg(unix)]
use std::process::Stdio;
use std::{sync::mpsc, time::Duration};

use axum::{
    Router,
    body::Bytes,
    http::{HeaderMap, StatusCode, Uri},
    routing::post,
};
use fake::{Fake, Faker};
use opentelemetry_proto::tonic::{
    collector::{
        logs::v1::ExportLogsServiceRequest, metrics::v1::ExportMetricsServiceRequest,
        trace::v1::ExportTraceServiceRequest,
    },
    common::v1::any_value::Value,
    metrics::v1::metric::Data,
    resource::v1::Resource,
};
mod support;
use prost::Message;
use support::assert_all;
use test_that::prelude::*;
use tokio::{net::TcpListener, process::Command, task::JoinHandle, time::timeout};

const DEADLINE: Duration = Duration::from_secs(6);

struct Upload {
    path: String,
    headers: HeaderMap,
    body: Bytes,
}

impl Upload {
    fn resource(&self) -> Option<Resource> {
        let body = self.body.clone();
        match self.path.as_str() {
            "/v1/logs" => {
                ExportLogsServiceRequest::decode(body)
                    .unwrap()
                    .resource_logs
                    .remove(0)
                    .resource
            }
            "/v1/traces" => {
                ExportTraceServiceRequest::decode(body)
                    .unwrap()
                    .resource_spans
                    .remove(0)
                    .resource
            }
            "/v1/metrics" => {
                ExportMetricsServiceRequest::decode(body)
                    .unwrap()
                    .resource_metrics
                    .remove(0)
                    .resource
            }
            path => panic!("unexpected signal path {path}"),
        }
    }
}

struct Collector {
    endpoint: String,
    uploads: mpsc::Receiver<Upload>,
    server: JoinHandle<()>,
}

impl Collector {
    async fn start(status: StatusCode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let (send, uploads) = mpsc::channel();
        let router = Router::new().fallback(post(
            move |uri: Uri, headers: HeaderMap, body: Bytes| async move {
                send.send(Upload {
                    path: uri.path().to_owned(),
                    headers,
                    body,
                })
                .unwrap();
                (status, [("content-type", "application/x-protobuf")])
            },
        ));
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            endpoint,
            uploads,
            server,
        }
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn app() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ourpanel"));
    command.env_clear().kill_on_drop(true);
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    command
}

fn attribute<'a>(resource: &'a Option<Resource>, key: &str) -> Option<&'a str> {
    let pair = resource
        .as_ref()?
        .attributes
        .iter()
        .find(|pair| pair.key == key)?;
    match pair.value.as_ref()?.value.as_ref()? {
        Value::StringValue(text) => Some(text),
        _ => None,
    }
}

async fn failed_startup(address: &str) -> Vec<Upload> {
    let collector = Collector::start(StatusCode::OK).await;
    let mut child = app();
    child
        .env("OURPANEL_LISTEN", address)
        .env("OTEL_EXPORTER_OTLP_ENDPOINT", &collector.endpoint);

    let exit = timeout(DEADLINE, child.output()).await.unwrap().unwrap();
    assert!(!exit.status.success(), "startup unexpectedly succeeded");
    collector.uploads.try_iter().collect()
}

#[tokio::test]
async fn failed_startup_omits_private_input_from_each_signal() {
    let private = format!("invalid-{}", Faker.fake::<u64>());

    let uploads = failed_startup(&private).await;
    let mut sanitized: Vec<_> = uploads
        .iter()
        .filter(|upload| !String::from_utf8_lossy(&upload.body).contains(&private))
        .map(|upload| upload.path.as_str())
        .collect();
    sanitized.sort_unstable();

    assert_eq!(sanitized, ["/v1/logs", "/v1/metrics", "/v1/traces"]);
}

#[tokio::test]
async fn failed_startup_flushes_correlated_logs_and_spans() {
    let uploads = failed_startup("").await;
    let traces = uploads.iter().find(|u| u.path == "/v1/traces").unwrap();
    let logs = uploads.iter().find(|u| u.path == "/v1/logs").unwrap();
    let trace_batch = ExportTraceServiceRequest::decode(traces.body.clone()).unwrap();
    let log_batch = ExportLogsServiceRequest::decode(logs.body.clone()).unwrap();
    let span = &trace_batch.resource_spans[0].scope_spans[0].spans[0];
    let events = &log_batch.resource_logs[0].scope_logs[0].log_records;

    let service = attribute(&trace_batch.resource_spans[0].resource, "service.name");
    let messages: Vec<_> = events
        .iter()
        .map(
            |event| match event.body.as_ref().and_then(|body| body.value.as_ref()) {
                Some(Value::StringValue(text)) => text.as_str(),
                _ => "<missing message>",
            },
        )
        .collect();
    let timestamps: Vec<_> = events.iter().map(|event| event.time_unix_nano).collect();
    let contexts: Vec<_> = events
        .iter()
        .map(|event| (&event.trace_id, &event.span_id))
        .collect();

    assert_all(
        "start and failure logs describe the exported startup span",
        [
            verify_that!(service, eq(Some("ourpanel"))),
            verify_that!(span.name, eq("ourpanel.startup")),
            verify_that!(
                messages,
                contains_exactly![
                    eq("ourpanel.startup started"),
                    starts_with("ourpanel.startup ended: failure")
                ]
                .in_order()
            ),
            verify_that!(
                timestamps,
                eq(vec![span.start_time_unix_nano, span.end_time_unix_nano])
            ),
            verify_that!(contexts, eq(vec![(&span.trace_id, &span.span_id); 2])),
        ],
    );
}

#[tokio::test]
async fn exported_metric_uses_the_signal_endpoint_and_bounded_labels() {
    let collector = Collector::start(StatusCode::OK).await;
    let custom_path = format!("/metrics-{}", Faker.fake::<u64>());
    let mut child = app();
    child
        .env("OURPANEL_LISTEN", "")
        .env("OTEL_EXPORTER_OTLP_ENDPOINT", &collector.endpoint)
        .env(
            "OTEL_EXPORTER_OTLP_METRICS_ENDPOINT",
            format!("{}{custom_path}", collector.endpoint),
        );

    let exit = timeout(DEADLINE, child.output()).await.unwrap().unwrap();
    let upload = collector
        .uploads
        .try_iter()
        .find(|u| u.path == custom_path)
        .unwrap();
    let batch = ExportMetricsServiceRequest::decode(upload.body).unwrap();
    let metric = &batch.resource_metrics[0].scope_metrics[0].metrics[0];

    let Some(Data::Histogram(histogram)) = &metric.data else {
        panic!("missing histogram")
    };
    let point = &histogram.data_points[0];
    let mut keys = point
        .attributes
        .iter()
        .map(|a| a.key.as_str())
        .collect::<Vec<_>>();
    keys.sort_unstable();

    assert_all(
        "the metrics endpoint receives one bounded startup duration",
        [
            verify_that!(exit.status.success(), eq(false)),
            verify_that!(metric.name, eq("ourpanel.operation.duration")),
            verify_that!(metric.unit, eq("s")),
            verify_that!(point.count, eq(1)),
            verify_that!(keys, eq(vec!["operation", "outcome"])),
        ],
    );
}

#[tokio::test]
async fn all_signals_use_the_configured_resource_identity() {
    let collector = Collector::start(StatusCode::OK).await;
    let service = Faker.fake::<String>();
    let zone = Faker.fake::<String>();
    let mut child = app();
    child
        .env("OURPANEL_LISTEN", "")
        .env("OTEL_EXPORTER_OTLP_ENDPOINT", &collector.endpoint)
        .env("OTEL_SERVICE_NAME", &service)
        .env(
            "OTEL_RESOURCE_ATTRIBUTES",
            format!("test.zone={zone},service.name=overridden"),
        );

    timeout(DEADLINE, child.output()).await.unwrap().unwrap();
    let uploads: Vec<_> = collector.uploads.try_iter().collect();
    let checks = uploads.iter().flat_map(|upload| {
        let resource = upload.resource();
        [
            verify_that!(
                attribute(&resource, "service.name"),
                eq(Some(service.as_str()))
            ),
            verify_that!(attribute(&resource, "test.zone"), eq(Some(zone.as_str()))),
            verify_that!(
                attribute(&resource, "service.version"),
                eq(Some(env!("CARGO_PKG_VERSION")))
            ),
        ]
        .map(|check| check.with_failure_message(|| upload.path.clone()))
    });

    assert_all(
        "all signals share the configured identity",
        std::iter::once(verify_that!(uploads.len(), eq(3))).chain(checks),
    );
}

#[tokio::test]
async fn the_export_marker_is_sent_only_in_headers() {
    let collector = Collector::start(StatusCode::OK).await;
    let marker = format!("synthetic-{}", Faker.fake::<u64>());
    let mut child = app();
    child
        .env("OURPANEL_LISTEN", "")
        .env("OTEL_EXPORTER_OTLP_ENDPOINT", &collector.endpoint)
        .env(
            "OTEL_EXPORTER_OTLP_HEADERS",
            format!("x-test-marker={marker}"),
        );

    let exit = timeout(DEADLINE, child.output()).await.unwrap().unwrap();
    let uploads: Vec<_> = collector.uploads.try_iter().collect();
    let leaked = String::from_utf8_lossy(&exit.stderr).contains(&marker);
    let mut checks = vec![
        verify_that!(leaked, eq(false)).failure_message("stderr"),
        verify_that!(uploads.len(), eq(3)),
    ];
    for upload in uploads {
        let mime = upload
            .headers
            .get("content-type")
            .and_then(|v| v.to_str().ok());
        let sent = upload
            .headers
            .get("x-test-marker")
            .is_some_and(|value| value == &marker);
        let in_body = String::from_utf8_lossy(&upload.body).contains(&marker);
        checks.extend(
            [
                verify_that!(mime, eq(Some("application/x-protobuf"))),
                verify_that!(sent, eq(true)),
                verify_that!(in_body, eq(false)),
            ]
            .map(|check| check.with_failure_message(|| upload.path.clone())),
        );
    }

    assert_all("the marker stays in the OTLP request headers", checks);
}

#[tokio::test]
async fn transient_errors_retry_once_but_terminal_errors_do_not() {
    for (status, attempts) in [
        (StatusCode::SERVICE_UNAVAILABLE, 2),
        (StatusCode::BAD_REQUEST, 1),
    ] {
        let collector = Collector::start(status).await;
        let mut child = app();
        child
            .env("OURPANEL_LISTEN", "")
            .env("OTEL_EXPORTER_OTLP_ENDPOINT", &collector.endpoint);

        let exit = timeout(DEADLINE, child.output()).await.unwrap().unwrap();
        let paths: Vec<_> = collector
            .uploads
            .try_iter()
            .map(|upload| upload.path)
            .collect();

        assert!(!exit.status.success());
        for path in ["/v1/logs", "/v1/traces", "/v1/metrics"] {
            assert_eq!(
                paths.iter().filter(|p| *p == path).count(),
                attempts,
                "{status} {path}"
            );
        }
    }
}

#[tokio::test]
async fn signal_override_alone_does_not_enable_export() {
    let collector = Collector::start(StatusCode::OK).await;
    let mut child = app();
    child
        .env("OURPANEL_LISTEN", "")
        .env("OTEL_EXPORTER_OTLP_TRACES_ENDPOINT", &collector.endpoint);

    let exit = timeout(DEADLINE, child.output()).await.unwrap().unwrap();

    assert_all(
        "a signal override alone leaves export disabled",
        [
            verify_that!(exit.status.success(), eq(false)),
            verify_that!(collector.uploads.try_iter().count(), eq(0)),
        ],
    );
}

#[tokio::test]
async fn disabled_sdk_does_not_contact_the_configured_receiver() {
    let collector = Collector::start(StatusCode::OK).await;
    let mut child = app();
    child
        .env("OURPANEL_LISTEN", "")
        .env("OTEL_EXPORTER_OTLP_ENDPOINT", &collector.endpoint)
        .env("OTEL_SDK_DISABLED", "true");

    let exit = timeout(DEADLINE, child.output()).await.unwrap().unwrap();

    assert_all(
        "the disabled SDK sends no startup telemetry",
        [
            verify_that!(exit.status.success(), eq(false)),
            verify_that!(collector.uploads.try_iter().count(), eq(0)),
        ],
    );
}

#[tokio::test]
async fn invalid_endpoint_reports_only_the_setting_and_preserves_startup_diagnostics() {
    let private = format!("malformed-{}", Faker.fake::<u64>());
    let mut child = app();
    child
        .env("OURPANEL_LISTEN", "")
        .env("OTEL_EXPORTER_OTLP_ENDPOINT", &private);

    let exit = timeout(DEADLINE, child.output()).await.unwrap().unwrap();
    let diagnostic = String::from_utf8(exit.stderr).unwrap();

    assert_all(
        "invalid telemetry configuration preserves safe startup diagnostics",
        [
            verify_that!(diagnostic.contains("OTEL_EXPORTER_OTLP_ENDPOINT"), eq(true)),
            verify_that!(diagnostic.contains(&private), eq(false)),
            verify_that!(diagnostic.contains("OURPANEL_LISTEN"), eq(true)),
        ],
    );
}

#[cfg(unix)]
async fn start_server(endpoint: &str) -> (tokio::process::Child, String) {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let mut child = app()
        .env("OURPANEL_LISTEN", "127.0.0.1:0")
        .env("OTEL_EXPORTER_OTLP_ENDPOINT", endpoint)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let ready = timeout(DEADLINE, stdout.next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let address = ready.strip_prefix("OurPanel listening on http://").unwrap();
    (child, address.to_owned())
}

#[cfg(unix)]
async fn get(address: &str, path: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    client.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    client.read_to_string(&mut response).await.unwrap();
    response
}

#[cfg(unix)]
async fn terminate(
    mut child: tokio::process::Child,
) -> (std::process::ExitStatus, std::process::ExitStatus) {
    let sent = Command::new("kill")
        .args(["-TERM", &child.id().unwrap().to_string()])
        .status()
        .await
        .unwrap();
    (sent, child.wait().await.unwrap())
}

#[cfg(unix)]
#[tokio::test]
async fn graceful_shutdown_exports_successful_requests_without_the_query() {
    let collector = Collector::start(StatusCode::OK).await;
    let (child, address) = start_server(&collector.endpoint).await;
    let private = format!("private-{}", Faker.fake::<u64>());
    let path = format!("/health?{private}");

    let response = timeout(DEADLINE, get(&address, &path)).await.unwrap();
    let (signal, exit) = timeout(DEADLINE, terminate(child)).await.unwrap();
    let uploads: Vec<_> = collector.uploads.try_iter().collect();
    let spans = uploads
        .iter()
        .filter(|upload| upload.path == "/v1/traces")
        .flat_map(|upload| {
            ExportTraceServiceRequest::decode(upload.body.clone())
                .unwrap()
                .resource_spans
        })
        .flat_map(|batch| batch.scope_spans)
        .flat_map(|scope| scope.spans);

    let names: Vec<_> = spans.map(|span| span.name).collect();
    let leaks: Vec<_> = uploads
        .iter()
        .filter(|upload| String::from_utf8_lossy(&upload.body).contains(&private))
        .map(|upload| upload.path.as_str())
        .collect();

    assert_all(
        "shutdown flushes the successful health request without its query",
        [
            verify_that!(response.ends_with("ok\n"), eq(true)),
            verify_that!(signal.success(), eq(true)),
            verify_that!(exit.success(), eq(true)),
            verify_that!(names, eq(vec!["ourpanel.startup", "GET /health"])),
            verify_that!(leaks, is_empty()),
        ],
    );
}

#[cfg(unix)]
async fn fill_export_batch(address: &str) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
    const BATCH_SIZE: usize = 128;
    let mut requests =
        format!("HEAD /health HTTP/1.1\r\nHost: {address}\r\n\r\n").repeat(BATCH_SIZE - 1);
    requests.push_str(&format!(
        "HEAD /health HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    ));
    client.write_all(requests.as_bytes()).await.unwrap();
    let mut responses = String::new();
    client.read_to_string(&mut responses).await.unwrap();
    assert_eq!(responses.matches("HTTP/1.1 200 OK").count(), BATCH_SIZE);
}

#[cfg(unix)]
#[tokio::test]
async fn stalled_collector_does_not_block_health_or_normal_shutdown() {
    let stalled = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", stalled.local_addr().unwrap());
    let (child, address) = start_server(&endpoint).await;
    // Fill an export batch on one connection instead of waiting for the flush timer.
    // The collector stays silent through the real process shutdown deadline.
    timeout(DEADLINE, fill_export_batch(&address))
        .await
        .unwrap();
    let (_held, _) = timeout(DEADLINE, stalled.accept()).await.unwrap().unwrap();

    let response = timeout(DEADLINE, get(&address, "/health")).await.unwrap();
    let (signal, exit) = timeout(DEADLINE, terminate(child)).await.unwrap();

    assert_all(
        "the stalled collector does not block the server lifecycle",
        [
            verify_that!(response.ends_with("ok\n"), eq(true)),
            verify_that!(signal.success(), eq(true)),
            verify_that!(exit.success(), eq(true)),
        ],
    );
}
