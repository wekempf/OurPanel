//! Operator-owned infrastructure only. Never format raw TOML, origins or file paths.
use std::{
    env, fs,
    io::{self, Read},
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    time::Duration,
};

use ipnet::IpNet;
use serde::Deserialize;

pub(crate) mod origin;
use origin::Origin;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Executable(io::ErrorKind),
    Read(io::ErrorKind),
    NotFile,
    Oversized,
    Conflict,
    InvalidToml { line: usize },
    InvalidPath,
    InvalidDuration,
    InsecureRemote,
    MissingOrigins,
    InvalidOrigin,
    InvalidProxy,
    InvalidSecretStore,
    InvalidWeather,
    Worker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Lan,
    Remote,
}

pub struct Bootstrap {
    pub openbao: Option<OpenBao>,
    pub weather: Option<Weather>,
    pub storage: Option<Storage>,
    pub setup_code_file: Option<PathBuf>,
    pub(crate) lan: Endpoint,
    pub(crate) remote: Option<Endpoint>,
    pub(crate) tls: Policy,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storage {
    pub database: PathBuf,
    pub backups: Option<PathBuf>,
    pub throttle_key: Option<PathBuf>,
}

pub(crate) struct Endpoint {
    pub listen: SocketAddr,
    pub origins: Vec<Origin>,
    pub transport: Transport,
}

pub(crate) enum Transport {
    Http,
    Https(Credentials),
    TrustedProxy(Vec<IpNet>),
}

pub(crate) struct Credentials {
    pub certificate: PathBuf,
    pub key: PathBuf,
    pub ca: Option<PathBuf>,
}

#[derive(Clone, Copy)]
pub(crate) struct Policy {
    pub interval: Duration,
    pub warning: Duration,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    weather: Option<Weather>,
    openbao: Option<OpenBao>,
    storage: Option<Storage>,
    setup: Option<Setup>,
    lan: Listener,
    remote: Option<Listener>,
    #[serde(default)]
    tls: Timing,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Metric,
    Imperial,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weather {
    pub(crate) latitude: f64,
    pub(crate) longitude: f64,
    pub(crate) units: Units,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenBao {
    pub(crate) address: String,
    pub(crate) token_file: PathBuf,
    pub(crate) mount: String,
    pub(crate) prefix: String,
    pub(crate) trusted_ca: Option<PathBuf>,
}

impl OpenBao {
    fn resolve(mut self, base: &Path) -> Result<Self, Error> {
        let url = url::Url::parse(&self.address).map_err(|_| Error::InvalidSecretStore)?;
        if url.scheme() != "https"
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || [&self.mount, &self.prefix].into_iter().any(|value| {
                value.len() > 256
                    || value.split('/').any(|part| {
                        part.is_empty()
                            || !part
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                    })
            })
        {
            return Err(Error::InvalidSecretStore);
        }
        self.address = url.origin().ascii_serialization();
        self.token_file = path(base, self.token_file)?;
        self.trusted_ca = self.trusted_ca.map(|p| path(base, p)).transpose()?;
        Ok(self)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Setup {
    code_file: PathBuf,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Timing {
    reload_interval: Option<String>,
    expiration_warning: Option<String>,
}

#[derive(Deserialize)]
struct Listener {
    listen: SocketAddr,
    bootstrap_origins: Option<Vec<String>>,
    #[serde(flatten)]
    transport: Mode,
}

#[derive(Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case", deny_unknown_fields)]
enum Mode {
    Http {},
    Https {
        certificate: PathBuf,
        private_key: PathBuf,
        trusted_ca: Option<PathBuf>,
    },
    TrustedProxy {
        trusted_proxies: Vec<String>,
    },
}

fn path(base: &Path, file: PathBuf) -> Result<PathBuf, Error> {
    if file.as_os_str().is_empty() || file.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(Error::InvalidPath);
    }
    Ok(base.join(file))
}

fn duration(value: &str, max: Duration) -> Result<Duration, Error> {
    let Some((unit, digits)) = value.as_bytes().split_last() else {
        return Err(Error::InvalidDuration);
    };
    let factor = match unit {
        b's' => 1,
        b'm' => 60,
        b'h' => 3600,
        b'd' => 86400,
        _ => return Err(Error::InvalidDuration),
    };
    if !digits.iter().all(u8::is_ascii_digit) {
        return Err(Error::InvalidDuration);
    }
    let seconds = value[..digits.len()]
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(factor))
        .filter(|n| (1..=max.as_secs()).contains(n))
        .ok_or(Error::InvalidDuration)?;
    Ok(Duration::from_secs(seconds))
}

impl Listener {
    fn resolve(self, base: &Path, role: Role) -> Result<Endpoint, Error> {
        let transport = match self.transport {
            Mode::Http {} if role == Role::Remote => return Err(Error::InsecureRemote),
            Mode::Http {} => Transport::Http,
            Mode::Https {
                certificate,
                private_key,
                trusted_ca,
            } => Transport::Https(Credentials {
                certificate: path(base, certificate)?,
                key: path(base, private_key)?,
                ca: trusted_ca.map(|file| path(base, file)).transpose()?,
            }),
            Mode::TrustedProxy { trusted_proxies } => {
                if trusted_proxies.is_empty() {
                    return Err(Error::InvalidProxy);
                }
                let networks = trusted_proxies
                    .iter()
                    .map(|peer| {
                        peer.parse::<IpAddr>()
                            .map(IpNet::from)
                            .or_else(|_| peer.parse::<IpNet>())
                            .ok()
                            .filter(|n| n.prefix_len() != 0 && *n == n.trunc())
                            .ok_or(Error::InvalidProxy)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Transport::TrustedProxy(networks)
            }
        };
        let scheme = if matches!(transport, Transport::Http) {
            "http"
        } else {
            "https"
        };
        let origins = match self.bootstrap_origins {
            None if self.listen.ip().is_loopback() => Vec::new(),
            Some(values) if !values.is_empty() => values
                .iter()
                .map(|s| Origin::parse(s, scheme).ok_or(Error::InvalidOrigin))
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(Error::MissingOrigins),
        };
        Ok(Endpoint {
            listen: self.listen,
            origins,
            transport,
        })
    }
}

/// Validate an operator-provided file against its containing directory.
pub fn parse(text: &str, base: &Path) -> Result<Bootstrap, Error> {
    let file: File = toml::from_str(text).map_err(|e| {
        let offset = e.span().map_or(0, |s| s.start.min(text.len()));
        Error::InvalidToml {
            line: 1 + text.as_bytes()[..offset]
                .iter()
                .filter(|&&b| b == b'\n')
                .count(),
        }
    })?;
    let tls = Policy {
        interval: duration(
            file.tls.reload_interval.as_deref().unwrap_or("5m"),
            Duration::from_hours(24),
        )?,
        warning: duration(
            file.tls.expiration_warning.as_deref().unwrap_or("30d"),
            Duration::from_hours(24 * 365),
        )?,
    };
    let storage = file
        .storage
        .map(|s| {
            Ok::<_, Error>(Storage {
                database: path(base, s.database)?,
                backups: s.backups.map(|p| path(base, p)).transpose()?,
                throttle_key: s.throttle_key.map(|p| path(base, p)).transpose()?,
            })
        })
        .transpose()?;
    if let Some(weather) = file.weather
        && (!(-90.0..=90.0).contains(&weather.latitude)
            || !(-180.0..=180.0).contains(&weather.longitude))
    {
        return Err(Error::InvalidWeather);
    }
    Ok(Bootstrap {
        weather: file.weather,
        openbao: file
            .openbao
            .map(|config| config.resolve(base))
            .transpose()?,
        storage,
        setup_code_file: file.setup.map(|s| path(base, s.code_file)).transpose()?,
        lan: file.lan.resolve(base, Role::Lan)?,
        remote: file
            .remote
            .map(|r| r.resolve(base, Role::Remote))
            .transpose()?,
        tls,
    })
}

pub async fn load() -> Result<Option<Bootstrap>, Error> {
    let exe = env::current_exe().map_err(|e| Error::Executable(e.kind()))?;
    tokio::task::spawn_blocking(move || {
        let file = exe.with_file_name("bootstrap.toml");
        match fs::symlink_metadata(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::Read(e.kind())),
            Ok(_) => {}
        }
        if env::var_os("OURPANEL_LISTEN").is_some() {
            return Err(Error::Conflict);
        }
        if !fs::metadata(&file)
            .map_err(|e| Error::Read(e.kind()))?
            .is_file()
        {
            return Err(Error::NotFile);
        }
        let mut text = String::new();
        fs::File::open(&file)
            .and_then(|f| f.take(65537).read_to_string(&mut text))
            .map_err(|e| Error::Read(e.kind()))?;
        if text.len() > 65536 {
            return Err(Error::Oversized);
        }
        parse(&text, &exe.with_file_name("")).map(Some)
    })
    .await
    .map_err(|_| Error::Worker)?
}

#[cfg(test)]
mod tests;
