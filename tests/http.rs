use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use fake::{Fake, Faker};
use http_body_util::BodyExt;
use opentelemetry::{KeyValue, logs::AnyValue, trace::Status};
use opentelemetry_sdk::{
    logs::{InMemoryLogExporter, SdkLoggerProvider, in_memory_exporter::LogDataWithResource},
    metrics::SdkMeterProvider,
    trace::{InMemorySpanExporter, SdkTracerProvider, SpanData},
};
use ourpanel::{
    adapters::http,
    application::release::{ApplicationShell, Release},
    telemetry::Telemetry,
};
use support::assert_all;
use test_that::prelude::*;
use tower::ServiceExt;

mod support;

fn router() -> axum::Router {
    http::router(Release::Enabled(ApplicationShell), Telemetry::default())
}

#[tokio::test]
async fn disabled_shell_removes_the_route_for_all_methods() {
    let app = http::router(Release::Disabled, Telemetry::default());
    for path in [
        "/",
        "/whiteboard",
        "/settings",
        "/settings/themes",
        "/themes",
        "/themes/spring/theme.css",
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

async fn request_span(path: &str) -> (StatusCode, SpanData) {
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
    let request = Request::get(path).body(Body::empty()).unwrap();
    let response = app.oneshot(request).await.unwrap();
    let recorded = spans.get_finished_spans().unwrap();
    let Ok([span]) = <[SpanData; 1]>::try_from(recorded) else {
        panic!("expected one request span")
    };
    (response.status(), span)
}

#[tokio::test]
async fn matched_span_identifies_the_health_route() {
    let (status, span) = request_span("/health").await;

    assert_all(
        "the health span describes the successful GET",
        [
            verify_that!(status, eq(StatusCode::OK)),
            verify_that!(span.name.as_ref(), eq("GET /health")),
            verify_that!(span.status, eq(Status::Ok)),
            verify_that!(
                span.attributes,
                contains_each![
                    eq(KeyValue::new("http.request.method", "GET")),
                    eq(KeyValue::new("http.response.status_code", 200_i64)),
                    eq(KeyValue::new("http.route", "/health")),
                ]
            ),
        ],
    );
}

#[tokio::test]
async fn unmatched_span_classifies_a_404_without_a_route() {
    let path = format!("/missing-{}", Faker.fake::<u64>());

    let (status, span) = request_span(&path).await;
    let has_route = span
        .attributes
        .iter()
        .any(|pair| pair.key.as_str() == "http.route");

    assert_all(
        "the unknown path is represented only as unmatched",
        [
            verify_that!(status, eq(StatusCode::NOT_FOUND)),
            verify_that!(span.name.as_ref(), eq("GET <unmatched>")),
            verify_that!(span.status, eq(Status::Ok)),
            verify_that!(has_route, eq(false)),
            verify_that!(
                span.attributes,
                contains_each![
                    eq(KeyValue::new("http.request.method", "GET")),
                    eq(KeyValue::new("http.response.status_code", 404_i64)),
                ]
            ),
        ],
    );
}

async fn request_logs(private: &str) -> Vec<LogDataWithResource> {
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
    let known = Request::get(format!("/health?{private}"))
        .header(header::AUTHORIZATION, private)
        .body(Body::empty())
        .unwrap();
    let unknown = Request::builder()
        .method(private)
        .uri(format!("/{private}"))
        .body(Body::from(private.to_owned()))
        .unwrap();

    for request in [known, unknown] {
        app.clone().oneshot(request).await.unwrap();
    }
    logs.get_emitted_logs().unwrap()
}

#[tokio::test]
async fn request_logs_omit_private_request_data() {
    let private = format!("private-{}", Faker.fake::<u64>());

    let records = request_logs(&private).await;
    let leaked = format!("{records:?}").contains(&private);

    assert_all(
        "both requests produce sanitized log events",
        [
            verify_that!(records.len(), eq(4)),
            verify_that!(leaked, eq(false)),
        ],
    );
}

#[tokio::test]
async fn request_logs_show_the_route_and_response_status() {
    let marker = format!("marker-{}", Faker.fake::<u64>());

    let records = request_logs(&marker).await;
    let messages: Vec<_> = records
        .iter()
        .map(|entry| match entry.record.body().unwrap() {
            AnyValue::String(message) => message.as_str(),
            other => panic!("expected text, got {other:?}"),
        })
        .collect();

    assert_that!(
        messages,
        contains_exactly![
            eq("GET /health started"),
            starts_with("GET /health → 200 OK ("),
            eq("_OTHER <unmatched> started"),
            starts_with("_OTHER <unmatched> → 404 Not Found ("),
        ]
        .in_order()
    );
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    title: String,
    all_day: bool,
    start: String,
    end: String,
}

async fn sample_response(query: &str) -> axum::response::Response {
    let request = Request::get(format!("/calendar/samples?{query}"))
        .body(Body::empty())
        .unwrap();
    router().oneshot(request).await.unwrap()
}

async fn sample_events(query: &str) -> Vec<Entry> {
    let response = sample_response(query).await;
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    axum::Json::<Vec<Entry>>::from_bytes(&bytes).unwrap().0
}

#[tokio::test]
async fn a_valid_calendar_request_returns_ok() {
    let query = "start=2026-03-09&end=2026-03-10&zone=America%2FChicago";

    let response = sample_response(query).await;

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn calendar_responses_must_not_be_stored() {
    let query = "start=2026-03-09&end=2026-03-10&zone=America%2FChicago";

    let response = sample_response(query).await;

    assert_eq!(
        response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
}

#[tokio::test]
async fn the_all_day_trip_precedes_the_timed_lesson() {
    let query = "start=2026-03-09&end=2026-03-10&zone=America%2FChicago";

    let events = sample_events(query).await;
    let titles: Vec<_> = events.iter().map(|event| event.title.as_str()).collect();

    assert_eq!(titles, ["Lake weekend", "Piano lesson"]);
}

#[tokio::test]
async fn the_all_day_trip_keeps_its_civil_date_interval() {
    let query = "start=2026-03-09&end=2026-03-10&zone=America%2FChicago";

    let events = sample_events(query).await;
    let trip = events
        .iter()
        .find(|event| event.title == "Lake weekend")
        .expect("missing trip");

    assert_all(
        "the trip is an all-day interval",
        [
            verify_that!(trip.all_day, eq(true)),
            verify_that!(trip.start, eq("2026-03-09")).failure_message("inclusive arrival date"),
            verify_that!(trip.end, eq("2026-03-12")).failure_message("exclusive checkout date"),
        ],
    );
}

#[tokio::test]
async fn the_first_monday_lesson_after_dst_starts_uses_chicago_summer_time() {
    let query = "start=2026-03-09&end=2026-03-10&zone=America%2FChicago";

    let events = sample_events(query).await;
    let lesson = events
        .iter()
        .find(|event| event.title == "Piano lesson")
        .expect("missing lesson");

    assert_all(
        "the lesson starts at 4 PM Chicago daylight time",
        [
            verify_that!(lesson.all_day, eq(false)),
            verify_that!(lesson.start, eq("2026-03-09T21:00:00Z")),
        ],
    );
}

#[tokio::test]
async fn invalid_calendar_queries_are_rejected_without_echoing_input() {
    for query in [
        "start=2026-03-09&end=2026-03-10&zone=Unknown",
        "start=2026-03-09&end=2026-05-10&zone=UTC",
        "start=2026-03-09T12:00:00Z&end=2026-03-10&zone=UTC",
        "zone=UTC",
    ] {
        let response = sample_response(query).await;
        let (parts, body) = response.into_parts();
        let content = body.collect().await.unwrap().to_bytes();

        assert_all(
            query,
            [
                verify_that!(parts.status, eq(StatusCode::BAD_REQUEST)),
                verify_that!(content.len(), eq(0)),
            ],
        );
    }
}

#[tokio::test]
async fn settings_is_available_when_the_shell_is_enabled() {
    let request = Request::get("/settings").body(Body::empty()).unwrap();

    let response = router().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn today_returns_an_html_document() {
    let request = Request::get("/").body(Body::empty()).unwrap();

    let response = router().oneshot(request).await.unwrap();
    let mime = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());

    assert_all(
        "Today serves UTF-8 HTML",
        [
            verify_that!(response.status(), eq(StatusCode::OK)),
            verify_that!(mime, eq(Some("text/html; charset=utf-8"))),
        ],
    );
}

async fn html(request: Request<Body>) -> String {
    let response = router().oneshot(request).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[tokio::test]
async fn today_identifies_the_current_page() {
    let request = Request::get("/").body(Body::empty()).unwrap();

    let page = html(request).await;

    assert_all(
        "Today is the active page",
        [
            verify_that!(page.contains("<title>Today · OurPanel</title>"), eq(true)),
            verify_that!(page.contains(r#"<h1 id="heading">Today</h1>"#), eq(true)),
            verify_that!(page.contains(r#"href="/" aria-current="page""#), eq(true)),
        ],
    );
}

#[tokio::test]
async fn install_identity_is_independent_of_the_page_title() {
    for (path, title) in [
        ("/", "Today"),
        ("/settings", "Settings"),
        ("/whiteboard", "Whiteboard"),
    ] {
        let request = Request::get(path).body(Body::empty()).unwrap();

        let page = html(request).await;

        assert!(
            page.contains(&format!("<title>{title} · OurPanel</title>")),
            "{path}"
        );
        assert!(
            page.contains(r#"rel="manifest" href="/assets/ourpanel.webmanifest""#),
            "{path}"
        );
        assert!(
            page.contains(r#"name="apple-mobile-web-app-title" content="OurPanel""#),
            "{path}"
        );
        assert!(page.contains(r#"rel="apple-touch-icon""#), "{path}");
    }
}

#[tokio::test]
async fn install_manifest_launches_one_standalone_app_at_today() {
    let request = Request::get("/assets/ourpanel.webmanifest")
        .body(Body::empty())
        .unwrap();

    let app: serde_json::Value = serde_json::from_str(&html(request).await).unwrap();

    assert_eq!(
        ["name", "short_name", "id", "start_url", "scope", "display"]
            .map(|field| app[field].as_str().unwrap()),
        ["OurPanel", "OurPanel", "/", "/", "/", "standalone"]
    );
}

#[tokio::test]
async fn today_links_to_whiteboard() {
    let request = Request::get("/").body(Body::empty()).unwrap();

    let page = html(request).await;

    assert!(page.contains(r#"href="/whiteboard""#));
}

#[tokio::test]
async fn today_loads_local_shell_assets() {
    let request = Request::get("/").body(Body::empty()).unwrap();

    let page = html(request).await;

    assert_all(
        "Today loads its stylesheet and script",
        [
            verify_that!(page.contains(r#"href="/assets/shell.css""#), eq(true)),
            verify_that!(page.contains(r#"src="/assets/app.js""#), eq(true)),
        ],
    );
}

#[tokio::test]
async fn whiteboard_supports_direct_and_enhanced_navigation() {
    for enhanced in [false, true] {
        let mut request = Request::get("/whiteboard");
        if enhanced {
            request = request.header("HX-Request", "true");
        }

        let page = html(request.body(Body::empty()).unwrap()).await;

        assert_all(
            &format!("Whiteboard navigation (enhanced: {enhanced})"),
            [
                verify_that!(
                    page.contains("<title>Whiteboard · OurPanel</title>"),
                    eq(true)
                ),
                verify_that!(
                    page.contains(r#"<h1 id="heading">Whiteboard</h1>"#),
                    eq(true)
                ),
                verify_that!(
                    page.contains(r#"href="/whiteboard" aria-current="page""#),
                    eq(true)
                ),
                verify_that!(page.contains(r#"href="/""#), eq(true)),
                verify_that!(page.contains("Reloading clears this board"), eq(true)),
            ],
        );
    }
}

#[tokio::test]
async fn embedded_assets_have_browser_compatible_content_types() {
    for (name, mime) in [
        ("ourpanel.webmanifest", "application/manifest+json"),
        ("apple-touch-icon.png", "image/png"),
        ("favicon.png", "image/png"),
        ("ourpanel-192.png", "image/png"),
        ("ourpanel-512.png", "image/png"),
        ("ourpanel-maskable.png", "image/png"),
        ("app.js", "text/javascript; charset=utf-8"),
        ("pages.js", "text/javascript; charset=utf-8"),
        ("shell.css", "text/css; charset=utf-8"),
        ("icons.woff2", "font/woff2"),
        ("inter-latin-wght-normal.woff2", "font/woff2"),
        ("calendar-icons.webp", "image/webp"),
        ("day.webp", "image/webp"),
        ("night.webp", "image/webp"),
    ] {
        let request = Request::get(format!("/assets/{name}"))
            .body(Body::empty())
            .unwrap();

        let response = router().oneshot(request).await.unwrap();

        let headers = response.headers();
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok());
        let length = headers
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()?.parse::<usize>().ok());

        assert_all(
            name,
            [
                verify_that!(response.status(), eq(StatusCode::OK)),
                verify_that!(content_type, eq(Some(mime))),
                verify_that!(length, some(gt(0))),
            ],
        );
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

    let mime = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());

    assert_all(
        "plain text liveness response",
        [
            verify_that!(parts.status, eq(StatusCode::OK)),
            verify_that!(mime, eq(Some("text/plain; charset=utf-8"))),
            verify_that!(bytes.as_ref(), eq(b"ok\n".as_slice())),
        ],
    );
}

#[tokio::test]
async fn head_has_no_body() {
    for path in ["/", "/health", "/whiteboard", "/assets/day.webp"] {
        let request = Request::head(path).body(Body::empty()).unwrap();

        let response = router().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();

        assert_all(
            &format!("HEAD {path}"),
            [
                verify_that!(parts.status, eq(StatusCode::OK)),
                verify_that!(bytes.len(), eq(0)),
            ],
        );
    }
}

#[tokio::test]
async fn unknown_pages_are_not_available() {
    let missing = format!("/missing-{}", Faker.fake::<u64>());
    for path in [&missing, "/today"] {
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
