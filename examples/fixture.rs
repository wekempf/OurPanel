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
    let app = http::router(Release::Enabled(ApplicationShell), Telemetry::default());
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    println!("OurPanel fixture: http://{}", listener.local_addr()?);
    axum::serve(listener, app).await
}
