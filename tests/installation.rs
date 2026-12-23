use ourpanel::adapters::{
    bootstrap,
    installation::{self, Phase},
    sqlite::SCHEMA,
};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    time::Duration,
};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, BufReader};

const CONFIG: &str = r#"
[storage]
database="household.sqlite"
[lan]
listen="127.0.0.1:0"
transport="https"
bootstrap_origins=["https://panel.test"]
certificate="leaf.pem"
private_key="leaf.key"
trusted_ca="local.pem"
"#;
fn home(config: &str) -> TempDir {
    let binary = Path::new(env!("CARGO_BIN_EXE_ourpanel"));
    let dir = tempfile::tempdir_in(binary.parent().unwrap()).unwrap();
    fs::hard_link(binary, dir.path().join("ourpanel")).unwrap();
    fs::write(dir.path().join("bootstrap.toml"), config).unwrap();
    dir
}
fn command(home: &Path) -> Command {
    let mut cmd = Command::new(home.join("ourpanel"));
    cmd.current_dir(home)
        .env_remove("OURPANEL_LISTEN")
        .env("OTEL_SDK_DISABLED", "true");
    cmd
}
fn init(home: &Path) -> Output {
    command(home)
        .args(["init", "--local-ca", "operator.key"])
        .output()
        .unwrap()
}

#[tokio::test]
async fn only_init_creates_a_claimable_installation_and_does_not_replace_it() {
    let dir = home(CONFIG);
    let path = dir.path();
    let first = init(path);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let key = fs::read(path.join("throttle.key")).unwrap();

    let repeat = init(path);
    let state = installation::open(&bootstrap::parse(CONFIG, path).unwrap())
        .await
        .unwrap();
    let ca = state.local_ca.unwrap();
    let unchanged = fs::read(path.join("throttle.key")).unwrap() == key;

    assert!(!repeat.status.success());
    assert!(unchanged);
    assert_eq!(state.phase, Phase::Awaiting);
    assert!(
        String::from_utf8(first.stdout)
            .unwrap()
            .contains(&ca.fingerprint)
    );
}

#[test]
fn missing_storage_does_not_silently_initialize_or_start_the_preview() {
    let dir = home(CONFIG);

    let output = command(dir.path()).output().unwrap();

    assert_eq!(
        (
            output.status.success(),
            dir.path().join("household.sqlite").exists()
        ),
        (false, false)
    );
}

#[tokio::test]
async fn an_existing_database_without_a_claim_marker_is_not_a_new_installation() {
    let dir = home(CONFIG);
    let path = dir.path();
    let db = SCHEMA.create(&path.join("household.sqlite")).await.unwrap();
    db.shutdown(Duration::from_secs(2)).await.unwrap();
    ourpanel::adapters::passwords::ThrottleKey::create(&path.join("throttle.key")).unwrap();

    let result = installation::open(&bootstrap::parse(CONFIG, path).unwrap()).await;

    assert!(matches!(result, Err(installation::Error::NotProvisioned)));
}

#[test]
fn direct_http_is_not_an_installed_application_transport() {
    let dir = home(
        "[storage]\ndatabase='household.sqlite'\n[lan]\nlisten='127.0.0.1:0'\ntransport='http'\n",
    );

    let output = command(dir.path()).arg("init").output().unwrap();

    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim(),
        "OurPanel: installation failed (RequiresHttps)"
    );
}

#[test]
fn key_recovery_requires_a_missing_key_and_preserves_the_database() {
    let dir = home(CONFIG);
    let path = dir.path();
    assert!(init(path).status.success());
    let original = fs::read(path.join("throttle.key")).unwrap();
    let replace = || {
        command(path)
            .arg("replace-missing-throttle-key")
            .output()
            .unwrap()
    };

    let refused = replace();
    fs::remove_file(path.join("throttle.key")).unwrap();
    let recovered = replace();
    let changed = fs::read(path.join("throttle.key")).unwrap() != original;

    assert_eq!(
        (
            refused.status.success(),
            recovered.status.success(),
            changed
        ),
        (false, true, true)
    );
}

#[test]
fn initial_and_renewed_certificates_identify_the_issuing_authority_for_strict_clients() {
    use x509_parser::{extensions::ParsedExtension, pem::parse_x509_pem, prelude::*};
    let dir = home(CONFIG);
    let path = dir.path();
    assert!(init(path).status.success());
    let read_leaf = || fs::read(path.join("leaf.pem")).unwrap();
    let initial = read_leaf();

    let renewal = command(path)
        .args(["renew-cert", "--local-ca", "operator.key"])
        .output()
        .unwrap();
    let renewed = read_leaf();

    assert!(renewal.status.success());
    for bytes in [initial, renewed] {
        let (_, pem) = parse_x509_pem(&bytes).unwrap();
        let (_, cert) = X509Certificate::from_der(&pem.contents).unwrap();
        assert!(cert.extensions().iter().any(|ext| matches!(ext.parsed_extension(), ParsedExtension::AuthorityKeyIdentifier(id) if id.key_identifier.is_some())));
    }
}

#[tokio::test]
async fn renewed_leaf_is_accepted_without_the_signing_key_available_to_the_service() {
    let dir = home(CONFIG);
    let path = dir.path();
    assert!(init(path).status.success());
    let leaf = fs::read(path.join("leaf.pem")).unwrap();
    let renew = |file: &str| {
        command(path)
            .args(["renew-cert", "--local-ca", file])
            .output()
            .unwrap()
    };

    let wrong = renew("leaf.key");
    let preserved = fs::read(path.join("leaf.pem")).unwrap() == leaf;
    let renewed = renew("operator.key");
    assert!(
        renewed.status.success(),
        "{}",
        String::from_utf8_lossy(&renewed.stderr)
    );
    let changed = fs::read(path.join("leaf.pem")).unwrap() != leaf;
    fs::remove_file(path.join("operator.key")).unwrap();
    let mut server = tokio::process::Command::from(command(path))
        .kill_on_drop(true)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(server.stdout.take().unwrap()).lines();
    let announcement = tokio::time::timeout(Duration::from_secs(10), lines.next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    server.kill().await.unwrap();

    assert_eq!(
        (wrong.status.success(), preserved, changed),
        (false, true, true)
    );
    assert!(announcement.starts_with("OurPanel LAN listening on https://"));
}
