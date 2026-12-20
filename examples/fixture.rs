//! Shared loopback application for browser acceptance tests and exploration.
use std::{io, net::Ipv4Addr};

use ourpanel::{
    adapters::http,
    application::release::{ApplicationShell, Release},
    telemetry::Telemetry,
};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> io::Result<()> {
    let app = http::with_themes(
        Release::Enabled(ApplicationShell),
        Telemetry::default(),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("acceptance/themes"),
    )
    .await;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    println!("OurPanel fixture: http://{}", listener.local_addr()?);
    axum::serve(listener, app).await
}
