use axum::{
    Router,
    http::{HeaderMap, Method, StatusCode, header},
    routing::any,
};
use axum_server::tls_rustls::RustlsConfig;
use fake::Fake;
use jiff::{civil::date, tz::TimeZone};
use ourpanel::{
    adapters::{
        caldav::{Credentials, ICloud},
        outbound::{Connection, Error, Failure, Policy},
    },
    calendar::Window,
    telemetry::Telemetry,
};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::{
    net::{SocketAddr, TcpListener},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

// Never delegate to system DNS, even for an unexpected hostname.
struct Loopback(SocketAddr);
impl Resolve for Loopback {
    fn resolve(&self, _: Name) -> Resolving {
        let addresses: Addrs = Box::new(std::iter::once(self.0));
        Box::pin(async move { Ok(addresses) })
    }
}

async fn with_server(app: Router, exercise: impl AsyncFnOnce(ICloud, Credentials)) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let tls = rcgen::generate_simple_self_signed(vec![
        "caldav.icloud.com".into(),
        "p01-caldav.icloud.com".into(),
    ])
    .unwrap();
    let builder = reqwest::Client::builder()
        .no_proxy()
        .dns_resolver(Arc::new(Loopback(listener.local_addr().unwrap())))
        .tls_certs_only([reqwest::Certificate::from_der(tls.cert.der()).unwrap()]);
    let config = RustlsConfig::from_der(
        vec![tls.cert.der().to_vec()],
        tls.signing_key.serialize_der(),
    )
    .await
    .unwrap();
    let server = axum_server::from_tcp_rustls(listener, config)
        .unwrap()
        .serve(app.into_make_service());
    let policy = Policy {
        initial_delay: Duration::from_millis(1),
        jitter: 0.0,
        ..Policy::default()
    };
    let connection = Connection::new(policy, Telemetry::default()).unwrap();
    let provider = ICloud::new(connection, builder).unwrap();
    let login = Credentials::new(12_usize.fake(), 24_usize.fake()).unwrap();
    tokio::select! {
        result = server => panic!("unexpected fake server exit: {result:?}"),
        () = exercise(provider,login) => (),
    }
}

fn multistatus(href: &str, properties: &str) -> (StatusCode, String) {
    (
        StatusCode::MULTI_STATUS,
        format!(
            r#"<multistatus xmlns="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><response><href>{href}</href><propstat><prop>{properties}</prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#
        ),
    )
}

#[tokio::test]
async fn discovery_follows_validated_hrefs_to_the_calendar_host() {
    let app = Router::new()
        .route("/",any(|method: Method, headers: HeaderMap, body: String|async move {
            assert_eq!(method.as_str(),"PROPFIND");
            assert_eq!(headers["depth"],"0");
            assert!(headers.contains_key(header::AUTHORIZATION));
            assert!(body.contains("current-user-principal"));
            multistatus("/","<current-user-principal><href>/principal/</href></current-user-principal>")
        }))
        .route("/principal/",any(|body: String|async move {
            assert!(body.contains("calendar-home-set"));
            multistatus("/principal/","<c:calendar-home-set><href>https://p01-caldav.icloud.com/home/</href></c:calendar-home-set>")
        }))
        .route("/home/",any(|headers: HeaderMap|async move {
            assert_eq!(headers[header::HOST],"p01-caldav.icloud.com");
            assert_eq!(headers["depth"],"1");
            multistatus("events/","<resourcetype><c:calendar/></resourcetype><displayname>Activities</displayname>")
        }));

    with_server(app, async |client, login| {
        let calendars = client.discover(&login).await.unwrap();
        let choices = calendars
            .iter()
            .map(|c| (c.name.as_str(), c.reference()))
            .collect::<Vec<_>>();

        assert_eq!(
            choices,
            [("Activities", "https://p01-caldav.icloud.com/home/events/")]
        );
    })
    .await;
}

#[tokio::test]
async fn each_report_reflects_updates_and_deletion_in_the_requested_window() {
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Router::new().route("/events/",any(move |method: Method, headers: HeaderMap, body: String| async move {
        assert_eq!(method.as_str(),"REPORT");
        assert_eq!(headers["depth"],"1");
        assert!(body.contains("start=\"20260301T000000Z\" end=\"20260302T000000Z\""));
        let title = match calls.fetch_add(1,Ordering::Relaxed) {
            0 => "Before", 1 => "After", _ => return (StatusCode::MULTI_STATUS, "<multistatus xmlns=\"DAV:\"/>".to_owned()),
        };
        multistatus("/events/1.ics",&format!("<c:calendar-data>BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20260301\nSUMMARY:{title}\nEND:VEVENT\nEND:VCALENDAR</c:calendar-data>"))
    }));
    let window = Window::new(date(2026, 3, 1)..date(2026, 3, 2), &TimeZone::UTC).unwrap();

    with_server(app, async |client, login| {
        let mut titles = Vec::new();
        for _ in 0..3 {
            let result = client
                .read(&login, "https://caldav.icloud.com/events/", &window)
                .await
                .unwrap();
            assert!(!result.incomplete);
            titles.push(
                result
                    .calendars
                    .iter()
                    .flat_map(|data| ourpanel::adapters::ical::normalize(data, &window).events)
                    .map(|e| e.title)
                    .collect::<Vec<_>>(),
            );
        }

        assert_eq!(titles, [vec!["Before"], vec!["After"], vec![]]);
    })
    .await;
}

#[tokio::test]
async fn authentication_is_terminal_and_outages_have_a_single_retry_budget() {
    for (status, expected, attempts) in [
        (StatusCode::UNAUTHORIZED, Failure::Authentication, 1),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Failure::Http {
                status: StatusCode::SERVICE_UNAVAILABLE,
                retry_after: None,
            },
            3,
        ),
        (StatusCode::MULTI_STATUS, Failure::MalformedResponse, 1),
    ] {
        let calls = Arc::new(AtomicUsize::new(0));
        let requests = calls.clone();
        let app = Router::new().fallback(move || async move {
            requests.fetch_add(1, Ordering::Relaxed);
            status
        });

        with_server(app, async |client, login| {
            let error = client.discover(&login).await.err();

            assert_eq!(
                (error, calls.load(Ordering::Relaxed)),
                (Some(Error::Upstream(expected)), attempts)
            );
        })
        .await;
    }
}

#[tokio::test]
async fn neither_redirects_nor_untrusted_discovery_can_replay_credentials() {
    for redirect in [true, false] {
        let calls = Arc::new(AtomicUsize::new(0));
        let requests = calls.clone();
        let app = Router::new().fallback(move || async move {
            requests.fetch_add(1,Ordering::Relaxed);
            if redirect {
                (StatusCode::TEMPORARY_REDIRECT, [(header::LOCATION,"/elsewhere")],String::new())
            } else {
                let (status,body) = multistatus("/","<current-user-principal><href>https://example.test/</href></current-user-principal>");
                (status,[(header::CONTENT_TYPE,"application/xml")],body)
            }
        });
        let expected = if redirect {
            Failure::Http {
                status: StatusCode::TEMPORARY_REDIRECT,
                retry_after: None,
            }
        } else {
            Failure::Configuration
        };

        with_server(app, async |client, login| {
            let error = client.discover(&login).await.err();

            assert_eq!(
                (error, calls.load(Ordering::Relaxed)),
                (Some(Error::Upstream(expected)), 1)
            );
        })
        .await;
    }
}
