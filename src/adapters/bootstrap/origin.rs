use std::net::{IpAddr, SocketAddr};

use axum::http::{HeaderMap, Uri, uri::Authority};
use ipnet::IpNet;
use url::Host;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Origin {
    pub host: Host,
    port: u16,
}

impl Origin {
    pub fn parse(value: &str, scheme: &str) -> Option<Self> {
        let (prefix, authority) = value.split_once("://")?;
        if !prefix.eq_ignore_ascii_case(scheme) {
            return None;
        }
        Self::authority(authority.strip_suffix('/').unwrap_or(authority), scheme)
    }

    fn authority(value: &str, scheme: &str) -> Option<Self> {
        if value.contains(['@', '%', '/', '\\', ',', '?', '#']) || value.ends_with(':') {
            return None;
        }
        let authority: Authority = value.parse().ok()?;
        let hostname = authority.host();
        let host = Host::parse(hostname).ok()?;
        if matches!(&host, Host::Domain(name) if rustls::pki_types::DnsName::try_from(name.as_str()).is_err())
        {
            return None;
        }
        if !host.to_string().eq_ignore_ascii_case(hostname) {
            return None;
        }
        let port = if authority.as_str().len() == hostname.len() {
            if scheme == "https" { 443 } else { 80 }
        } else {
            authority.port_u16()?
        };
        (port != 0).then_some(Self { host, port })
    }

    pub fn https(&self) -> String {
        if self.port == 443 {
            format!("https://{}", self.host)
        } else {
            format!("https://{}:{}", self.host, self.port)
        }
    }

    pub fn local(address: SocketAddr) -> Vec<Self> {
        let port = address.port();
        vec![
            Self {
                host: Host::Domain("localhost".into()),
                port,
            },
            Self {
                host: match address.ip() {
                    IpAddr::V4(v) => Host::Ipv4(v),
                    IpAddr::V6(v) => Host::Ipv6(v),
                },
                port,
            },
        ]
    }
}

pub(crate) struct Boundary {
    pub scheme: &'static str,
    pub allowed: Vec<Origin>,
    pub proxies: Option<Vec<IpNet>>,
}

fn single<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?.to_str().ok()?;
    if values.next().is_some() || first.contains(',') {
        return None;
    }
    Some(first)
}

impl Boundary {
    /// Only called for accepted requests. This is not an authorization signal.
    pub fn password_source(&self, peer: IpAddr, headers: &HeaderMap) -> Option<IpAddr> {
        let ip = if self.proxies.is_some() {
            single(headers, "x-forwarded-for")?.parse().ok()?
        } else {
            peer
        };
        Some(ip.to_canonical())
    }

    pub fn effective_origin(&self, headers: &HeaderMap) -> Option<Origin> {
        let field = if self.proxies.is_some() {
            "x-forwarded-host"
        } else {
            "host"
        };
        Origin::authority(single(headers, field)?, self.scheme)
    }

    pub fn accepts(&self, peer: IpAddr, uri: &Uri, headers: &HeaderMap) -> bool {
        // Only origin-form requests: never choose between two possible authorities.
        if uri.authority().is_some() || uri.scheme().is_some() {
            return false;
        }
        if single(headers, "host").is_none() {
            return false;
        }
        if let Some(proxies) = &self.proxies
            && (!proxies.iter().any(|net| net.contains(&peer.to_canonical()))
                || headers.contains_key("forwarded")
                || single(headers, "x-forwarded-proto") != Some("https"))
        {
            return false;
        }
        let Some(origin) = self.effective_origin(headers) else {
            return false;
        };
        if self.proxies.is_some()
            && headers.contains_key("x-forwarded-port")
            && single(headers, "x-forwarded-port").and_then(|v| v.parse::<u16>().ok())
                != Some(origin.port)
        {
            return false;
        }
        if headers.contains_key("origin")
            && single(headers, "origin")
                .and_then(|value| Origin::parse(value, self.scheme))
                .as_ref()
                != Some(&origin)
        {
            return false;
        }
        self.allowed.contains(&origin)
    }
}
