use std::{env, error::Error, fmt, io, net::AddrParseError, process::ExitCode, time::Duration};

use ourpanel::{
    adapters::{http, release, server},
    application::configuration,
    telemetry::{Telemetry, export::Export},
};
use tokio::net::TcpListener;

#[derive(Debug)]
enum StartupError {
    NonUnicodeAddress,
    InvalidAddress(AddrParseError),
    Release(release::LoadError),
    Bind(io::Error),
    ListenerAddress(io::Error),
    SignalRegistration(io::Error),
    Serve(server::ServeError),
}

impl fmt::Display for StartupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonUnicodeAddress | Self::InvalidAddress(_) => f.write_str(
                "OURPANEL_LISTEN must be an IP address and port (for example 127.0.0.1:3000)",
            ),
            Self::Release(error) => error.fmt(f),
            Self::Bind(error) => {
                write!(f, "could not bind the HTTP listener ({})", error.kind())
            }
            Self::ListenerAddress(error) => {
                write!(
                    f,
                    "could not determine the listener address ({})",
                    error.kind()
                )
            }
            Self::SignalRegistration(error) => {
                write!(f, "could not register shutdown signals ({})", error.kind())
            }
            Self::Serve(error) => error.fmt(f),
        }
    }
}

impl Error for StartupError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NonUnicodeAddress => None,
            Self::InvalidAddress(error) => Some(error),
            Self::Release(error) => Some(error),
            Self::Bind(error) | Self::ListenerAddress(error) | Self::SignalRegistration(error) => {
                Some(error)
            }
            Self::Serve(error) => Some(error),
        }
    }
}

fn main() -> ExitCode {
    let export = Export::from_env().unwrap_or_else(|error| {
        eprintln!("OurPanel: telemetry export disabled ({error:?})");
        None
    });
    let telemetry = export.as_ref().map(Export::telemetry).unwrap_or_default();
    let result = run(telemetry);
    if let Some(export) = export
        && let Err(error) = export.shutdown()
    {
        eprintln!("OurPanel: telemetry shutdown incomplete ({error:?})");
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("OurPanel: {error}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn run(telemetry: Telemetry) -> Result<(), StartupError> {
    let (listener, address, router, shutdown) = telemetry
        .startup(async {
            let configured = match env::var("OURPANEL_LISTEN") {
                Ok(value) => Some(value),
                Err(env::VarError::NotPresent) => None,
                Err(env::VarError::NotUnicode(_)) => return Err(StartupError::NonUnicodeAddress),
            };
            let address = configuration::listen_address(configured.as_deref())
                .map_err(StartupError::InvalidAddress)?;
            let releases = release::load().await;
            telemetry.release_decisions(&releases);
            let (_, decisions) = releases.map_err(StartupError::Release)?;
            let listener = TcpListener::bind(address)
                .await
                .map_err(StartupError::Bind)?;
            let address = listener
                .local_addr()
                .map_err(StartupError::ListenerAddress)?;
            let shutdown = server::shutdown_signal().map_err(StartupError::SignalRegistration)?;

            let router = match env::current_exe() {
                Ok(exe) => {
                    http::with_themes(
                        decisions.application_shell,
                        telemetry.clone(),
                        exe.with_file_name("themes"),
                    )
                    .await
                }
                Err(_) => http::router(decisions.application_shell, telemetry.clone()),
            };
            Ok((listener, address, router, shutdown))
        })
        .await?;

    println!("OurPanel listening on http://{address}");
    server::serve(listener, router, shutdown, Duration::from_secs(10))
        .await
        .map_err(StartupError::Serve)
}
