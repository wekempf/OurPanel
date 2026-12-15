use crate::telemetry::Telemetry;
use askama::Template;
use axum::{
    Router,
    extract::{MatchedPath, Request},
    http::StatusCode,
    middleware::{self, Next},
    response::Html,
    routing::get,
};

#[derive(Template)]
#[template(path = "index.html")]
struct Index;

pub fn router() -> Router {
    router_with_telemetry(Telemetry::default())
}

pub fn router_with_telemetry(telemetry: Telemetry) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/health", get(|| async { "ok\n" }))
        .layer(middleware::from_fn(move |request: Request, next: Next| {
            let telemetry = telemetry.clone();
            async move {
                let route = request.extensions().get::<MatchedPath>().cloned();
                let method = request.method().clone();
                telemetry
                    .http_request(method, route, next.run(request))
                    .await
            }
        }))
}

async fn index() -> Result<Html<String>, StatusCode> {
    // Template details are never exposed in an error response.
    Index
        .render()
        .map(Html)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
