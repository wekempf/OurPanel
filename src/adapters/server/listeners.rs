use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{ConnectInfo, Request},
    http::StatusCode,
    middleware::{self, Next},
    response::IntoResponse,
};
use axum_server::{Control, Handle, Server, tls_rustls::RustlsAcceptor};
use tokio::{net::TcpListener, time::timeout};

use super::{
    ServeError,
    tls::{self, Monitor},
};
use crate::{
    adapters::{
        bootstrap::{
            Bootstrap, Endpoint, Policy, Role, Transport,
            origin::{Boundary, Origin},
        },
        http,
    },
    application::release::Release,
    telemetry::Telemetry,
};

#[derive(Debug)]
pub enum BindError {
    Listen(Role, io::ErrorKind),
    Certificate(Role, tls::Error),
}

/// Available to password operations only when the client address is unambiguous.
#[derive(Clone, Copy)]
pub struct PasswordSource(pub std::net::IpAddr);

pub struct Listeners {
    lan: Listener,
    remote: Option<Listener>,
}

struct Listener {
    socket: TcpListener,
    address: SocketAddr,
    monitor: Option<Monitor>,
    boundary: Boundary,
    role: Role,
}

// No-file overrides are only for the synthetic development server (including
// the container stack, whose published port is unknown inside the container).
pub fn development_router(address: SocketAddr, router: Router) -> Router {
    if !address.ip().is_loopback() {
        return router;
    }
    Boundary {
        scheme: "http",
        allowed: Origin::local(address),
        proxies: None,
    }
    .protect(Role::Lan, router)
}

impl Boundary {
    fn protect(self, role: Role, router: Router) -> Router {
        let channel = http::sessions::Channel::new(role, self.scheme);
        let boundary = Arc::new(self);
        router.layer(middleware::from_fn(
            move |ConnectInfo(peer): ConnectInfo<SocketAddr>, mut request: Request, next: Next| {
                let allowed = boundary.accepts(peer.ip(), request.uri(), request.headers());
                if allowed && let Some(origin) = boundary.effective_origin(request.headers()) {
                    request.extensions_mut().insert(origin);
                }
                if allowed
                    && boundary.scheme == "https"
                    && let Some(ip) = boundary.password_source(peer.ip(), request.headers())
                {
                    request.extensions_mut().insert(PasswordSource(ip));
                }
                async move {
                    let Some(channel) = channel.filter(|_| allowed) else {
                        return StatusCode::FORBIDDEN.into_response();
                    };
                    request.extensions_mut().insert(channel);
                    next.run(request).await
                }
            },
        ))
    }
}

impl Listener {
    async fn bind(role: Role, endpoint: Endpoint, policy: Policy) -> Result<Self, BindError> {
        let failure = |e: io::Error| BindError::Listen(role, e.kind());
        let socket = TcpListener::bind(endpoint.listen).await.map_err(failure)?;
        let address = socket.local_addr().map_err(failure)?;
        let allowed = if endpoint.origins.is_empty() {
            Origin::local(address)
        } else {
            endpoint.origins
        };
        let (scheme, monitor, proxies) = match endpoint.transport {
            Transport::Http => ("http", None, None),
            Transport::TrustedProxy(proxies) => ("https", None, Some(proxies)),
            Transport::Https(files) => {
                let monitor = Monitor::start(role, files, &allowed, policy)
                    .await
                    .map_err(|e| BindError::Certificate(role, e))?;
                ("https", Some(monitor), None)
            }
        };
        Ok(Self {
            socket,
            role,
            address,
            monitor,
            boundary: Boundary {
                scheme,
                allowed,
                proxies,
            },
        })
    }

    async fn serve(self, router: Router, control: Control, telemetry: Telemetry) -> io::Result<()> {
        let service = self
            .boundary
            .protect(self.role, router)
            .into_make_service_with_connect_info::<SocketAddr>();
        let server = Server::<SocketAddr>::from_listener(self.socket)
            .http1_only()
            .first_request_timeout(Duration::from_secs(10))
            .handle(Handle::with_control(control));
        if let Some(monitor) = self.monitor {
            let tls = RustlsAcceptor::new(monitor.config.clone())
                .handshake_timeout(Duration::from_secs(5));
            tokio::select! {
                result = server.acceptor(tls).serve(service) => result,
                _ = monitor.watch(telemetry) => Err(io::Error::other("certificate monitor stopped")),
            }
        } else {
            server.serve(service).await
        }
    }
}

impl Listeners {
    /// No router can serve until every configured socket and certificate is ready.
    pub async fn bind(bootstrap: Bootstrap) -> Result<Self, BindError> {
        let lan = Listener::bind(Role::Lan, bootstrap.lan, bootstrap.tls).await?;
        let remote = match bootstrap.remote {
            Some(endpoint) => Some(Listener::bind(Role::Remote, endpoint, bootstrap.tls).await?),
            None => None,
        };
        Ok(Self { lan, remote })
    }

    pub fn lan_address(&self) -> SocketAddr {
        self.lan.address
    }

    pub fn announce(&self) {
        for (role, listener) in [("LAN", Some(&self.lan)), ("remote", self.remote.as_ref())] {
            if let Some(listener) = listener {
                let transport = if listener.monitor.is_some() {
                    "https"
                } else {
                    "http"
                };
                println!(
                    "OurPanel {role} listening on {transport}://{}",
                    listener.address
                );
            }
        }
    }

    pub async fn serve(
        self,
        router: impl Into<http::Sites>,
        telemetry: Telemetry,
        shutdown: impl Future<Output = io::Result<()>>,
        grace: Duration,
    ) -> Result<(), ServeError> {
        let sites = router.into();
        let control = Control::new();
        let servers = async {
            let lan = self
                .lan
                .serve(sites.lan, control.clone(), telemetry.clone());
            let remote = async {
                if let Some(listener) = self.remote {
                    let router = sites.remote.unwrap_or_else(|| {
                        http::router(Release::Disabled, telemetry.clone())
                            .fallback(|| async { StatusCode::SERVICE_UNAVAILABLE })
                    });
                    listener.serve(router, control.clone(), telemetry).await?;
                }
                Ok(())
            };
            tokio::try_join!(lan, remote).map(|_| ())
        };
        tokio::pin!(servers);
        tokio::select! {
            result = &mut servers => {
                control.shutdown();
                return result.map_err(ServeError::Http);
            }
            result = shutdown => if let Err(error) = result {
                control.shutdown();
                return Err(ServeError::ShutdownSignal(error));
            }
        }
        control.graceful_shutdown(None);
        match timeout(grace, servers).await {
            Ok(result) => result.map_err(ServeError::Http),
            Err(_) => {
                control.shutdown();
                Err(ServeError::ShutdownDeadline)
            }
        }
    }
}
