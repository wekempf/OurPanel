use crate::{
    application::release::{ApplicationShell, Release},
    telemetry::Telemetry,
};
use askama::Template;
mod calendar;
use axum::{
    Router,
    extract::{MatchedPath, Path, Request},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};

#[derive(Template)]
#[template(path = "index.html")]
struct Index {
    page: Page,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Today,
    Whiteboard,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Whiteboard => "Whiteboard",
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Today => "/",
            Self::Whiteboard => "/whiteboard",
        }
    }
}

pub fn router(shell: Release<ApplicationShell>, telemetry: Telemetry) -> Router {
    let routes = Router::new().route("/health", get(|| async { "ok\n" }));
    let routes = match shell {
        Release::Enabled(ApplicationShell) => routes
            .route(Page::Today.path(), get(|| async { index(Page::Today) }))
            .route(
                Page::Whiteboard.path(),
                get(|| async { index(Page::Whiteboard) }),
            )
            .route("/calendar/samples", get(calendar::samples))
            .route("/assets/{name}", get(asset)),
        Release::Disabled => routes,
    };
    routes.layer(middleware::from_fn(move |request: Request, next: Next| {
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

async fn asset(Path(name): Path<String>) -> Response {
    macro_rules! assets {
        ($($file:literal => $mime:literal),+ $(,)?) => {
            match name.as_str() {
                $($file => ([(header::CONTENT_TYPE, $mime), (header::CACHE_CONTROL, "no-cache")],
                    include_bytes!(concat!(env!("OUT_DIR"), "/shell/assets/", $file)).as_slice()).into_response(),)+
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        };
    }
    assets! {
        "app.js" => "text/javascript; charset=utf-8",
        "shell.css" => "text/css; charset=utf-8",
        "day.webp" => "image/webp",
        "night.webp" => "image/webp",
        "inter-latin-wght-normal.woff2" => "font/woff2",
        "icons.woff2" => "font/woff2",
        "inter-license.txt" => "text/plain; charset=utf-8",
        "material-license.txt" => "text/plain; charset=utf-8",
        "calendar-licenses.txt" => "text/plain; charset=utf-8",
        "htmx-license.txt" => "text/plain; charset=utf-8",
    }
}

fn index(page: Page) -> Result<Html<String>, StatusCode> {
    // Template details are never exposed in an error response.
    Index { page }
        .render()
        .map(Html)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
