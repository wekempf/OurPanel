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
mod tests {
    use super::*;

    #[test]
    fn absent_address_defaults_to_loopback() {
        assert_eq!(
            listen_address(None).unwrap(),
            SocketAddr::from((Ipv4Addr::LOCALHOST, 3000))
        );
    }

    #[test]
    fn explicit_ipv4_and_ipv6_addresses_are_preserved() {
        for value in ["127.0.0.1:8080", "[::1]:8080", "0.0.0.0:3000"] {
            assert_eq!(listen_address(Some(value)).unwrap().to_string(), value);
        }
    }

    #[test]
    fn zero_port_requests_an_ephemeral_listener() {
        assert_eq!(listen_address(Some("127.0.0.1:0")).unwrap().port(), 0);
    }

    #[test]
    fn malformed_values_do_not_fall_back_to_a_default() {
        for value in [
            "",
            "localhost:3000",
            "127.0.0.1",
            "127.0.0.1:65536",
            " 127.0.0.1:3000",
        ] {
            assert!(listen_address(Some(value)).is_err(), "accepted {value:?}");
        }
    }
}
