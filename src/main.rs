use std::{env, error::Error, fmt, io, net::AddrParseError, process::ExitCode, time::Duration};

use ourpanel::{
    adapters::{bootstrap, http, release, server},
    application::configuration,
    telemetry::{Telemetry, export::Export},
};
use tokio::net::TcpListener;

#[derive(Debug)]
enum StartupError {
    Bootstrap(bootstrap::Error),
    Listeners(server::BindError),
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
            Self::Bootstrap(bootstrap::Error::Conflict) => {
                f.write_str("remove OURPANEL_LISTEN when using bootstrap.toml")
            }
            Self::Bootstrap(error) => write!(f, "invalid bootstrap.toml ({error:?})"),
            Self::Listeners(error) => write!(f, "listener startup failed ({error:?})"),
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
            Self::NonUnicodeAddress | Self::Bootstrap(_) | Self::Listeners(_) => None,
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

enum Network {
    Development(TcpListener, std::net::SocketAddr),
    Configured(Box<server::Listeners>),
}

#[tokio::main]
async fn run(telemetry: Telemetry) -> Result<(), StartupError> {
    let (network, router, shutdown) = telemetry
        .startup(async {
            let bootstrap = bootstrap::load().await.map_err(StartupError::Bootstrap)?;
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
            let network = if let Some(settings) = bootstrap {
                Network::Configured(Box::new(
                    server::Listeners::bind(settings)
                        .await
                        .map_err(StartupError::Listeners)?,
                ))
            } else {
                let listener = TcpListener::bind(address)
                    .await
                    .map_err(StartupError::Bind)?;
                let address = listener
                    .local_addr()
                    .map_err(StartupError::ListenerAddress)?;
                Network::Development(listener, address)
            };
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
            Ok((network, router, shutdown))
        })
        .await?;

    let grace = Duration::from_secs(10);
    match network {
        Network::Development(listener, address) => {
            println!("OurPanel listening on http://{address}");
            let router = server::development_router(address, router);
            server::serve(listener, router, shutdown, grace).await
        }
        Network::Configured(listeners) => {
            listeners.announce();
            listeners.serve(router, telemetry, shutdown, grace).await
        }
    }
    .map_err(StartupError::Serve)
}
