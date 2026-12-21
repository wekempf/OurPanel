use std::{
    fs,
    io::{self, Read},
    path::Path,
    sync::Arc,
    time::Duration,
};

use axum_server::tls_rustls::RustlsConfig;
use rustls::{
    RootCertStore, ServerConfig,
    client::{WebPkiServerVerifier, danger::ServerCertVerifier},
    pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime, pem::PemObject},
    server::{ClientHello, ResolvesServerCert},
    sign::CertifiedKey,
};
use url::Host;
use x509_parser::parse_x509_certificate;

#[cfg(test)]
mod tests;

use crate::{
    adapters::bootstrap::{Credentials, Policy, Role, origin::Origin},
    telemetry::{CertificateEvent, Telemetry},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Read(FileKind, io::ErrorKind),
    InvalidFile(FileKind),
    Trust,
    InvalidCertificate,
    KeyMismatch,
    InvalidName,
    Verification,
    Worker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Certificate,
    Key,
    Authority,
}

fn read(path: &Path, kind: FileKind) -> Result<Vec<u8>, Error> {
    const MAX: u64 = 4 * 1024 * 1024;
    let failed = |e: io::Error| Error::Read(kind, e.kind());
    if !fs::metadata(path).map_err(failed)?.is_file() {
        return Err(Error::InvalidFile(kind));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(failed)?
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > MAX {
        return Err(Error::InvalidFile(kind));
    }
    Ok(bytes)
}

fn certificates(path: &Path, kind: FileKind) -> Result<Vec<CertificateDer<'static>>, Error> {
    let data = read(path, kind)?;
    let chain = CertificateDer::pem_slice_iter(&data)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| Error::InvalidFile(kind))?;
    if chain.is_empty() {
        return Err(Error::InvalidFile(kind));
    }
    Ok(chain)
}

fn roots(file: Option<&Path>) -> Result<RootCertStore, Error> {
    let mut roots = RootCertStore::empty();
    if let Some(path) = file {
        for ca in certificates(path, FileKind::Authority)? {
            roots.add(ca).map_err(|_| Error::Trust)?;
        }
    } else {
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    }
    if roots.is_empty() {
        return Err(Error::Trust);
    }
    Ok(roots)
}

// A timer alone cannot enforce expiry: a handshake may arrive between polls.
#[derive(Debug)]
struct ValidUntil {
    key: Arc<CertifiedKey>,
    expires: u64,
}

impl ResolvesServerCert for ValidUntil {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        (UnixTime::now().as_secs() < self.expires).then(|| self.key.clone())
    }
}

struct Candidate {
    config: Arc<ServerConfig>,
    chain: Vec<CertificateDer<'static>>,
    expires: u64,
}

struct Source {
    files: Credentials,
    names: Vec<ServerName<'static>>,
}

impl Source {
    fn validate(&self) -> Result<Candidate, Error> {
        let chain = certificates(&self.files.certificate, FileKind::Certificate)?;
        let key_data = read(&self.files.key, FileKind::Key)?;
        let mut keys = PrivateKeyDer::pem_slice_iter(&key_data);
        let Some(Ok(key)) = keys.next() else {
            return Err(Error::InvalidFile(FileKind::Key));
        };
        if keys.next().is_some() {
            return Err(Error::InvalidFile(FileKind::Key));
        }
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let certified = CertifiedKey::from_der(chain.clone(), key, &provider)
            .map_err(|_| Error::KeyMismatch)?;
        certified.keys_match().map_err(|_| Error::KeyMismatch)?;
        let verifier = WebPkiServerVerifier::builder_with_provider(
            Arc::new(roots(self.files.ca.as_deref())?),
            provider.clone(),
        )
        .build()
        .map_err(|_| Error::Trust)?;
        let (leaf, intermediates) = chain.split_first().ok_or(Error::InvalidCertificate)?;
        let now = UnixTime::now();
        for name in &self.names {
            verifier
                .verify_server_cert(leaf, intermediates, name, &[], now)
                .map_err(|_| Error::Verification)?;
        }
        let mut expires = u64::MAX;
        for der in &chain {
            let (rest, cert) =
                parse_x509_certificate(der).map_err(|_| Error::InvalidCertificate)?;
            if !rest.is_empty() {
                return Err(Error::InvalidCertificate);
            }
            expires = expires.min(
                cert.validity()
                    .not_after
                    .timestamp()
                    .try_into()
                    .map_err(|_| Error::InvalidCertificate)?,
            );
        }
        if now.as_secs() >= expires {
            return Err(Error::Verification);
        }
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| Error::Verification)?
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(ValidUntil {
                key: Arc::new(certified),
                expires,
            }));
        // Resumption must not bypass the resolver when the certificate expires.
        config.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
        config.send_tls13_tickets = 0;
        Ok(Candidate {
            config: Arc::new(config),
            chain,
            expires,
        })
    }

    async fn load(self: &Arc<Self>) -> Result<Candidate, Error> {
        let source = self.clone();
        tokio::task::spawn_blocking(move || source.validate())
            .await
            .map_err(|_| Error::Worker)?
    }
}

pub(super) struct Monitor {
    source: Arc<Source>,
    pub config: RustlsConfig,
    chain: Vec<CertificateDer<'static>>,
    expires: u64,
    policy: Policy,
    role: Role,
    warning: Option<CertificateEvent>,
    failure: Option<Error>,
}

fn warning(remaining: Duration, threshold: Duration) -> Option<CertificateEvent> {
    if remaining.is_zero() {
        Some(CertificateEvent::Expired)
    } else if remaining <= Duration::from_hours(24) {
        Some(CertificateEvent::Critical)
    } else if remaining <= Duration::from_hours(7 * 24) {
        Some(CertificateEvent::Urgent)
    } else if remaining <= threshold {
        Some(CertificateEvent::Warning)
    } else {
        None
    }
}

impl Monitor {
    pub async fn start(
        role: Role,
        files: Credentials,
        origins: &[Origin],
        policy: Policy,
    ) -> Result<Self, Error> {
        let names = origins
            .iter()
            .map(|o| match &o.host {
                Host::Domain(name) => {
                    ServerName::try_from(name.clone()).map_err(|_| Error::InvalidName)
                }
                Host::Ipv4(ip) => Ok(ServerName::IpAddress((*ip).into())),
                Host::Ipv6(ip) => Ok(ServerName::IpAddress((*ip).into())),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if names.is_empty() {
            return Err(Error::InvalidName);
        }
        let source = Arc::new(Source { files, names });
        let candidate = source.load().await?;
        Ok(Self {
            source,
            config: RustlsConfig::from_config(candidate.config),
            chain: candidate.chain,
            expires: candidate.expires,
            policy,
            role,
            warning: None,
            failure: None,
        })
    }

    fn check_expiry(&mut self, telemetry: &Telemetry) -> Duration {
        let remaining = Duration::from_secs(self.expires.saturating_sub(UnixTime::now().as_secs()));
        let level = warning(remaining, self.policy.warning);
        if level != self.warning {
            if let Some(event) = level {
                telemetry.certificate(self.role, event);
            }
            self.warning = level;
        }
        let interval = self.policy.interval;
        if self.failure.is_some() || remaining.is_zero() {
            return (interval / 2).clamp(Duration::from_secs(1), Duration::from_secs(30));
        }
        [
            self.policy.warning,
            Duration::from_hours(168),
            Duration::from_hours(24),
            Duration::ZERO,
        ]
        .into_iter()
        .filter(|threshold| *threshold < remaining)
        .fold(interval, |delay, threshold| {
            delay.min(remaining - threshold)
        })
    }

    pub async fn watch(mut self, telemetry: Telemetry) {
        loop {
            tokio::time::sleep(self.check_expiry(&telemetry)).await;
            match self.source.load().await {
                Ok(next) => {
                    let recovered = self.failure.take().is_some();
                    if self.chain != next.chain {
                        self.config.reload_from_config(next.config);
                        self.chain = next.chain;
                        self.expires = next.expires;
                        self.warning = None;
                        telemetry.certificate(self.role, CertificateEvent::Renewed);
                    } else if recovered {
                        telemetry.certificate(self.role, CertificateEvent::Recovered);
                    }
                }
                Err(error) if self.failure != Some(error) => {
                    self.failure = Some(error);
                    telemetry.certificate(self.role, CertificateEvent::Rejected(error));
                }
                Err(_) => {}
            }
        }
    }
}
