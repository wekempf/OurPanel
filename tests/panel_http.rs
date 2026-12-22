use ourpanel::{
    adapters::{bootstrap, http, installation, server::Listeners},
    application::{
        panels::Panels,
        release::{ApplicationShell, Release},
    },
    telemetry::Telemetry,
};
use reqwest::{Client, StatusCode};
use std::{sync::Arc, time::Duration};
use tokio::sync::oneshot;

#[tokio::test]
async fn whiteboard_navigation_and_direct_access_require_a_current_panel_cookie() {
    let dir = tempfile::tempdir().unwrap();
    let settings = || {
        bootstrap::parse(
            r#"
        [storage]
        database='house.db'
        [lan]
        listen='127.0.0.1:0'
        transport='trusted_proxy'
        trusted_proxies=['127.0.0.1']
        bootstrap_origins=['https://panel.test']
    "#,
            dir.path(),
        )
        .unwrap()
    };
    installation::initialize(settings(), None).await.unwrap();
    let state = Arc::new(installation::open(&settings()).await.unwrap());
    let db = &state.database;
    db.write(|tx| {
        tx.execute_batch(
            "UPDATE installation SET phase='complete';
         INSERT INTO household VALUES(1,'https://panel.test','panel.test','both',8,0,0,0,0,1,2);",
        )
    })
    .await
    .unwrap();
    let token = db.designate(None, None, 1).await.unwrap();
    let registration = db.panel(&token).await.unwrap().unwrap();
    let app = http::installed(
        state.clone(),
        Release::Enabled(ApplicationShell),
        Telemetry::default(),
    )
    .await;
    let listeners = Listeners::bind(settings()).await.unwrap();
    let origin = format!("http://{}", listeners.lan_address());
    let (stop, signal) = oneshot::channel();
    let server = tokio::spawn(listeners.serve(
        app,
        Telemetry::default(),
        async move {
            signal.await.unwrap();
            Ok(())
        },
        Duration::from_secs(3),
    ));
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let get = |path: &str| {
        client
            .get(format!("{origin}/{path}"))
            .header("x-forwarded-proto", "https")
            .header("x-forwarded-host", "panel.test")
    };
    let panel = |path: &str| {
        get(path).header(
            "cookie",
            format!("__Host-ourpanel-panel={}", token.encode()),
        )
    };

    let ordinary = get("").send().await.unwrap().text().await.unwrap();
    let absent = get("whiteboard").send().await.unwrap().status();
    let registered = panel("").send().await.unwrap().text().await.unwrap();
    let board = panel("whiteboard")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    db.revoke_panel(registration).await.unwrap();
    let revoked = panel("whiteboard").send().await.unwrap().status();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();

    assert_eq!(
        (
            ordinary.contains("href=\"/whiteboard\""),
            absent,
            registered.contains("href=\"/whiteboard\""),
            board.contains("data-panel-board"),
            revoked
        ),
        (
            false,
            StatusCode::NOT_FOUND,
            true,
            true,
            StatusCode::NOT_FOUND
        )
    );
}
