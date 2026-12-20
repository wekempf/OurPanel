use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path as FilePath, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore, watch};

const MAX_AGE: Duration = Duration::from_secs(300);
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn schedule(name: &str) -> Option<String> {
    let (month, day) = name
        .split_once('-')
        .map_or((name, None), |(m, d)| (m, Some(d)));
    let index = MONTHS.iter().position(|m| *m == month)?;
    let month = index + 1;
    match day {
        None => Some(format!("{month:02}")),
        Some(day) => {
            if day.len() > 2 || !day.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let day = day.parse::<u8>().ok()?;
            let last = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][index];
            (1..=last)
                .contains(&day)
                .then(|| format!("{month:02}-{day:02}"))
        }
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id != "default"
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

#[derive(Deserialize, Serialize)]
struct Theme {
    id: String,
    name: String,
    author: String,
    version: String,
    api_version: u8,
    #[serde(skip_deserializing)]
    preview: bool,
    #[serde(skip)]
    directory: PathBuf,
}

fn file_in(root: &FilePath, name: &FilePath) -> Option<PathBuf> {
    if !name.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let path = root.join(name).canonicalize().ok()?;
    (path.starts_with(root) && path.is_file()).then_some(path)
}

fn read_limited(path: &FilePath, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn package(path: &FilePath) -> Option<Theme> {
    let root = path.canonicalize().ok()?;
    let manifest = file_in(&root, FilePath::new("theme.toml"))?;
    let data = read_limited(&manifest, 16 * 1024)?;
    let mut theme: Theme = toml::from_str(std::str::from_utf8(&data).ok()?).ok()?;
    if theme.api_version != 1
        || !valid_id(&theme.id)
        || [&theme.name, &theme.author, &theme.version]
            .iter()
            .any(|s| s.trim().is_empty())
    {
        return None;
    }
    let css = file_in(&root, FilePath::new("theme.css"))?;
    if css.metadata().ok()?.len() > 1024 * 1024 {
        return None;
    }
    theme.preview = file_in(&root, FilePath::new("preview.webp")).is_some();
    theme.directory = root;
    Some(theme)
}

#[derive(Default, Serialize)]
struct Catalog {
    themes: BTreeMap<String, Theme>,
    schedule: BTreeMap<String, String>,
    warnings: usize,
}

fn entries(directory: &FilePath) -> io::Result<Vec<PathBuf>> {
    let mut paths = fs::read_dir(directory)?
        .map(|entry| entry.map(|e| e.path()))
        .take(513)
        .collect::<io::Result<Vec<_>>>()?;
    if paths.len() > 512 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    paths.sort();
    Ok(paths)
}

impl Catalog {
    fn scan(root: &FilePath) -> Self {
        let mut catalog = Self::default();
        let paths = match entries(root) {
            Ok(paths) => paths,
            Err(error) => {
                catalog.warnings = usize::from(error.kind() != io::ErrorKind::NotFound);
                return catalog;
            }
        };
        let mut slots: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut remaining = 512;
        for path in paths {
            if let Some(slot) = path.file_name().and_then(|s| s.to_str()).and_then(schedule) {
                if path.is_symlink() {
                    catalog.warnings += 1;
                    continue;
                }
                let Ok(children) = entries(&path) else {
                    catalog.warnings += 1;
                    continue;
                };
                if children.len() > remaining {
                    catalog.warnings += 1;
                    continue;
                }
                remaining -= children.len();
                for child in children {
                    if let Some(id) = catalog.add(&child) {
                        slots.entry(slot.clone()).or_default().insert(id);
                    }
                }
            } else {
                catalog.add(&path);
            }
        }
        for (slot, mut ids) in slots {
            if ids.len() == 1 {
                catalog
                    .schedule
                    .insert(slot, ids.pop_first().expect("one identifier"));
            } else {
                catalog.warnings += 1;
            }
        }
        catalog
    }

    fn add(&mut self, path: &FilePath) -> Option<String> {
        if path.is_file() {
            return None;
        }
        let Some(theme) = package(path) else {
            self.warnings += 1;
            return None;
        };
        let id = theme.id.clone();
        self.themes.entry(id.clone()).or_insert(theme);
        Some(id)
    }
}

#[cfg(test)]
mod tests;

struct Snapshot {
    catalog: Catalog,
    scanned: Instant,
}

#[derive(Clone)]
pub(super) struct Themes {
    root: Option<Arc<PathBuf>>,
    current: watch::Sender<Arc<Snapshot>>,
    scanning: Arc<Mutex<()>>,
    reads: Arc<Semaphore>,
}

impl Default for Themes {
    fn default() -> Self {
        Self {
            root: None,
            current: watch::Sender::new(Arc::new(Snapshot {
                catalog: Catalog::default(),
                scanned: Instant::now(),
            })),
            scanning: Arc::new(Mutex::new(())),
            reads: Arc::new(Semaphore::new(4)),
        }
    }
}

impl Themes {
    pub(super) async fn load(root: PathBuf) -> Self {
        let themes = Self {
            root: Some(Arc::new(root)),
            ..Self::default()
        };
        let initial = themes.current.borrow().clone();
        themes.refresh(&initial).await;
        themes
    }

    async fn refresh(&self, observed: &Arc<Snapshot>) -> Arc<Snapshot> {
        let Some(root) = self.root.clone() else {
            return observed.clone();
        };
        let guard = self.scanning.clone().lock_owned().await;
        if !Arc::ptr_eq(&self.current.borrow(), observed) {
            return self.current.borrow().clone();
        }
        // Keep the scan single-flight even if the initiating browser disconnects.
        let current = self.current.clone();
        let result = tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let catalog = Catalog::scan(&root);
            current.send_replace(Arc::new(Snapshot {
                catalog,
                scanned: Instant::now(),
            }));
        })
        .await;
        if result.is_err() {
            return observed.clone();
        }
        self.current.borrow().clone()
    }
}

fn should_refresh(settings: bool, age: Duration, unknown: bool) -> bool {
    unknown || (settings && age >= MAX_AGE)
}

#[derive(Deserialize)]
struct Lookup {
    preferred: Option<String>,
}

async fn catalog(
    State(themes): State<Themes>,
    Query(query): Query<Lookup>,
    uri: axum::http::Uri,
) -> Response {
    let mut snapshot = themes.current.borrow().clone();
    let unknown = query
        .preferred
        .is_some_and(|id| valid_id(&id) && !snapshot.catalog.themes.contains_key(&id));
    if should_refresh(
        uri.path() == "/settings/themes",
        snapshot.scanned.elapsed(),
        unknown,
    ) {
        snapshot = themes.refresh(&snapshot).await;
    }
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(&snapshot.catalog),
    )
        .into_response()
}

fn mime(path: &FilePath) -> Option<&'static str> {
    Some(match path.extension()?.to_str()? {
        "css" => "text/css; charset=utf-8",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => return None,
    })
}

async fn asset(
    State(themes): State<Themes>,
    Path((id, name)): Path<(String, String)>,
) -> Result<Response, StatusCode> {
    let name = PathBuf::from(name);
    let mime = mime(&name).ok_or(StatusCode::NOT_FOUND)?;
    if !valid_id(&id) {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut snapshot = themes.current.borrow().clone();
    for attempt in 0..2 {
        if let Some(theme) = snapshot.catalog.themes.get(&id) {
            let root = theme.directory.clone();
            let relative = name.clone();
            let permit = themes
                .reads
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            let bytes = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let file = file_in(&root, &relative)?;
                read_limited(&file, 16 * 1024 * 1024)
            })
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            if let Some(bytes) = bytes {
                return Ok((
                    [
                        (header::CONTENT_TYPE, mime),
                        (header::CACHE_CONTROL, "no-cache"),
                        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                        (
                            header::CONTENT_SECURITY_POLICY,
                            "default-src 'none'; sandbox",
                        ),
                    ],
                    bytes,
                )
                    .into_response());
            }
            if name != FilePath::new("theme.css") {
                break;
            }
        }
        if attempt == 0 {
            snapshot = themes.refresh(&snapshot).await;
        }
    }
    Err(StatusCode::NOT_FOUND)
}

pub(super) fn routes(themes: Themes) -> Router {
    Router::new()
        .route("/themes", get(catalog))
        .route("/settings/themes", get(catalog))
        .route("/themes/{id}/{*name}", get(asset))
        .with_state(themes)
}
