//! HTTP adapter integration tests. No sockets or external services are needed.
use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use ourpanel::adapters::http::router;
use tower::ServiceExt;

async fn request(method: Method, path: &str) -> axum::response::Response {
    router()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn index_is_an_html_foundation_page() {
    let response = request(Method::GET, "/").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains("<title>OurPanel</title>"));
    assert!(html.contains("<h1>OurPanel</h1>"));
    assert!(html.contains("not available yet"));
}

#[tokio::test]
async fn health_is_plain_text_liveness() {
    let response = request(Method::GET, "/health").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );
    assert_eq!(
        response.into_body().collect().await.unwrap().to_bytes(),
        "ok\n"
    );
}

#[tokio::test]
async fn head_has_no_body() {
    for path in ["/", "/health"] {
        let response = request(Method::HEAD, path).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .is_empty()
        );
    }
}

#[tokio::test]
async fn unknown_pages_are_not_available() {
    for path in ["/missing", "/today", "/whiteboard", "/settings"] {
        assert_eq!(
            request(Method::GET, path).await.status(),
            StatusCode::NOT_FOUND
        );
    }
}

#[tokio::test]
async fn read_only_endpoints_reject_mutation_methods() {
    for path in ["/", "/health"] {
        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            assert_eq!(
                request(method, path).await.status(),
                StatusCode::METHOD_NOT_ALLOWED
            );
        }
    }
}
