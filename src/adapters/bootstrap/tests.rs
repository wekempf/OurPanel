use super::origin::Boundary;
use super::*;
use axum::http::{HeaderMap, HeaderValue, Uri};
use fake::{Fake, Faker};

#[test]
fn documented_examples_are_valid_bootstrap_files() {
    let examples = [
        include_str!("../../../deploy/bootstrap/standalone.toml"),
        include_str!("../../../deploy/bootstrap/container.toml"),
    ];

    let configurations =
        examples.map(|text| parse(text, Path::new("/app")).map(|file| file.remote.is_some()));

    assert_eq!(configurations, [Ok(false), Ok(true)]);
}

#[test]
fn weather_rejects_non_finite_and_out_of_range_coordinates() {
    for (latitude, longitude) in [
        ("nan", "0.0"),
        ("0.0", "inf"),
        ("90.1", "0.0"),
        ("0.0", "-180.1"),
    ] {
        let text = format!(
            "[lan]\nlisten='127.0.0.1:0'\ntransport='http'\n[weather]\nlatitude={latitude}\nlongitude={longitude}\nunits='metric'"
        );

        let parsed = parse(&text, Path::new("."));

        assert!(matches!(parsed, Err(Error::InvalidWeather)));
    }
}

#[test]
fn omitted_remote_and_tls_settings_do_not_expose_another_listener() {
    let text = "[lan]\nlisten='127.0.0.1:0'\ntransport='http'";

    let settings = parse(text, Path::new(".")).unwrap();

    assert_eq!(
        (
            settings.remote.is_none(),
            settings.tls.interval,
            settings.tls.warning
        ),
        (true, Duration::from_mins(5), Duration::from_hours(720))
    );
}

#[test]
fn paths_are_relative_to_the_executable_unless_absolute() {
    let text = r#"
        [storage]
        database = 'state/panel.db'
        backups = '/backup'
        [setup]
        code_file = 'setup'
        [lan]
        listen = '0.0.0.0:3443'
        transport = 'https'
        bootstrap_origins = ['https://panel.test']
        certificate = 'tls/chain'
        private_key = 'tls/key'
        trusted_ca = '/trust/ca'
    "#;

    let settings = parse(text, Path::new("/app")).unwrap();

    let storage = settings.storage.unwrap();
    let Transport::Https(tls) = settings.lan.transport else {
        panic!("expected native TLS")
    };
    assert_eq!(
        [
            storage.database,
            storage.backups.unwrap(),
            settings.setup_code_file.unwrap(),
            tls.certificate,
            tls.key,
            tls.ca.unwrap()
        ],
        [
            "/app/state/panel.db",
            "/backup",
            "/app/setup",
            "/app/tls/chain",
            "/app/tls/key",
            "/trust/ca"
        ]
        .map(PathBuf::from)
    );
}

#[test]
fn non_loopback_requires_explicit_browser_origins() {
    for address in ["0.0.0.0:3000", "[::]:3000", "192.0.2.1:3000"] {
        let text = format!("[lan]\nlisten='{address}'\ntransport='http'");

        let result = parse(&text, Path::new("."));

        assert_eq!(result.err(), Some(Error::MissingOrigins), "{address}");
    }
}

#[test]
fn remote_cannot_be_configured_for_plain_http_even_on_loopback() {
    let text = "[lan]\nlisten='127.0.0.1:0'\ntransport='http'\n[remote]\nlisten='127.0.0.1:0'\ntransport='http'";

    let result = parse(text, Path::new("."));

    assert_eq!(result.err(), Some(Error::InsecureRemote));
}

#[test]
fn reject_unrecognized_or_misplaced_transport_fields() {
    for field in [
        "trusted_proxies=['127.0.0.1']",
        "private_key='secret'",
        "bootstrap_origin='https://panel.test'",
    ] {
        let text = format!("[lan]\nlisten='127.0.0.1:0'\ntransport='http'\n{field}");

        let result = parse(&text, Path::new("."));

        assert!(matches!(result, Err(Error::InvalidToml { .. })), "{field}");
    }
}

#[test]
fn proxy_requires_an_explicit_network_or_peer() {
    for addresses in [
        "[]",
        "['0.0.0.0/0']",
        "['::/0']",
        "['192.0.2.5/24']",
        "['proxy.test']",
    ] {
        let text = format!(
            "[lan]\nlisten='127.0.0.1:0'\ntransport='trusted_proxy'\ntrusted_proxies={addresses}"
        );

        let result = parse(&text, Path::new("."));

        assert_eq!(result.err(), Some(Error::InvalidProxy), "{addresses}");
    }
}

#[test]
fn tls_settings_accept_bounded_operator_durations() {
    let text = "[lan]\nlisten='127.0.0.1:0'\ntransport='http'\n[tls]\nreload_interval='1s'\nexpiration_warning='365d'";

    let settings = parse(text, Path::new(".")).unwrap();

    assert_eq!(
        (settings.tls.interval, settings.tls.warning),
        (Duration::from_secs(1), Duration::from_hours(8760))
    );
}

#[test]
fn reject_zero_excessive_overflowing_or_ambiguous_intervals() {
    for text in [
        "0m",
        "25h",
        "18446744073709551615d",
        "1.5s",
        "5",
        "1m5s",
        "",
        "é",
    ] {
        let result = duration(text, Duration::from_hours(24));

        assert_eq!(result, Err(Error::InvalidDuration), "{text}");
    }
}

#[test]
fn reject_non_origin_urls_and_noncanonical_ip_spellings() {
    for value in [
        "http://panel.test",
        "https://name@panel.test",
        "https://panel.test/path",
        "https://panel.test?x",
        "https://panel.test#fragment",
        "https://127.1",
        "https://panel.test:0",
        "https://panel.test:65536",
        "https://*.test",
        "https://a,b",
        "https://panel.test:abc",
    ] {
        let result = Origin::parse(value, "https");

        assert_eq!(result, None, "{value}");
    }
}

#[test]
fn direct_requests_ignore_forwarding_and_require_matching_port_and_origin() {
    let boundary = Boundary {
        scheme: "http",
        allowed: Origin::local("127.0.0.1:3000".parse().unwrap()),
        proxies: None,
    };
    let peer = IpAddr::from(Faker.fake::<[u8; 4]>());
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-forwarded-host",
        HeaderValue::from_static("localhost:3000"),
    );
    headers.insert("host", HeaderValue::from_static("localhost:3001"));

    let wrong_port = boundary.accepts(peer, &Uri::default(), &headers);
    headers.insert("host", HeaderValue::from_static("localhost:3000"));
    let direct = boundary.accepts(peer, &Uri::default(), &headers);
    headers.insert("origin", HeaderValue::from_static("https://localhost:3000"));
    let wrong_scheme = boundary.accepts(peer, &Uri::default(), &headers);

    assert_eq!((wrong_port, direct, wrong_scheme), (false, true, false));
}

#[test]
fn password_sources_require_one_client_ip_only_behind_a_proxy() {
    let peer = "192.0.2.1".parse().unwrap();
    let mut boundary = Boundary {
        scheme: "https",
        allowed: vec![],
        proxies: Some(vec!["192.0.2.0/24".parse().unwrap()]),
    };
    let mut headers = HeaderMap::new();
    let field = "x-forwarded-for";

    let absent = boundary.password_source(peer, &headers);
    headers.insert(field, HeaderValue::from_static("::ffff:192.0.2.2"));
    let mapped = boundary.password_source(peer, &headers);
    headers.append(field, HeaderValue::from_static("192.0.2.3"));
    let repeated = boundary.password_source(peer, &headers);
    headers.insert(field, HeaderValue::from_static("192.0.2.1, 192.0.2.2"));
    let list = boundary.password_source(peer, &headers);
    boundary.proxies = None;
    let direct = boundary.password_source(peer, &headers);

    assert_eq!(
        [absent, mapped, repeated, list, direct],
        [
            None,
            Some("192.0.2.2".parse().unwrap()),
            None,
            None,
            Some(peer)
        ]
    );
}

#[test]
fn proxy_uses_socket_peer_and_external_authority_not_client_address() {
    let boundary = Boundary {
        scheme: "https",
        allowed: vec![Origin::parse("https://panel.test", "https").unwrap()],
        proxies: Some(vec!["192.0.2.0/24".parse().unwrap()]),
    };
    let headers = HeaderMap::from_iter(
        [
            ("host", "internal:3001"),
            ("x-forwarded-host", "PANEL.test:443"),
            ("x-forwarded-proto", "https"),
            ("x-forwarded-for", "192.0.2.3"),
        ]
        .map(|(name, value)| {
            (
                axum::http::HeaderName::from_static(name),
                HeaderValue::from_static(value),
            )
        }),
    );

    let results = ["192.0.2.1", "::ffff:192.0.2.1", "192.0.3.1"]
        .map(|peer| boundary.accepts(peer.parse().unwrap(), &Uri::default(), &headers));

    assert_eq!(results, [true, true, false]);
}

#[test]
fn ambiguous_forwarding_is_never_accepted() {
    let peer = "127.0.0.1".parse::<IpAddr>().unwrap();
    let boundary = Boundary {
        scheme: "https",
        allowed: vec![Origin::parse("https://panel.test", "https").unwrap()],
        proxies: Some(vec![peer.into()]),
    };
    for (header, value) in [
        ("x-forwarded-host", "panel.test"),
        ("x-forwarded-proto", "https"),
        ("forwarded", "proto=http"),
        ("x-forwarded-port", "80"),
        ("host", "other.test"),
    ] {
        let mut headers = HeaderMap::new();
        headers.insert("host", HeaderValue::from_static("internal"));
        headers.insert("x-forwarded-host", HeaderValue::from_static("panel.test"));
        headers.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        headers.append(header, HeaderValue::from_static(value));

        let accepted = boundary.accepts(peer, &Uri::default(), &headers);

        assert!(!accepted, "{header}");
    }
}
