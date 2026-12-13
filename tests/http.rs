use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use fake::{Fake, Faker};
use http_body_util::BodyExt;
use opentelemetry::{KeyValue, trace::Status};
use opentelemetry_sdk::{
    logs::{InMemoryLogExporter, SdkLoggerProvider},
    metrics::SdkMeterProvider,
    trace::{InMemorySpanExporter, SdkTracerProvider},
};
use ourpanel::{
    adapters::http::{router, router_with_telemetry},
    telemetry::Telemetry,
};
use tower::ServiceExt;

#[tokio::test]
async fn known_and_unknown_paths_share_one_successful_operation_name() {
    let spans = InMemorySpanExporter::default();
    let traces = SdkTracerProvider::builder()
        .with_simple_exporter(spans.clone())
        .build();
    let telemetry = Telemetry::from_providers(
        &traces,
        &SdkLoggerProvider::builder().build(),
        &SdkMeterProvider::default(),
    );
    let app = router_with_telemetry(telemetry);
    let known = Request::get("/health").body(Body::empty()).unwrap();
    let unknown = Request::get(format!("/missing-{}", Faker.fake::<u64>()))
        .body(Body::empty())
        .unwrap();

    let found = app.clone().oneshot(known).await.unwrap();
    let missing = app.oneshot(unknown).await.unwrap();
    let recorded = spans.get_finished_spans().unwrap();

    assert_eq!(found.status(), StatusCode::OK);
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert_eq!(recorded.len(), 2);
    for span in recorded {
        assert_eq!(span.name, "ourpanel.http.request");
        assert_eq!(span.status, Status::Ok);
        assert_eq!(span.attributes, [KeyValue::new("outcome", "success")]);
    }
}

#[tokio::test]
async fn request_logs_exclude_paths_and_queries() {
    let logs = InMemoryLogExporter::default();
    let logger = SdkLoggerProvider::builder()
        .with_simple_exporter(logs.clone())
        .build();
    let telemetry = Telemetry::from_providers(
        &SdkTracerProvider::default(),
        &logger,
        &SdkMeterProvider::default(),
    );
    let app = router_with_telemetry(telemetry);
    let private = format!("private-{}", Faker.fake::<u64>());
    let uris = [format!("/health?{private}"), format!("/{private}")];

    for uri in uris {
        let request = Request::get(uri).body(Body::empty()).unwrap();
        app.clone().oneshot(request).await.unwrap();
    }
    let records = logs.get_emitted_logs().unwrap();

    assert_eq!(records.len(), 4);
    assert!(!format!("{records:?}").contains(&private));
}

#[tokio::test]
async fn index_is_an_html_foundation_page() {
    let request = Request::get("/").body(Body::empty()).unwrap();

    let response = router().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    let html = std::str::from_utf8(&bytes).unwrap();

    assert_eq!(parts.status, StatusCode::OK);
    assert_eq!(
        parts.headers[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    assert!(html.contains("<title>OurPanel</title>"));
    assert!(html.contains("<h1>OurPanel</h1>"));
    assert!(html.contains("not available yet"));
}

#[tokio::test]
async fn health_is_plain_text_liveness() {
    let request = Request::get("/health").body(Body::empty()).unwrap();

    let response = router().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();

    assert_eq!(parts.status, StatusCode::OK);
    assert_eq!(
        parts.headers[header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );
    assert_eq!(bytes, "ok\n");
}

#[tokio::test]
async fn head_has_no_body() {
    for path in ["/", "/health"] {
        let request = Request::head(path).body(Body::empty()).unwrap();

        let response = router().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();

        assert_eq!(parts.status, StatusCode::OK, "HEAD {path}");
        assert!(bytes.is_empty(), "HEAD {path}");
    }
}

#[tokio::test]
async fn unknown_pages_are_not_available() {
    let missing = format!("/missing-{}", Faker.fake::<u64>());
    for path in [&missing, "/today", "/whiteboard", "/settings"] {
        let request = Request::get(path).body(Body::empty()).unwrap();

        let response = router().oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND, "GET {path}");
    }
}

#[tokio::test]
async fn read_only_endpoints_reject_mutation_methods() {
    for path in ["/", "/health"] {
        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            let request = Request::builder()
                .method(&method)
                .uri(path)
                .body(Body::empty())
                .unwrap();

            let response = router().oneshot(request).await.unwrap();

            assert_eq!(
                response.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "{method} {path}"
            );
        }
    }
}
