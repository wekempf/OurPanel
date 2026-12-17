use std::{ffi::OsStr, process::Output, time::Duration};

mod support;
use fake::{Fake, Faker};
use support::assert_all;
use test_that::prelude::*;
use tokio::{net::TcpListener, process::Command, time::timeout};

const DEADLINE: Duration = Duration::from_secs(5);

async fn run(address: impl AsRef<OsStr>) -> Output {
    timeout(
        DEADLINE,
        Command::new(env!("CARGO_BIN_EXE_ourpanel"))
            .env("OTEL_SDK_DISABLED", "true")
            .env("OURPANEL_LISTEN", address)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .expect("invalid startup did not exit within the test deadline")
    .unwrap()
}

#[tokio::test]
async fn empty_configuration_fails_instead_of_using_the_default() {
    let empty = "";

    let output = run(empty).await;

    assert_invalid_address(output);
}

#[tokio::test]
async fn invalid_configuration_exits_unsuccessfully_without_echoing_input() {
    let invalid = format!("invalid-{}", Faker.fake::<u64>());

    let output = run(&invalid).await;
    let diagnostic = String::from_utf8(output.stderr).unwrap();

    assert_all(
        "invalid input is rejected without disclosure",
        [
            verify_that!(output.status.success(), eq(false)),
            verify_that!(output.stdout.len(), eq(0)),
            verify_that!(
                diagnostic.contains("OURPANEL_LISTEN must be an IP address and port"),
                eq(true)
            ),
            verify_that!(diagnostic.contains(&invalid), eq(false)),
        ],
    );
}

#[tokio::test]
async fn occupied_port_reports_error_kind_without_echoing_address() {
    let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = occupied.local_addr().unwrap().to_string();
    let expected = format!(
        "could not bind the HTTP listener ({})",
        std::io::ErrorKind::AddrInUse
    );

    let output = run(&address).await;
    let diagnostic = String::from_utf8(output.stderr).unwrap();

    assert_all(
        "a bind failure reports only its error kind",
        [
            verify_that!(output.status.success(), eq(false)),
            verify_that!(output.stdout.len(), eq(0)),
            verify_that!(diagnostic.contains(&expected), eq(true)).failure_message(expected),
            verify_that!(diagnostic.contains(&address), eq(false)),
        ],
    );
}

#[cfg(unix)]
#[tokio::test]
async fn termination_signals_exit_successfully_after_startup() {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};

    for signal in ["-TERM", "-INT"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ourpanel"))
            .env("OTEL_SDK_DISABLED", "true")
            .env("OURPANEL_LISTEN", "127.0.0.1:0")
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let pid = child.id().unwrap().to_string();
        let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        let ready = timeout(DEADLINE, stdout.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();

        let sent = timeout(DEADLINE, Command::new("kill").args([signal, &pid]).status())
            .await
            .unwrap()
            .unwrap();
        let exit = timeout(DEADLINE, child.wait()).await.unwrap().unwrap();

        assert_all(
            signal,
            [
                verify_that!(
                    ready,
                    starts_with("OurPanel listening on http://127.0.0.1:")
                ),
                verify_that!(sent.success(), eq(true)).failure_message("signal delivery"),
                verify_that!(exit.success(), eq(true))
                    .with_failure_message(|| format!("exit: {exit}")),
            ],
        );
    }
}

#[cfg(unix)]
#[tokio::test]
async fn non_unicode_configuration_exits_unsuccessfully() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let invalid = OsString::from_vec(vec![0xff]);

    let output = run(invalid).await;

    assert_invalid_address(output);
}

#[track_caller]
fn assert_invalid_address(output: Output) {
    let diagnostic = String::from_utf8(output.stderr).unwrap();
    assert_all(
        "invalid listen address stops startup",
        [
            verify_that!(output.status.success(), eq(false)),
            verify_that!(output.stdout.len(), eq(0)),
            verify_that!(
                diagnostic.contains("OURPANEL_LISTEN must be an IP address and port"),
                eq(true)
            ),
        ],
    );
}
