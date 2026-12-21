use std::{
    fs,
    net::SocketAddr,
    path::Path,
    process::Stdio,
    sync::Arc,
    time::{Duration, SystemTime},
};

use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use rustls::{ClientConfig, RootCertStore, pki_types::CertificateDer};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    process::{Child, Command},
    time::timeout,
};
use tokio_rustls::{TlsConnector, client::TlsStream};

const DEADLINE: Duration = Duration::from_secs(10);

struct Installation(tempfile::TempDir);

impl Installation {
    fn new(config: &str) -> Self {
        let binary = Path::new(env!("CARGO_BIN_EXE_ourpanel"));
        let dir = tempfile::tempdir_in(binary.parent().unwrap()).unwrap();
        fs::hard_link(binary, dir.path().join("ourpanel")).unwrap();
        fs::write(dir.path().join("bootstrap.toml"), config).unwrap();
        Self(dir)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(self.0.path().join("ourpanel"));
        command
            .env_remove("OURPANEL_LISTEN")
            .env("OTEL_SDK_DISABLED", "true")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    async fn start_pair(&self) -> (Child, SocketAddr, SocketAddr) {
        let mut child = self.command().spawn().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut addresses = Vec::new();
        for role in ["LAN", "remote"] {
            let line = timeout(DEADLINE, lines.next_line())
                .await
                .unwrap()
                .unwrap()
                .expect("listener did not start");
            assert!(line.starts_with(&format!("OurPanel {role} listening on ")));
            addresses.push(line.split_once("://").unwrap().1.parse().unwrap());
        }
        (child, addresses[0], addresses[1])
    }
}

#[tokio::test]
async fn conflicting_environment_override_does_not_bind_or_print_the_value() {
    let install = Installation::new("[lan]\nlisten='127.0.0.1:0'\ntransport='http'");

    let exit = timeout(
        DEADLINE,
        install
            .command()
            .env("OURPANEL_LISTEN", "private-value")
            .output(),
    )
    .await
    .unwrap()
    .unwrap();

    assert!(!exit.status.success());
    assert!(exit.stdout.is_empty());
    assert_eq!(
        String::from_utf8(exit.stderr).unwrap().trim(),
        "OurPanel: remove OURPANEL_LISTEN when using bootstrap.toml"
    );
}

#[tokio::test]
async fn invalid_configuration_reports_the_category_without_the_source() {
    let install = Installation::new(
        "[lan]\nlisten='127.0.0.1:0'\ntransport='http'\nbootstrap_origins=['http://hidden.test/private']",
    );

    let exit = timeout(DEADLINE, install.command().output())
        .await
        .unwrap()
        .unwrap();

    assert!(!exit.status.success());
    assert_eq!(
        String::from_utf8(exit.stderr).unwrap().trim(),
        "OurPanel: invalid bootstrap.toml (InvalidOrigin)"
    );
}

#[tokio::test]
async fn invalid_remote_tls_fails_before_announcing_either_listener() {
    let install = Installation::new(NATIVE);

    let exit = timeout(DEADLINE, install.command().output())
        .await
        .unwrap()
        .unwrap();

    assert!(!exit.status.success());
    assert!(exit.stdout.is_empty());
    assert_eq!(
        String::from_utf8(exit.stderr).unwrap().trim(),
        "OurPanel: listener startup failed (Certificate(Remote, Read(Certificate, NotFound)))"
    );
}

#[tokio::test]
async fn remote_exposes_only_liveness_even_with_the_lan_shell_enabled() {
    let install = Installation::new(
        r#"
        [lan]
        listen='127.0.0.1:0'
        transport='http'
        [remote]
        listen='127.0.0.1:0'
        transport='trusted_proxy'
        trusted_proxies=['127.0.0.1']
        bootstrap_origins=['https://remote.test']
    "#,
    );
    let (mut child, lan, remote) = install.start_pair().await;
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(DEADLINE)
        .build()
        .unwrap();
    let proxy = |path: &str| {
        client
            .get(format!("http://{remote}{path}"))
            .header("x-forwarded-proto", "https")
            .header("x-forwarded-host", "remote.test")
    };

    let local = client
        .get(format!("http://{lan}/"))
        .send()
        .await
        .unwrap()
        .status();
    let direct = client
        .get(format!("http://{remote}/health"))
        .send()
        .await
        .unwrap()
        .status();
    let mut proxied = Vec::new();
    for path in [
        "/health",
        "/",
        "/settings",
        "/whiteboard",
        "/assets/app.js",
        "/calendar/samples",
    ] {
        proxied.push(proxy(path).send().await.unwrap().status().as_u16());
    }
    child.kill().await.unwrap();

    assert_eq!(
        (local.as_u16(), direct.as_u16(), proxied),
        (200, 403, vec![200, 503, 503, 503, 503, 503])
    );
}

const NATIVE: &str = r#"
    [lan]
    listen='127.0.0.1:0'
    transport='http'
    [remote]
    listen='127.0.0.1:0'
    transport='https'
    certificate='chain.pem'
    private_key='private.pem'
    trusted_ca='root.pem'
    bootstrap_origins=['https://remote.test']
    [tls]
    reload_interval='1s'
"#;

fn authority(path: &Path) -> (Issuer<'static, KeyPair>, TlsConnector) {
    let mut params = CertificateParams::default();
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
    let key = KeyPair::generate().unwrap();
    let root = params.self_signed(&key).unwrap();
    fs::write(path.join("root.pem"), root.pem()).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(root.der().clone()).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let client = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    (
        Issuer::new(params, key),
        TlsConnector::from(Arc::new(client)),
    )
}

fn issue(
    dir: &Path,
    issuer: &Issuer<'_, KeyPair>,
    name: &str,
    until: SystemTime,
) -> CertificateDer<'static> {
    let mut params = CertificateParams::new(vec![name.into()]).unwrap();
    params.not_after = until.into();
    let key = KeyPair::generate().unwrap();
    let cert = params.signed_by(&key, issuer).unwrap();
    fs::write(dir.join("new-key"), key.serialize_pem()).unwrap();
    fs::write(dir.join("new-chain"), cert.pem()).unwrap();
    fs::rename(dir.join("new-key"), dir.join("private.pem")).unwrap();
    fs::rename(dir.join("new-chain"), dir.join("chain.pem")).unwrap();
    cert.der().clone()
}

#[tokio::test]
async fn untrusted_expired_wrong_name_and_mismatched_credentials_fail_closed() {
    for case in [
        "untrusted",
        "expired",
        "wrong-name",
        "mismatch",
        "empty-roots",
    ] {
        let install = Installation::new(NATIVE);
        let dir = install.0.path();
        let (issuer, _) = authority(dir);
        let name = if case == "wrong-name" {
            "other.test"
        } else {
            "remote.test"
        };
        let until = if case == "expired" {
            SystemTime::now() - DEADLINE
        } else {
            SystemTime::now() + Duration::from_hours(1)
        };
        issue(dir, &issuer, name, until);
        match case {
            "untrusted" => {
                authority(dir);
            }
            "mismatch" => fs::write(
                dir.join("private.pem"),
                KeyPair::generate().unwrap().serialize_pem(),
            )
            .unwrap(),
            "empty-roots" => fs::write(dir.join("root.pem"), []).unwrap(),
            _ => {}
        }

        let exit = timeout(DEADLINE, install.command().output())
            .await
            .unwrap()
            .unwrap();

        assert!(!exit.status.success(), "{case}");
        assert!(
            String::from_utf8(exit.stderr)
                .unwrap()
                .contains("Certificate(Remote,"),
            "{case}"
        );
    }
}

async fn connect(client: &TlsConnector, address: SocketAddr) -> TlsStream<TcpStream> {
    client
        .connect(
            "remote.test".try_into().unwrap(),
            TcpStream::connect(address).await.unwrap(),
        )
        .await
        .unwrap()
}

async fn health(stream: &mut TlsStream<TcpStream>) {
    stream
        .write_all(b"GET /health HTTP/1.1\r\nHost: remote.test\r\n\r\n")
        .await
        .unwrap();
    stream.flush().await.unwrap();
    let mut response = Vec::new();
    while !response.ends_with(b"ok\n") {
        assert!(response.len() < 4096);
        response.push(stream.read_u8().await.unwrap());
    }
    assert!(response.starts_with(b"HTTP/1.1 200"));
}

#[tokio::test]
async fn bad_renewal_preserves_valid_tls_then_atomic_replacement_updates_only_new_connections() {
    let install = Installation::new(NATIVE);
    let dir = install.0.path();
    let (issuer, client) = authority(dir);
    let until = SystemTime::now() + Duration::from_hours(24 * 60);
    let initial = issue(dir, &issuer, "remote.test", until);
    let (mut child, _, remote) = install.start_pair().await;
    let mut events = BufReader::new(child.stderr.take().unwrap()).lines();

    timeout(DEADLINE, async {
        let mut live = connect(&client, remote).await;
        health(&mut live).await;
        fs::write(dir.join("private.pem"), b"invalid replacement").unwrap();
        let rejected = events.next_line().await.unwrap().unwrap();
        let old = connect(&client, remote).await;
        let replacement = issue(dir, &issuer, "remote.test", until);
        let renewed = events.next_line().await.unwrap().unwrap();
        let new = connect(&client, remote).await;
        health(&mut live).await;

        assert!(rejected.contains("Rejected"));
        assert!(renewed.contains("Renewed"));
        assert_eq!(old.get_ref().1.peer_certificates().unwrap()[0], initial);
        assert_eq!(new.get_ref().1.peer_certificates().unwrap()[0], replacement);
    })
    .await
    .unwrap();
    child.kill().await.unwrap();
}

#[tokio::test]
async fn expired_listener_refuses_new_handshakes_until_a_valid_replacement_arrives() {
    let install = Installation::new(NATIVE);
    let dir = install.0.path();
    let (issuer, client) = authority(dir);
    issue(
        dir,
        &issuer,
        "remote.test",
        SystemTime::now() + Duration::from_secs(6),
    );
    let (mut child, _, remote) = install.start_pair().await;
    let mut events = BufReader::new(child.stderr.take().unwrap()).lines();

    timeout(Duration::from_secs(15), async {
        let mut live = connect(&client, remote).await;
        let first = events.next_line().await.unwrap().unwrap();
        while !events
            .next_line()
            .await
            .unwrap()
            .unwrap()
            .contains("Expired")
        {}
        let handshake = client
            .connect(
                "remote.test".try_into().unwrap(),
                TcpStream::connect(remote).await.unwrap(),
            )
            .await;
        health(&mut live).await;
        issue(
            dir,
            &issuer,
            "remote.test",
            SystemTime::now() + Duration::from_hours(48),
        );
        while !events
            .next_line()
            .await
            .unwrap()
            .unwrap()
            .contains("Renewed")
        {}
        health(&mut connect(&client, remote).await).await;
        let Err(error) = handshake else {
            panic!("an expired listener accepted a new connection");
        };
        let tls_error = error
            .get_ref()
            .and_then(|e| e.downcast_ref::<rustls::Error>());

        assert!(first.contains("Critical"));
        assert!(
            matches!(tls_error, Some(rustls::Error::AlertReceived(_))),
            "expected a server alert, got {tls_error:?}"
        );
    })
    .await
    .unwrap();
    child.kill().await.unwrap();
}

#[tokio::test]
async fn idle_tls_connection_is_closed_at_the_handshake_deadline() {
    let install = Installation::new(NATIVE);
    let dir = install.0.path();
    let (issuer, _) = authority(dir);
    issue(
        dir,
        &issuer,
        "remote.test",
        SystemTime::now() + Duration::from_hours(1),
    );
    let (mut child, _, remote) = install.start_pair().await;
    let mut stalled = TcpStream::connect(remote).await.unwrap();

    let closed = timeout(DEADLINE, stalled.read(&mut [0u8; 1]))
        .await
        .unwrap()
        .unwrap();
    child.kill().await.unwrap();

    assert_eq!(closed, 0);
}

#[cfg(unix)]
#[tokio::test]
async fn stalled_handshake_does_not_block_lan_or_dual_listener_shutdown() {
    let install = Installation::new(NATIVE);
    let dir = install.0.path();
    let (issuer, _) = authority(dir);
    issue(
        dir,
        &issuer,
        "remote.test",
        SystemTime::now() + Duration::from_hours(1),
    );
    let (mut child, lan, remote) = install.start_pair().await;
    let _pending = TcpStream::connect(remote).await.unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(DEADLINE)
        .build()
        .unwrap();

    let health = client
        .get(format!("http://{lan}/health"))
        .send()
        .await
        .unwrap()
        .status();
    let signal = Command::new("kill")
        .args(["-TERM", &child.id().unwrap().to_string()])
        .status()
        .await
        .unwrap();
    let exit = timeout(DEADLINE, child.wait()).await.unwrap().unwrap();

    assert_eq!(
        (health.as_u16(), signal.success(), exit.success()),
        (200, true, true)
    );
}
