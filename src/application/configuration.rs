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
    use fake::Fake;

    #[test]
    fn absent_address_defaults_to_loopback() {
        let configured = None;

        let address = listen_address(configured).unwrap();

        assert_eq!(address, SocketAddr::from((Ipv4Addr::LOCALHOST, 3000)));
    }

    #[test]
    fn explicit_ipv4_and_ipv6_addresses_are_preserved() {
        let port = (1..=u16::MAX).fake::<u16>();
        let configured = [
            format!("127.0.0.1:{port}"),
            format!("[::1]:{port}"),
            format!("0.0.0.0:{port}"),
        ];

        let parsed = configured
            .each_ref()
            .map(|value| listen_address(Some(value)).unwrap().to_string());

        assert_eq!(parsed, configured);
    }

    #[test]
    fn zero_port_requests_an_ephemeral_listener() {
        let ephemeral = "127.0.0.1:0";

        let address = listen_address(Some(ephemeral)).unwrap();

        assert_eq!(address.port(), 0);
    }

    #[test]
    fn malformed_values_do_not_fall_back_to_a_default() {
        let malformed = [
            "",
            "localhost:3000",
            "127.0.0.1",
            "127.0.0.1:65536",
            " 127.0.0.1:3000",
        ];

        let results = malformed.map(|value| listen_address(Some(value)));

        for (value, result) in malformed.into_iter().zip(results) {
            assert!(result.is_err(), "accepted {value:?}");
        }
    }
}
