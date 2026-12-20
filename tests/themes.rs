use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use ourpanel::{
    adapters::http,
    application::release::{ApplicationShell, Release},
    telemetry::Telemetry,
};
use std::fs;
use tower::ServiceExt;

const SPRING: &str = include_str!("../acceptance/themes/April-01/Spring/theme.toml");
const CSS: &str = include_str!("../acceptance/themes/April-01/Spring/theme.css");

#[tokio::test]
async fn copies_of_the_same_theme_share_one_picker_entry_and_schedule() {
    let root = tempfile::tempdir().unwrap();
    for name in ["Spring", "April/Copy", "April/Another"] {
        let package = root.path().join(name);
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("theme.toml"), SPRING).unwrap();
        fs::write(package.join("theme.css"), CSS).unwrap();
    }
    let app = http::with_themes(
        Release::Enabled(ApplicationShell),
        Telemetry::default(),
        root.path().to_owned(),
    )
    .await;
    let request = Request::get("/settings/themes")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    let data = response.into_body().collect().await.unwrap().to_bytes();
    let catalog = std::str::from_utf8(&data).unwrap();

    assert_eq!(
        (
            catalog.matches(r#""id":"spring""#).count(),
            catalog.contains(r#""04":"spring""#)
        ),
        (1, true)
    );
}

#[tokio::test]
async fn distinct_themes_in_one_schedule_keep_the_slot_unassigned() {
    let root = tempfile::tempdir().unwrap();
    for id in ["first", "second"] {
        let package = root.path().join("April-01").join(id);
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("theme.toml"), SPRING.replace("spring", id)).unwrap();
        fs::write(package.join("theme.css"), CSS).unwrap();
    }
    let app = http::with_themes(
        Release::Enabled(ApplicationShell),
        Telemetry::default(),
        root.path().to_owned(),
    )
    .await;
    let request = Request::get("/themes").body(Body::empty()).unwrap();

    let response = app.oneshot(request).await.unwrap();
    let data = response.into_body().collect().await.unwrap().to_bytes();

    assert!(
        std::str::from_utf8(&data)
            .unwrap()
            .contains(r#""schedule":{}"#)
    );
}

#[tokio::test]
async fn a_missing_id_is_checked_again_after_installation() {
    let root = tempfile::tempdir().unwrap();
    let app = http::with_themes(
        Release::Enabled(ApplicationShell),
        Telemetry::default(),
        root.path().to_owned(),
    )
    .await;
    let package = root.path().join("April-01/Spring");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("theme.toml"), SPRING).unwrap();
    fs::write(package.join("theme.css"), CSS).unwrap();
    let request = Request::get("/themes/spring/theme.css")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    let data = response.into_body().collect().await.unwrap().to_bytes();

    assert_eq!(data, CSS.as_bytes());
}

#[cfg(unix)]
#[tokio::test]
async fn scheduled_package_links_can_reuse_external_theme_directories() {
    let root = tempfile::tempdir().unwrap();
    let package = tempfile::tempdir().unwrap();
    fs::write(package.path().join("theme.toml"), SPRING).unwrap();
    fs::write(package.path().join("theme.css"), CSS).unwrap();
    fs::create_dir(root.path().join("April")).unwrap();
    std::os::unix::fs::symlink(package.path(), root.path().join("April/Spring")).unwrap();
    let app = http::with_themes(
        Release::Enabled(ApplicationShell),
        Telemetry::default(),
        root.path().to_owned(),
    )
    .await;
    let request = Request::get("/themes/spring/theme.css")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[cfg(unix)]
#[tokio::test]
async fn asset_links_cannot_leave_the_resolved_package() {
    let root = tempfile::tempdir().unwrap();
    let package = root.path().join("Spring");
    fs::create_dir(&package).unwrap();
    fs::write(package.join("theme.toml"), SPRING).unwrap();
    fs::write(package.join("theme.css"), CSS).unwrap();
    fs::write(root.path().join("outside.css"), CSS).unwrap();
    std::os::unix::fs::symlink("../outside.css", package.join("linked.css")).unwrap();
    let app = http::with_themes(
        Release::Enabled(ApplicationShell),
        Telemetry::default(),
        root.path().to_owned(),
    )
    .await;
    let request = Request::get("/themes/spring/linked.css")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
