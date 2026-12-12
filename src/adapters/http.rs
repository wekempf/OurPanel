use askama::Template;
use axum::{Router, http::StatusCode, response::Html, routing::get};

#[derive(Template)]
#[template(path = "index.html")]
struct Index;

pub fn router() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/health", get(|| async { "ok\n" }))
}

async fn index() -> Result<Html<String>, StatusCode> {
    // Template details are never exposed in an error response.
    Index
        .render()
        .map(Html)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
