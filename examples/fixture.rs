//! Shared loopback application for browser acceptance tests and exploration.
use std::{env, error::Error, net::Ipv4Addr, path::Path};

#[path = "fixture/certificates.rs"]
mod certificates;

use axum::{http::HeaderMap, routing::get};

use ourpanel::{
    adapters::http,
    application::release::{ApplicationShell, Release},
    telemetry::Telemetry,
};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    if let Some(command) = args.next() {
        let directory = args.next().ok_or("expected a private output directory")?;
        if command != "--certificates" || args.next().is_some() {
            return Err("expected --certificates DIRECTORY".into());
        }
        return certificates::generate(Path::new(&directory));
    }

    let app = http::with_themes(
        Release::Enabled(ApplicationShell),
        Telemetry::default(),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("acceptance/themes"),
    )
    .await
    .route("/fixture/transport", get(transport));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    println!("OurPanel fixture: http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

// Report only whether the simulator supplied the expected values, not arbitrary headers.
async fn transport(headers: HeaderMap) -> &'static str {
    match (
        headers.get("x-forwarded-proto"),
        headers.get("x-forwarded-host"),
    ) {
        (None, None) if !headers.contains_key("forwarded") => "direct",
        (Some(scheme), Some(host))
            if scheme == "https"
                && Some(host) == headers.get("host")
                && !headers.contains_key("forwarded") =>
        {
            "proxied HTTPS"
        }
        _ => "unexpected forwarding",
    }
}
