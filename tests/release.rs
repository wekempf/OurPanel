use std::{fs, path::Path, process::Stdio, time::Duration};

mod support;
use fake::{Fake, Faker};
use support::assert_all;
use test_that::prelude::*;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    time::timeout,
};

const DEADLINE: Duration = Duration::from_secs(5);

struct Installation {
    directory: tempfile::TempDir,
}

impl Installation {
    fn new() -> Self {
        let binary = Path::new(env!("CARGO_BIN_EXE_ourpanel"));
        let directory = tempfile::tempdir_in(binary.parent().unwrap()).unwrap();
        fs::hard_link(binary, directory.path().join("ourpanel")).unwrap();
        Self { directory }
    }

    fn profile(&self) -> std::path::PathBuf {
        self.directory.path().join("toggles.toml")
    }

    fn command(&self) -> Command {
        let mut command = Command::new(self.directory.path().join("ourpanel"));
        command
            .env("OTEL_SDK_DISABLED", "true")
            .env("OURPANEL_LISTEN", "127.0.0.1:0")
            .stdout(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    async fn start(&self) -> (tokio::process::Child, String) {
        let mut child = self.command().spawn().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let ready = timeout(DEADLINE, lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let url = ready
            .strip_prefix("OurPanel listening on ")
            .unwrap()
            .to_owned();
        (child, url)
    }
}

#[tokio::test]
async fn replacing_the_profile_changes_routes_only_on_restart() {
    let install = Installation::new();
    fs::write(
        install.profile(),
        include_str!("../deploy/toggles/safe.toml"),
    )
    .unwrap();
    let (mut original, url) = install.start().await;
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(DEADLINE)
        .build()
        .unwrap();

    fs::write(
        install.profile(),
        include_str!("../deploy/toggles/upcoming.toml"),
    )
    .unwrap();
    let shell = client.get(&url).send().await.unwrap();
    let health = client.get(format!("{url}/health")).send().await.unwrap();
    original.kill().await.unwrap();
    let (mut restarted, url) = install.start().await;
    let updated = client.get(url).send().await.unwrap();
    restarted.kill().await.unwrap();

    assert_all(
        "the new shell profile takes effect only after restart",
        [
            verify_that!(shell.status(), eq(reqwest::StatusCode::NOT_FOUND)),
            verify_that!(health.status(), eq(reqwest::StatusCode::OK)),
            verify_that!(updated.status(), eq(reqwest::StatusCode::OK)),
        ],
    );
}

#[tokio::test]
async fn invalid_profile_fails_before_listening_without_disclosing_the_unknown_key() {
    let install = Installation::new();
    let private = format!("private_{}", Faker.fake::<u64>());
    fs::write(install.profile(), format!("[release]\n{private} = true")).unwrap();

    let exit = timeout(DEADLINE, install.command().output())
        .await
        .unwrap()
        .unwrap();
    let diagnostic = String::from_utf8(exit.stderr).unwrap();

    assert_all(
        "an unknown toggle stops startup without disclosing the key",
        [
            verify_that!(exit.status.success(), eq(false)),
            verify_that!(exit.stdout.len(), eq(0)),
            verify_that!(
                diagnostic.contains("unknown release toggle in toggles.toml"),
                eq(true)
            ),
            verify_that!(diagnostic.contains(&private), eq(false)),
        ],
    );
}

#[cfg(unix)]
#[tokio::test]
async fn broken_profile_link_is_not_treated_as_an_absent_file() {
    let install = Installation::new();
    let missing = format!("missing-{}", Faker.fake::<u64>());
    std::os::unix::fs::symlink(&missing, install.profile()).unwrap();

    let exit = timeout(DEADLINE, install.command().output())
        .await
        .unwrap()
        .unwrap();
    let diagnostic = String::from_utf8(exit.stderr).unwrap();

    assert_all(
        "a broken profile link fails without disclosing its target",
        [
            verify_that!(exit.status.success(), eq(false)),
            verify_that!(diagnostic.contains("cannot read toggles.toml"), eq(true)),
            verify_that!(diagnostic.contains(&missing), eq(false)),
        ],
    );
}
