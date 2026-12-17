use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use fake::{Fake, Faker};
use http_body_util::BodyExt;
use opentelemetry::{KeyValue, logs::AnyValue, trace::Status};
use opentelemetry_sdk::{
    logs::{InMemoryLogExporter, SdkLoggerProvider},
    metrics::SdkMeterProvider,
    trace::{InMemorySpanExporter, SdkTracerProvider},
};
use ourpanel::{
    adapters::http,
    application::release::{ApplicationShell, Release},
    telemetry::Telemetry,
};
use tower::ServiceExt;

fn router() -> axum::Router {
    http::router(Release::Enabled(ApplicationShell), Telemetry::default())
}

#[tokio::test]
async fn disabled_shell_removes_the_route_for_all_methods() {
    let app = http::router(Release::Disabled, Telemetry::default());
    for path in [
        "/",
        "/whiteboard",
        "/calendar/samples",
        "/assets/app.js",
        "/assets/day.webp",
    ] {
        for method in [Method::GET, Method::HEAD, Method::POST] {
            let request = Request::builder()
                .method(&method)
                .uri(path)
                .body(Body::empty())
                .unwrap();

            let response = app.clone().oneshot(request).await.unwrap();

            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {path}");
        }
    }
}

#[tokio::test]
async fn spans_identify_matched_routes_without_recording_unknown_paths() {
    let spans = InMemorySpanExporter::default();
    let traces = SdkTracerProvider::builder()
        .with_simple_exporter(spans.clone())
        .build();
    let telemetry = Telemetry::from_providers(
        &traces,
        &SdkLoggerProvider::builder().build(),
        &SdkMeterProvider::default(),
    );
    let app = http::router(Release::Disabled, telemetry);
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
    assert_eq!(recorded[0].name, "GET /health");
    assert_eq!(recorded[1].name, "GET <unmatched>");
    for (span, code) in recorded.iter().zip([200_i64, 404]) {
        assert_eq!(span.status, Status::Ok);
        assert!(
            span.attributes
                .contains(&KeyValue::new("http.request.method", "GET"))
        );
        assert!(
            span.attributes
                .contains(&KeyValue::new("http.response.status_code", code))
        );
    }
    assert!(
        recorded[0]
            .attributes
            .contains(&KeyValue::new("http.route", "/health"))
    );
    assert!(
        !recorded[1]
            .attributes
            .iter()
            .any(|pair| pair.key.as_str() == "http.route")
    );
}

#[tokio::test]
async fn request_logs_show_the_route_and_status_but_not_private_request_data() {
    let logs = InMemoryLogExporter::default();
    let logger = SdkLoggerProvider::builder()
        .with_simple_exporter(logs.clone())
        .build();
    let telemetry = Telemetry::from_providers(
        &SdkTracerProvider::default(),
        &logger,
        &SdkMeterProvider::default(),
    );
    let app = http::router(Release::Disabled, telemetry);
    let private = format!("private-{}", Faker.fake::<u64>());
    let known = Request::get(format!("/health?{private}"))
        .header(header::AUTHORIZATION, &private)
        .body(Body::empty())
        .unwrap();
    let unknown = Request::builder()
        .method(private.as_str())
        .uri(format!("/{private}"))
        .body(Body::from(private.clone()))
        .unwrap();

    for request in [known, unknown] {
        app.clone().oneshot(request).await.unwrap();
    }
    let records = logs.get_emitted_logs().unwrap();

    let messages: Vec<_> = records
        .iter()
        .map(|entry| match entry.record.body().unwrap() {
            AnyValue::String(message) => message.as_str(),
            other => panic!("expected text, got {other:?}"),
        })
        .collect();

    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0], "GET /health started");
    assert!(messages[1].starts_with("GET /health → 200 OK ("));
    assert_eq!(messages[2], "_OTHER <unmatched> started");
    assert!(messages[3].starts_with("_OTHER <unmatched> → 404 Not Found ("));
    assert!(!format!("{records:?}").contains(&private));
}

#[tokio::test]
async fn samples_include_the_trip_and_lesson_on_the_first_monday_after_dst_starts() {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Entry {
        all_day: bool,
        start: String,
        end: String,
    }
    let request =
        Request::get("/calendar/samples?start=2026-03-09&end=2026-03-10&zone=America%2FChicago")
            .body(Body::empty())
            .unwrap();

    let response = router().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    let axum::Json(events) = axum::Json::<Vec<Entry>>::from_bytes(&bytes).unwrap();

    assert_eq!(parts.status, StatusCode::OK);
    assert_eq!(parts.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(events.len(), 2);
    assert!(events[0].all_day);
    assert_eq!(events[0].start, "2026-03-09");
    assert_eq!(events[0].end, "2026-03-12");
    assert!(!events[1].all_day);
    assert_eq!(events[1].start, "2026-03-09T21:00:00Z");
}

#[tokio::test]
async fn invalid_calendar_queries_are_rejected_without_echoing_input() {
    for query in [
        "start=2026-03-09&end=2026-03-10&zone=Unknown",
        "start=2026-03-09&end=2026-05-10&zone=UTC",
        "start=2026-03-09T12:00:00Z&end=2026-03-10&zone=UTC",
        "zone=UTC",
    ] {
        let request = Request::get(format!("/calendar/samples?{query}"))
            .body(Body::empty())
            .unwrap();

        let response = router().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let content = body.collect().await.unwrap().to_bytes();

        assert_eq!(parts.status, StatusCode::BAD_REQUEST);
        assert!(content.is_empty());
    }
}

#[tokio::test]
async fn today_is_a_complete_page_with_a_link_to_the_whiteboard() {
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
    assert!(html.contains("<title>Today · OurPanel</title>"));
    assert!(html.contains(r#"<h1 id="heading">Today</h1>"#));
    assert!(html.contains(r#"href="/" aria-current="page""#));
    assert!(html.contains(r#"href="/whiteboard""#));
    assert!(html.contains(r#"href="/assets/shell.css""#));
    assert!(html.contains(r#"src="/assets/app.js""#));
}

#[tokio::test]
async fn whiteboard_supports_direct_and_enhanced_navigation() {
    for enhanced in [false, true] {
        let mut request = Request::get("/whiteboard");
        if enhanced {
            request = request.header("HX-Request", "true");
        }

        let response = router()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let html = std::str::from_utf8(&bytes).unwrap();

        assert!(html.contains("<title>Whiteboard · OurPanel</title>"));
        assert!(html.contains(r#"<h1 id="heading">Whiteboard</h1>"#));
        assert!(html.contains(r#"href="/whiteboard" aria-current="page""#));
        assert!(html.contains(r#"href="/""#));
        assert!(html.contains("not available yet"));
    }
}

#[tokio::test]
async fn embedded_assets_have_browser_compatible_content_types() {
    for (name, mime) in [
        ("app.js", "text/javascript; charset=utf-8"),
        ("shell.css", "text/css; charset=utf-8"),
        ("icons.woff2", "font/woff2"),
        ("inter-latin-wght-normal.woff2", "font/woff2"),
        ("day.webp", "image/webp"),
        ("night.webp", "image/webp"),
    ] {
        let request = Request::get(format!("/assets/{name}"))
            .body(Body::empty())
            .unwrap();

        let response = router().oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK, "{name}");
        assert_eq!(response.headers()[header::CONTENT_TYPE], mime);
        assert_ne!(response.headers()[header::CONTENT_LENGTH], "0");
    }
}

#[tokio::test]
async fn unpublished_assets_are_not_served_from_the_filesystem() {
    let request = Request::get("/assets/shell.ts")
        .body(Body::empty())
        .unwrap();

    let response = router().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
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
    for path in ["/", "/health", "/whiteboard", "/assets/day.webp"] {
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
    for path in [&missing, "/today", "/settings"] {
        let request = Request::get(path).body(Body::empty()).unwrap();

        let response = router().oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND, "GET {path}");
    }
}

#[tokio::test]
async fn read_only_endpoints_reject_mutation_methods() {
    for path in ["/", "/health", "/whiteboard", "/assets/app.js"] {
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
