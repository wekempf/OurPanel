use crate::{
    application::release::{ApplicationShell, Release},
    telemetry::Telemetry,
};
use askama::Template;
mod account;
mod administration;
mod album;
mod calendar;
mod connection;
mod decorations;
mod enrollment;
mod events;
mod photos;
mod picture;
mod remote;
pub mod sessions;
mod setup;
mod tasks;
pub use setup::{calendar_provider, installed, installed_with_provider};
mod themes;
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
    installed: bool,
    remote: bool,
    weather: bool,
    tasks: bool,
    decorations: bool,
    photos: &'static [photos::Photo],
    panel: bool,
    page: Page,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Today,
    Tasks,
    Whiteboard,
    Settings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Tasks => "Tasks & Chores",
            Self::Whiteboard => "Whiteboard",
            Self::Settings => "Settings",
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Today => "/",
            Self::Tasks => "/tasks",
            Self::Whiteboard => "/whiteboard",
            Self::Settings => "/settings",
        }
    }
}

/// Only installed applications can supply an authenticated remote site.
pub struct Sites {
    pub lan: Router,
    pub(crate) remote: Option<Router>,
}
impl From<Router> for Sites {
    fn from(lan: Router) -> Self {
        Self { lan, remote: None }
    }
}

pub fn router(shell: Release<ApplicationShell>, telemetry: Telemetry) -> Router {
    routes(shell, telemetry, themes::Themes::default())
}

pub async fn with_themes(
    shell: Release<ApplicationShell>,
    telemetry: Telemetry,
    root: std::path::PathBuf,
) -> Router {
    match shell {
        Release::Enabled(_) => routes(shell, telemetry, themes::Themes::load(root).await),
        Release::Disabled => router(shell, telemetry),
    }
}

fn routes(
    shell: Release<ApplicationShell>,
    telemetry: Telemetry,
    themes: themes::Themes,
) -> Router {
    let routes = Router::new().route("/health", get(|| async { "ok\n" }));
    let routes = match shell {
        Release::Enabled(ApplicationShell) => routes
            .route(Page::Today.path(), get(|| async { index(Page::Today) }))
            .route(
                Page::Whiteboard.path(),
                get(|| async { index(Page::Whiteboard) }),
            )
            .route(
                Page::Settings.path(),
                get(|| async { index(Page::Settings) }),
            )
            .merge(themes::routes(themes))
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
        "ourpanel.webmanifest" => "application/manifest+json",
        "favicon.png" => "image/png",
        "apple-touch-icon.png" => "image/png",
        "ourpanel-192.png" => "image/png",
        "ourpanel-512.png" => "image/png",
        "ourpanel-maskable.png" => "image/png",
        "security.css" => "text/css; charset=utf-8",
        "enroll.js" => "text/javascript; charset=utf-8",
        "account.js" => "text/javascript; charset=utf-8",
        "setup.js" => "text/javascript; charset=utf-8",
        "app.js" => "text/javascript; charset=utf-8",
        "pages.js" => "text/javascript; charset=utf-8",
        "shell.css" => "text/css; charset=utf-8",
        "calendar-icons.webp" => "image/webp",
        "day.webp" => "image/webp",
        "night.webp" => "image/webp",
        "inter-latin-wght-normal.woff2" => "font/woff2",
        "icons.woff2" => "font/woff2",
        "identity.ttf" => "font/ttf",
        "session.js" => "text/javascript; charset=utf-8",
        "picture.js" => "text/javascript; charset=utf-8",
        "inter-license.txt" => "text/plain; charset=utf-8",
        "material-license.txt" => "text/plain; charset=utf-8",
        "calendar-licenses.txt" => "text/plain; charset=utf-8",
        "htmx-license.txt" => "text/plain; charset=utf-8",
    }
}

fn index(page: Page) -> Result<Html<String>, StatusCode> {
    // Template details are never exposed in an error response.
    Index {
        page,
        installed: false,
        remote: false,
        weather: false,
        tasks: false,
        decorations: false,
        photos: &[],
        panel: false,
    }
    .render()
    .map(Html)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}
