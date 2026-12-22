use fake::Fake;
use ourpanel::{
    adapters::{bootstrap, http, installation, server::Listeners, sqlite::SCHEMA},
    application::{
        release::{ApplicationShell, Release},
        setup::Setup,
    },
    telemetry::Telemetry,
};
use reqwest::{Client, StatusCode};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::sync::oneshot;

const CONFIG: &str = r#"
[storage]
database='panel.db'
[setup]
code_file='code'
[lan]
listen='127.0.0.1:0'
transport='trusted_proxy'
trusted_proxies=['127.0.0.1']
bootstrap_origins=['https://panel.test']
"#;

#[tokio::test]
async fn optional_code_and_csrf_protect_a_single_atomic_claim_across_two_browsers() {
    let dir = tempfile::tempdir().unwrap();
    let code = 24_usize.fake::<String>();
    std::fs::write(dir.path().join("code"), &code).unwrap();
    let settings = || bootstrap::parse(CONFIG, dir.path()).unwrap();
    installation::initialize(settings(), None).await.unwrap();
    let state = Arc::new(installation::open(&settings()).await.unwrap());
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
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap();
    let post = |path: &str| {
        client
            .post(format!("{origin}/{path}"))
            .header("x-forwarded-proto", "https")
            .header("x-forwarded-host", "panel.test")
            .header("origin", "https://panel.test")
            .header("content-type", "application/json")
    };
    let mut browsers = Vec::new();
    for _ in 0..2 {
        let response = client
            .get(format!("{origin}/session/csrf"))
            .header("x-forwarded-proto", "https")
            .header("x-forwarded-host", "panel.test")
            .send()
            .await
            .unwrap();
        let cookie = response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let csrf = response.text().await.unwrap();
        let started = post("setup/start")
            .header("cookie", &cookie)
            .header("x-csrf-token", &csrf)
            .send()
            .await
            .unwrap();
        assert_eq!(started.status(), StatusCode::NO_CONTENT);
        browsers.push((cookie, csrf));
    }
    let attempt = |index: usize, secret: &str| {
        let body = json!({"action":"password","password":32_usize.fake::<String>(),"details":{
            "username":format!("admin{index}"),"display":12_usize.fake::<String>(),"code":secret,
            "rp":"panel.test","methods":"passwords","minimum":12,"common":true,
            "uppercase":false,"lowercase":false,"digit":false,"special":false
        }});
        post("setup/claim")
            .header("cookie", &browsers[index].0)
            .body(body.to_string())
    };
    let claim = |i: usize, secret: &str| attempt(i, secret).header("x-csrf-token", &browsers[i].1);

    let unproven = attempt(0, &code).send().await.unwrap().status();
    let wrong = claim(0, "").send().await.unwrap().status();
    let (one, two) = tokio::join!(claim(0, &code).send(), claim(1, &code).send());
    let mut statuses = [
        one.unwrap().status().as_u16(),
        two.unwrap().status().as_u16(),
    ];
    statuses.sort();
    let closed = claim(0, &code).send().await.unwrap().status();
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    std::fs::remove_file(dir.path().join("code")).unwrap();
    let reopened = installation::open(&settings()).await.unwrap();
    let home = reopened.database.household().await.unwrap().unwrap();
    let admins=reopened.database.read(|db|db.query_row(
        "SELECT count(*) FROM accounts a JOIN passwords p ON p.account=a.id WHERE role='administrator' AND state='active'",[],|row|row.get::<_,i64>(0),
    )).await.unwrap();

    assert_eq!(
        (unproven, wrong),
        (StatusCode::FORBIDDEN, StatusCode::FORBIDDEN)
    );
    assert_eq!((statuses, closed), ([200, 409], StatusCode::CONFLICT));
    assert_eq!(
        (admins, home.policy.minimum(), home.origin.as_str()),
        (1, 12, "https://panel.test")
    );
}

#[tokio::test]
async fn a_configured_code_file_cannot_silently_become_optional() {
    let dir = tempfile::tempdir().unwrap();
    let settings = || bootstrap::parse(CONFIG, dir.path()).unwrap();
    installation::initialize(settings(), None).await.unwrap();

    let result = installation::open(&settings()).await;

    assert!(matches!(
        result,
        Err(installation::Error::SetupCode(std::io::ErrorKind::NotFound))
    ));
}

#[tokio::test]
async fn absent_household_configuration_after_completion_does_not_reopen_setup() {
    let dir = tempfile::tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    db.write(|tx| tx.execute("INSERT INTO installation VALUES(1,'complete',NULL)", []))
        .await
        .unwrap();

    let result = db.household().await;

    assert!(matches!(
        result,
        Err(ourpanel::application::setup::Error::Unavailable)
    ));
}
