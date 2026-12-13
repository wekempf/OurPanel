//! Executable boundary tests use child-local environment, never global mutation.
use std::{ffi::OsStr, process::Output, time::Duration};

use tokio::{net::TcpListener, process::Command, time::timeout};

async fn run(address: impl AsRef<OsStr>) -> Output {
    timeout(
        Duration::from_secs(5),
        Command::new(env!("CARGO_BIN_EXE_ourpanel"))
            .env("OURPANEL_LISTEN", address)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .expect("invalid startup did not exit within the test deadline")
    .unwrap()
}

#[tokio::test]
async fn invalid_configuration_exits_unsuccessfully_without_echoing_input() {
    for address in ["", "not-an-address"] {
        let output = run(address).await;
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("OURPANEL_LISTEN must be an IP address and port"));
        assert!(!stderr.contains("not-an-address"));
    }
}

#[tokio::test]
async fn occupied_port_exits_unsuccessfully() {
    let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = occupied.local_addr().unwrap().to_string();
    let output = run(&address).await;
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(&format!(
        "could not bind the HTTP listener ({})",
        std::io::ErrorKind::AddrInUse
    )));
    assert!(!stderr.contains(&address));
}

/// Unix process integration requires the system `kill` command.
#[cfg(unix)]
#[tokio::test]
async fn termination_signals_exit_successfully_after_startup() {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};

    for signal in ["-TERM", "-INT"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ourpanel"))
            .env("OURPANEL_LISTEN", "127.0.0.1:0")
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        timeout(Duration::from_secs(5), async {
            let line = BufReader::new(stdout)
                .lines()
                .next_line()
                .await
                .unwrap()
                .unwrap();
            assert!(line.starts_with("OurPanel listening on http://127.0.0.1:"));
            let status = Command::new("kill")
                .args([signal, &child.id().unwrap().to_string()])
                .kill_on_drop(true)
                .status()
                .await
                .unwrap();
            assert!(status.success());
            assert!(child.wait().await.unwrap().success());
        })
        .await
        .expect("startup/shutdown did not complete within the test deadline");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn non_unicode_configuration_exits_unsuccessfully() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let output = run(OsString::from_vec(vec![0xff])).await;
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("OURPANEL_LISTEN must be an IP address and port")
    );
}
