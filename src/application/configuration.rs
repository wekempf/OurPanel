use std::net::{AddrParseError, Ipv4Addr, SocketAddr};

/// Resolve a supplied startup value without reading process configuration.
/// Only an absent value uses the default; malformed values must fail closed.
pub fn listen_address(value: Option<&str>) -> Result<SocketAddr, AddrParseError> {
    match value {
        Some(value) => value.parse(),
        None => Ok(SocketAddr::from((Ipv4Addr::LOCALHOST, 3000))),
    }
}

#[cfg(test)]
mod tests;
