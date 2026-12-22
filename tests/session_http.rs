use axum::{
    Router,
    routing::{get, post},
};
use fake::Fake;
use ourpanel::{
    adapters::{
        bootstrap,
        http::sessions::{authenticated_cookie, protect, routes},
        server::Listeners,
        sqlite::SCHEMA,
    },
    application::{
        accounts::{Accounts, Registration},
        sessions::{Sessions, Transition},
    },
    identity::{DisplayName, Username},
    session::{ElevationPolicy, Requirement},
    telemetry::Telemetry,
};
use reqwest::{Client, StatusCode};
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tempfile::tempdir;
use tokio::sync::oneshot;

#[tokio::test]
async fn anonymous_mutations_require_origin_and_exactly_one_session_bound_proof() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let manager = Arc::new(Sessions::new(db, ElevationPolicy::default()));
    let dashboard = Router::new().route(
        "/save",
        post(|body: String| async move {
            if body == "value=1" {
                StatusCode::NO_CONTENT
            } else {
                StatusCode::BAD_REQUEST
            }
        }),
    );
    let private = Router::new().route("/account", get(|| async { StatusCode::OK }));
    let app = routes(manager.clone())
        .merge(protect(dashboard, manager.clone(), Requirement::Dashboard))
        .merge(protect(private, manager, Requirement::Account));
    let config =
        bootstrap::parse("[lan]\nlisten='127.0.0.1:0'\ntransport='http'", dir.path()).unwrap();
    let listeners = Listeners::bind(config).await.unwrap();
    let origin = format!("http://{}", listeners.lan_address());
    let (stop, signal) = oneshot::channel();
    let server = tokio::spawn(listeners.serve(
        app,
        Telemetry::default(),
        async move {
            signal.await.unwrap();
            Ok(())
        },
        Duration::from_secs(2),
    ));
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let bootstrap = client
        .get(format!("{origin}/session/csrf"))
        .send()
        .await
        .unwrap();
    let header = bootstrap.headers()["set-cookie"].to_str().unwrap();
    assert!(header.starts_with("ourpanel-http-guest="));
    let cookie = header.split(';').next().unwrap().to_owned();
    let csrf = bootstrap.text().await.unwrap();
    let different = client
        .get(format!("{origin}/session/csrf"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let send = || {
        client
            .post(format!("{origin}/save"))
            .header("cookie", &cookie)
    };
    let valid = || send().header("origin", &origin);
    let form = || valid().header("content-type", "application/x-www-form-urlencoded");

    let cases = [
        ("missing origin", 403, send().header("x-csrf-token", &csrf)),
        (
            "different origin",
            403,
            send()
                .header("origin", "http://other.test")
                .header("x-csrf-token", &csrf),
        ),
        ("missing proof", 403, valid()),
        (
            "different session",
            403,
            valid().header("x-csrf-token", different),
        ),
        (
            "duplicate header",
            403,
            valid()
                .header("x-csrf-token", &csrf)
                .header("x-csrf-token", &csrf),
        ),
        (
            "duplicate field",
            403,
            form().body(format!("_csrf={csrf}&_csrf={csrf}")),
        ),
        ("oversize form", 413, form().body("x".repeat(65537))),
        (
            "header and field",
            403,
            form()
                .header("x-csrf-token", &csrf)
                .body(format!("_csrf={csrf}")),
        ),
        (
            "duplicate cookie",
            400,
            valid()
                .header("cookie", &cookie)
                .header("x-csrf-token", &csrf),
        ),
        (
            "spoofed HTTPS",
            403,
            client
                .get(format!("{origin}/account"))
                .header("cookie", &cookie)
                .header("x-forwarded-proto", "https"),
        ),
        (
            "native form",
            204,
            form().body(format!("value=1&_csrf={csrf}")),
        ),
        (
            "HTMX",
            204,
            valid()
                .header("hx-request", "true")
                .header("x-csrf-token", &csrf)
                .body("value=1"),
        ),
        (
            "script",
            204,
            valid().header("x-csrf-token", &csrf).body("value=1"),
        ),
        (
            "interaction",
            204,
            client
                .post(format!("{origin}/session/activity"))
                .header("cookie", &cookie)
                .header("origin", &origin)
                .header("x-csrf-token", &csrf),
        ),
    ];

    let mut mismatches = Vec::new();
    for (name, expected, request) in cases {
        let actual = request.send().await.unwrap().status().as_u16();
        if actual != expected {
            mismatches.push((name, expected, actual));
        }
    }
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();

    assert!(
        mismatches.is_empty(),
        "case, expected, actual: {mismatches:?}"
    );
}

#[tokio::test]
async fn trusted_https_proxy_cannot_bypass_personal_or_document_authorization() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = db
        .register(
            Registration::FirstAdministrator,
            Username::new(12_usize.fake()).unwrap(),
            DisplayName::new(8_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    let manager = Arc::new(Sessions::new(db, ElevationPolicy::minutes(0).unwrap()));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let login = manager.login(id, now).await.unwrap();
    let ordinary = manager.authenticated(&login.cookie, now).await.unwrap();
    let admin = manager
        .transition(&ordinary, Transition::Elevate, now)
        .await
        .unwrap();
    let mut app = routes(manager.clone());
    for (path, requirement) in [
        ("/users", Requirement::Users),
        ("/account", Requirement::Account),
        ("/credentials", Requirement::FreshAccount),
    ] {
        let router = Router::new().route(path, get(|| async { StatusCode::OK }));
        app = app.merge(protect(router, manager.clone(), requirement));
    }
    let config=bootstrap::parse("[lan]\nlisten='127.0.0.1:0'\ntransport='trusted_proxy'\ntrusted_proxies=['127.0.0.1']\nbootstrap_origins=['https://panel.test']",dir.path()).unwrap();
    let listeners = Listeners::bind(config).await.unwrap();
    let origin = format!("http://{}", listeners.lan_address());
    let (stop, signal) = oneshot::channel();
    let server = tokio::spawn(listeners.serve(
        app,
        Telemetry::default(),
        async move {
            signal.await.unwrap();
            Ok(())
        },
        Duration::from_secs(2),
    ));
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let direct = |path: &str| {
        client.get(format!("{origin}/{path}")).header(
            "cookie",
            format!("__Host-ourpanel={}", admin.cookie.encode()),
        )
    };
    let proxy = |path: &str| {
        direct(path)
            .header("x-forwarded-proto", "https")
            .header("x-forwarded-host", "panel.test")
    };
    let proof = admin.document.unwrap();

    let mut observed = Vec::new();
    for request in [
        direct("account"),
        proxy("account"),
        proxy("users"),
        proxy("users").header("x-administration-document", &proof),
        proxy("credentials").header("x-administration-document", &proof),
    ] {
        observed.push(request.send().await.unwrap().status().as_u16());
    }
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();

    assert_eq!(observed, [403, 200, 403, 200, 403]);
}

#[tokio::test]
async fn issuing_and_removing_the_login_cookie_both_preserve_host_only_attributes() {
    use axum::response::IntoResponse;
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = db
        .register(
            Registration::FirstAdministrator,
            Username::new(12_usize.fake()).unwrap(),
            DisplayName::new(8_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    let manager = Sessions::new(db, ElevationPolicy::default());
    let login = manager.login(id, 0).await.unwrap();

    let attributes = [Some(&login.cookie), None].map(|token| {
        let response = authenticated_cookie(token).into_response();
        let cookie = axum_extra::extract::cookie::Cookie::parse(
            response.headers()["set-cookie"].to_str().unwrap(),
        )
        .unwrap();
        (
            cookie.name().to_owned(),
            cookie.secure(),
            cookie.http_only(),
            cookie.same_site(),
            cookie.path().map(str::to_owned),
            cookie.domain().is_none(),
            cookie.max_age().unwrap().whole_seconds(),
        )
    });

    assert_eq!(
        attributes,
        [7_776_000, 0].map(|age| (
            "__Host-ourpanel".to_owned(),
            Some(true),
            Some(true),
            Some(axum_extra::extract::cookie::SameSite::Lax),
            Some("/".to_owned()),
            true,
            age
        ))
    );
}
