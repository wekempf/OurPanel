use fake::Fake;
use ourpanel::{
    adapters::{bootstrap, http, installation, server::Listeners},
    application::{
        accounts::{Accounts, Registration},
        release::{ApplicationShell, Release},
        sessions::Sessions,
    },
    identity::{DisplayName, Username},
    session::ElevationPolicy,
    telemetry::Telemetry,
};
use reqwest::{Client, StatusCode};
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::oneshot;

#[tokio::test]
async fn profile_changes_need_an_ordinary_session_but_credentials_need_fresh_verification() {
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
    let id = db
        .register(
            Registration::FirstAdministrator,
            Username::new(12_usize.fake()).unwrap(),
            DisplayName::new(12_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    db.write(|tx| {
        tx.execute_batch(
            "UPDATE installation SET phase='complete';
         INSERT INTO household VALUES(1,'https://panel.test','panel.test','both',8,0,0,0,0,1,2);",
        )
    })
    .await
    .unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let issued = Sessions::new(db.clone(), ElevationPolicy::default())
        .login(id, now)
        .await
        .unwrap();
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
    let request = |path: &str, method| {
        client
            .request(method, format!("{origin}/{path}"))
            .header(
                "cookie",
                format!("__Host-ourpanel={}", issued.cookie.encode()),
            )
            .header("x-forwarded-proto", "https")
            .header("x-forwarded-host", "panel.test")
            .header("origin", "https://panel.test")
    };
    let csrf = request("session/csrf", reqwest::Method::GET)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let post = |path: &str| {
        request(path, reqwest::Method::POST)
            .header("content-type", "application/json")
            .header("x-csrf-token", &csrf)
    };
    let display = 15_usize.fake::<String>();

    let profile = post("account/profile")
        .body(serde_json::json!({"display":display}).to_string())
        .send()
        .await
        .unwrap();
    let saved = db.find(id).await.unwrap().unwrap();
    let security = post("account/security")
        .body(r#"{"action":"register"}"#)
        .send()
        .await
        .unwrap();
    let calendar = post("account/calendar")
        .body(r#"{"action":"status"}"#)
        .send()
        .await
        .unwrap();
    let upload =
        || request("account/picture", reqwest::Method::POST).header("content-type", "image/png");
    let no_proof = upload()
        .header("x-picture-owner", id.url_segment())
        .send()
        .await
        .unwrap();
    let wrong_user = upload()
        .header("x-csrf-token", &csrf)
        .header("x-picture-owner", "another-account")
        .send()
        .await
        .unwrap();
    let too_large = upload()
        .header("x-csrf-token", &csrf)
        .header("x-picture-owner", id.url_segment())
        .body(vec![0; 65537])
        .send()
        .await
        .unwrap();
    let logout = post("account/sign-out").send().await.unwrap();
    let replay = request("account/details", reqwest::Method::GET)
        .send()
        .await
        .unwrap();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();

    assert_eq!(
        (
            profile.status(),
            saved.display_name.as_str(),
            security.status(),
            calendar.status()
        ),
        (
            StatusCode::NO_CONTENT,
            display.as_str(),
            StatusCode::FORBIDDEN,
            StatusCode::FORBIDDEN
        )
    );
    assert_eq!(
        (no_proof.status(), wrong_user.status(), too_large.status()),
        (
            StatusCode::FORBIDDEN,
            StatusCode::FORBIDDEN,
            StatusCode::PAYLOAD_TOO_LARGE
        )
    );
    assert_eq!(
        (logout.status(), replay.status()),
        (StatusCode::NO_CONTENT, StatusCode::UNAUTHORIZED)
    );
}
