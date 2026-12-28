use std::{env, error::Error, fmt, io, net::AddrParseError, process::ExitCode, time::Duration};

use ourpanel::{
    adapters::{bootstrap, http, installation, release, server},
    application::configuration,
    telemetry::{RecoveryEvent, Telemetry, export::Export},
};
use tokio::net::TcpListener;

#[derive(Debug)]
enum StartupError {
    Command,
    Installation(installation::Error),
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
            Self::Command => f.write_str("usage: ourpanel [init [--local-ca SIGNING_KEY] | renew-cert --local-ca SIGNING_KEY | replace-missing-throttle-key | recover-admin USERNAME]"),
            Self::Installation(error) => write!(f,"installation failed ({error:?})"),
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
            Self::Command
            | Self::Installation(_)
            | Self::NonUnicodeAddress
            | Self::Bootstrap(_)
            | Self::Listeners(_) => None,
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

async fn operator(args: &[std::ffi::OsString], telemetry: &Telemetry) -> Result<(), StartupError> {
    let bootstrap = bootstrap::load().await.map_err(StartupError::Bootstrap)?;
    let settings = bootstrap.ok_or(StartupError::Installation(
        installation::Error::MissingStorage,
    ))?;
    match args {
        [name] if name == "init" => initialize(settings, None).await,
        [name, flag, path] if flag == "--local-ca" && name == "init" => {
            initialize(settings, Some(path.into())).await
        }
        [name, flag, path] if flag == "--local-ca" && name == "renew-cert" => {
            installation::renew(settings, path.into())
                .await
                .map_err(StartupError::Installation)?;
            println!("OurPanel LAN certificate renewed");
            Ok(())
        }
        [name, username] if name == "recover-admin" => {
            let link = installation::recover_admin(
                settings,
                username.to_str().ok_or(StartupError::Command)?,
            )
            .await
            .inspect_err(|_| telemetry.recovery(RecoveryEvent::Refused))
            .map_err(StartupError::Installation)?;
            telemetry.recovery(RecoveryEvent::Issued);
            eprintln!(
                "OurPanel: private recovery link, valid once for 30 minutes. Open in a signed-out browser."
            );
            println!("{link}");
            Ok(())
        }
        [name] if name == "replace-missing-throttle-key" => {
            installation::replace_missing_key(settings)
                .await
                .map_err(StartupError::Installation)
        }
        _ => Err(StartupError::Command),
    }
}
async fn initialize(
    settings: bootstrap::Bootstrap,
    key: Option<std::path::PathBuf>,
) -> Result<(), StartupError> {
    if let Some(ca) = installation::initialize(settings, key)
        .await
        .map_err(StartupError::Installation)?
    {
        println!("OurPanel local CA SHA-256: {}", ca.fingerprint);
    }
    println!("OurPanel provisioned; awaiting first LAN setup");
    Ok(())
}

#[tokio::main]
async fn run(telemetry: Telemetry) -> Result<(), StartupError> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if !args.is_empty() {
        return operator(&args, &telemetry).await;
    }
    let (network, router, shutdown, installed, provider, weather) = telemetry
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
            let installed = match bootstrap.as_ref() {
                Some(settings) if settings.storage.is_some() => Some(std::sync::Arc::new(
                    installation::open(settings)
                        .await
                        .map_err(StartupError::Installation)?,
                )),
                _ => None,
            };
            let weather = match (
                &installed,
                decisions.weather,
                bootstrap.as_ref().and_then(|settings| settings.weather),
            ) {
                (Some(_), ourpanel::application::release::Release::Enabled(_), Some(config)) => {
                    Some(std::sync::Arc::new(
                        ourpanel::adapters::weather::Forecast::new(
                            config,
                            telemetry.clone(),
                            reqwest::Client::builder(),
                        ),
                    ))
                }
                _ => None,
            };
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

            let mut provider = None;
            let router = if let Some(installation) = &installed {
                let calendar = http::calendar_provider(installation, telemetry.clone()).await;
                if matches!(
                    decisions.application_shell,
                    ourpanel::application::release::Release::Enabled(_)
                ) {
                    provider = Some(calendar.clone());
                }
                http::installed_with_provider(
                    installation.clone(),
                    decisions.application_shell,
                    telemetry.clone(),
                    calendar,
                    weather.clone(),
                    decisions.tasks,
                    decisions.decorations,
                )
                .await
            } else {
                match env::current_exe() {
                    Ok(exe) => {
                        http::with_themes(
                            decisions.application_shell,
                            telemetry.clone(),
                            exe.with_file_name("themes"),
                        )
                        .await
                    }
                    Err(_) => http::router(decisions.application_shell, telemetry.clone()),
                }
            };
            Ok((network, router, shutdown, installed, provider, weather))
        })
        .await?;

    let grace = Duration::from_secs(10);
    let serving = async {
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
    };
    let result = if let Some(provider) = provider {
        let weather_worker = async {
            if let Some(source) = weather {
                source.supervise().await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            result = serving => result,
            () = provider.supervise() => unreachable!("continuous calendar worker"),
            () = weather_worker => unreachable!("continuous weather worker"),
        }
    } else {
        serving.await
    };
    if let Some(installation) = installed {
        installation
            .database
            .shutdown(grace)
            .await
            .map_err(|e| StartupError::Installation(installation::Error::Database(e)))?;
    }
    result
}
