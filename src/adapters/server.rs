mod listeners;
mod tls;

pub use listeners::{BindError, Listeners, PasswordSource, development_router};
pub use tls::Error as CertificateError;

use std::{error::Error, fmt, future::IntoFuture, io, time::Duration};

use axum::Router;
use tokio::{net::TcpListener, sync::oneshot, time::timeout};

#[derive(Debug)]
pub enum ServeError {
    Http(io::Error),
    ShutdownSignal(io::Error),
    ShutdownDeadline,
}

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(error) => write!(f, "HTTP server failed ({})", error.kind()),
            Self::ShutdownSignal(error) => {
                write!(f, "shutdown signal handling failed ({})", error.kind())
            }
            Self::ShutdownDeadline => f.write_str("graceful shutdown deadline exceeded"),
        }
    }
}

impl Error for ServeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Http(error) | Self::ShutdownSignal(error) => Some(error),
            Self::ShutdownDeadline => None,
        }
    }
}

/// Run until a shutdown signal, then stop accepting and drain existing requests.
/// The caller owns process termination if draining exceeds the deadline.
pub async fn serve(
    listener: TcpListener,
    router: Router,
    shutdown: impl Future<Output = io::Result<()>>,
    grace_period: Duration,
) -> Result<(), ServeError> {
    let (stop, stopped) = oneshot::channel();
    let server = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = stopped.await;
    })
    .into_future();
    tokio::pin!(server, shutdown);

    tokio::select! {
        result = &mut server => return result.map_err(ServeError::Http),
        result = &mut shutdown => result.map_err(ServeError::ShutdownSignal)?,
    }

    let _ = stop.send(());
    timeout(grace_period, server)
        .await
        .map_err(|_| ServeError::ShutdownDeadline)?
        .map_err(ServeError::Http)
}

/// Register platform-specific termination handling before serving requests.
pub fn shutdown_signal() -> io::Result<impl Future<Output = io::Result<()>>> {
    #[cfg(unix)]
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    #[cfg(unix)]
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;

    Ok(async move {
        #[cfg(unix)]
        {
            tokio::select! {
                _ = interrupt.recv() => Ok(()),
                _ = terminate.recv() => Ok(()),
            }
        }
        #[cfg(not(unix))]
        tokio::signal::ctrl_c().await
    })
}
