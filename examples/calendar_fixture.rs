//! Disposable installed LAN fixture. Every outbound hostname resolves to the
//! same isolated HTTPS fake; no external DNS, proxy or production credentials.
use axum::{
    Json, Router,
    extract::Path,
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
};
use axum_server::tls_rustls::RustlsConfig;
use base64::{Engine, engine::general_purpose::STANDARD};
use ourpanel::{
    adapters::{
        bootstrap, http, installation,
        server::{self, Listeners},
    },
    application::{
        provider::{self, Provider},
        release::{
            ApplicationShell, CalendarDecorations, HouseholdTasks, Release, ReleaseDecisions,
            SleepMode, Weather,
        },
    },
    telemetry::Telemetry,
};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    net::{SocketAddr, TcpListener},
    sync::{Arc, Mutex},
    time::Duration,
};

struct Loopback(SocketAddr);
impl Resolve for Loopback {
    fn resolve(&self, _: Name) -> Resolving {
        let addresses: Addrs = Box::new(std::iter::once(self.0));
        Box::pin(async move { Ok(addresses) })
    }
}

type Appointments = Arc<std::sync::Mutex<std::collections::BTreeMap<String, (String, String)>>>;
async fn calendar(
    axum::Extension(events): axum::Extension<Appointments>,
    method: Method,
    uri: axum::http::Uri,
    headers: HeaderMap,
    body: String,
) -> Response {
    let Some(login) = headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Basic "))
        .and_then(|s| STANDARD.decode(s).ok())
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !login.starts_with(b"demo@example.test:") {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let path = uri.path();
    let mut entries = events.lock().unwrap();
    if method.as_str() == "PROPFIND" && matches!(path, "/events/" | "/personal/") {
        return (StatusCode::MULTI_STATUS,r#"<multistatus xmlns="DAV:"><response><href>/events/</href><propstat><prop><current-user-privilege-set><privilege><write/></privilege></current-user-privilege-set></prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#.replace("/events/",path)).into_response();
    }
    if method.as_str() == "REPORT" && matches!(path, "/events/" | "/personal/") {
        let mut xml =
            String::from(r#"<multistatus xmlns="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">"#);
        for (name, (tag, text)) in entries.iter().filter(|(name, _)| name.starts_with(path)) {
            let data = text
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            xml.push_str(&format!("<response><href>{name}</href><propstat><prop><getetag>{tag}</getetag><c:calendar-data>{data}</c:calendar-data></prop><status>HTTP/1.1 200 OK</status></propstat></response>"));
        }
        xml.push_str("</multistatus>");
        return (StatusCode::MULTI_STATUS, xml).into_response();
    }
    if (path.starts_with("/events/") || path.starts_with("/personal/"))
        && path.ends_with(".ics")
        && matches!(method, Method::PUT | Method::DELETE)
    {
        let valid = match entries.get(path) {
            Some((tag, _)) => headers.get("if-match").is_some_and(|v| v == tag.as_str()),
            None => method == Method::PUT && headers.get("if-none-match").is_some_and(|v| v == "*"),
        };
        if !valid {
            return StatusCode::PRECONDITION_FAILED.into_response();
        }
        if method == Method::DELETE {
            entries.remove(path);
        } else {
            entries.insert(path.into(), (format!("\"{}\"", uuid::Uuid::new_v4()), body));
        }
        return StatusCode::NO_CONTENT.into_response();
    }
    let properties = match (method.as_str(), path) {
        ("PROPFIND","/")=>"<current-user-principal><href>/principal/</href></current-user-principal>".to_owned(),
        ("PROPFIND","/principal/")=>"<c:calendar-home-set><href>/home/</href></c:calendar-home-set>".to_owned(),
        ("PROPFIND","/home/")=>return (StatusCode::MULTI_STATUS,r#"<multistatus xmlns="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><response><href>/events/</href><propstat><prop><resourcetype><c:calendar/></resourcetype><displayname>Family &amp; friends</displayname></prop><status>HTTP/1.1 200 OK</status></propstat></response><response><href>/personal/</href><propstat><prop><resourcetype><c:calendar/></resourcetype><displayname>Studio</displayname></prop><status>HTTP/1.1 200 OK</status></propstat></response><response><href>/unavailable/</href><propstat><prop><resourcetype><c:calendar/></resourcetype><displayname>Unavailable</displayname></prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#).into_response(),
        ("REPORT","/unavailable/")=>return StatusCode::FORBIDDEN.into_response(),
        _=>return StatusCode::NOT_FOUND.into_response(),
    };
    (StatusCode::MULTI_STATUS,format!(r#"<multistatus xmlns="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><response><href>{path}</href><propstat><prop>{properties}</prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#)).into_response()
}

fn sample_events() -> Appointments {
    let today = jiff::tz::TimeZone::UTC
        .to_datetime(jiff::Timestamp::now())
        .date();
    let mut appointments = std::collections::BTreeMap::new();
    for (id, title, offset, time) in [
        ("picnic", "Family picnic", 0, None),
        ("music", "Piano lesson", -15, Some((16, 17))),
        ("garden", "Community garden", -14, Some((9, 11))),
        ("games", "Board game night", -13, Some((18, 20))),
        ("books", "Library club", -11, Some((14, 15))),
    ] {
        let date = today.checked_add(jiff::Span::new().days(offset)).unwrap();
        let day = date.strftime("%Y%m%d");
        let schedule = match time {
            Some((start, end)) => format!(
                "DTSTART:{day}T{start:02}0000\nDTEND:{day}T{end:02}0000\nRRULE:FREQ=WEEKLY;COUNT=6"
            ),
            None => format!("DTSTART;VALUE=DATE:{day}"),
        };
        appointments.insert(format!("/events/{id}.ics"),(format!("\"{id}\""),format!("BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:{id}\n{schedule}\nSUMMARY:{title}\nEND:VEVENT\nEND:VCALENDAR")));
    }
    Arc::new(std::sync::Mutex::new(appointments))
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = listener.local_addr().unwrap();
    let tls = rcgen::generate_simple_self_signed(vec![
        "127.0.0.1".into(),
        "caldav.icloud.com".into(),
        "api.open-meteo.com".into(),
    ])
    .unwrap();
    fs::write(home.join("manager.pem"), tls.cert.pem()).unwrap();
    let token = uuid::Uuid::new_v4().to_string();
    fs::write(home.join("service"), &token).unwrap();
    let kv = Arc::new(Mutex::new(HashMap::<String, Value>::new()));
    let fake = Router::new()
        .route(
            "/v1/kv/{op}/calendar/{id}",
            any(
                move |method: Method,
                      Path((op, id)): Path<(String, String)>,
                      headers: HeaderMap,
                      body: String| async move {
                    if !headers
                        .get("x-vault-token")
                        .is_some_and(|h| h.as_bytes() == token.as_bytes())
                    {
                        return StatusCode::FORBIDDEN.into_response();
                    }
                    let mut kv = kv.lock().unwrap();
                    match (method, op.as_str()) {
                        (Method::POST, "data") if !kv.contains_key(&id) => {
                            let value: Value = serde_json::from_str(&body).unwrap();
                            kv.insert(id, value["data"].clone());
                            Json(json!({"data":{"version":1}})).into_response()
                        }
                        (Method::GET, "data") => {
                            Json(json!({"data":{"data":kv.get(&id)}})).into_response()
                        }
                        (Method::DELETE, "metadata") => {
                            kv.remove(&id);
                            StatusCode::NO_CONTENT.into_response()
                        }
                        _ => StatusCode::BAD_REQUEST.into_response(),
                    }
                },
            ),
        )
        .route("/v1/forecast", axum::routing::get(|| async {
            Json(json!({"current":{"time":jiff::Timestamp::now().as_second(),"temperature_2m":-2.0,"apparent_temperature":-5.0,"relative_humidity_2m":78,"wind_speed_10m":16.0,"weather_code":71,"is_day":1}}))
        }))
        .fallback(calendar).layer(axum::Extension(sample_events()));
    let config = RustlsConfig::from_der(
        vec![tls.cert.der().to_vec()],
        tls.signing_key.serialize_der(),
    )
    .await
    .unwrap();
    let upstream = axum_server::from_tcp_rustls(listener, config)
        .unwrap()
        .serve(fake.into_make_service());
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let settings = || {
        bootstrap::parse(
            &format!(
                r#"
        [storage]
        database='panel.db'
        [lan]
        listen='127.0.0.1:{port}'
        transport='https'
        bootstrap_origins=['https://localhost:{port}']
        certificate='cert.pem'
        private_key='leaf.key'
        trusted_ca='root.pem'
        [remote]
        listen='127.0.0.1:0'
        transport='https'
        bootstrap_origins=['https://localhost:{port}']
        certificate='cert.pem'
        private_key='leaf.key'
        trusted_ca='root.pem'
        [weather]
        latitude=0.0
        longitude=0.0
        units='imperial'
        [openbao]
        address='https://{endpoint}'
        mount='kv'
        prefix='calendar'
        token_file='service'
        trusted_ca='manager.pem'
    "#
            ),
            home,
        )
        .unwrap()
    };
    installation::initialize(settings(), Some(home.join("sign.key")))
        .await
        .unwrap();
    let state = Arc::new(installation::open(&settings()).await.unwrap());
    let builder = || {
        reqwest::Client::builder()
            .no_proxy()
            .dns_resolver(Arc::new(Loopback(endpoint)))
            .tls_certs_only([reqwest::Certificate::from_der(tls.cert.der()).unwrap()])
    };
    let weather = Arc::new(ourpanel::adapters::weather::Forecast::new(
        settings().weather.unwrap(),
        Telemetry::default(),
        builder(),
    ));
    let cloud = provider::client(Telemetry::default(), builder()).unwrap();
    let provider = Arc::new(
        Provider::new(
            state.database.clone(),
            state.openbao.as_ref(),
            Some(cloud),
            Telemetry::default(),
        )
        .await,
    );
    let app = http::installed_with_provider(
        state,
        ReleaseDecisions {
            application_shell: Release::Enabled(ApplicationShell),
            weather: Release::Enabled(Weather),
            tasks: Release::Enabled(HouseholdTasks),
            decorations: Release::Enabled(CalendarDecorations),
            sleep: Release::Enabled(SleepMode),
            remote: Release::Enabled(ourpanel::application::release::RemoteAccess),
        },
        Telemetry::default(),
        provider.clone(),
        Some(weather.clone()),
    )
    .await;
    let listeners = Listeners::bind(settings()).await.unwrap();
    println!(
        "https://localhost:{port} {}",
        home.join("root.pem").display()
    );
    listeners.announce();
    tokio::select! {
        ()=provider.supervise()=>unreachable!(),
        ()=weather.supervise()=>unreachable!(),
        result=upstream=>panic!("fake provider stopped: {result:?}"),
        result=listeners.serve(app,Telemetry::default(),server::shutdown_signal().unwrap(),Duration::from_secs(3))=>result.unwrap(),
    }
}
