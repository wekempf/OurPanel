use reqwest::{Client, Response, StatusCode, header::RETRY_AFTER};
use std::{
    error::Error,
    io,
    time::{Duration, SystemTime},
};

/// No hidden retries or redirect replays. Adapters must validate redirects explicitly.
pub fn client() -> Result<Client, reqwest::Error> {
    Client::builder()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Timeout,
    ConnectionReset,
    ConnectionRefused,
    TemporaryDns,
    Http {
        status: StatusCode,
        retry_after: Option<Duration>,
    },
    Authentication,
    Configuration,
    Certificate,
    MalformedResponse,
    Transport,
}

impl Failure {
    pub fn transient(self) -> bool {
        match self {
            Self::Timeout
            | Self::ConnectionReset
            | Self::ConnectionRefused
            | Self::TemporaryDns => true,
            Self::Http { status, .. } => {
                matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504)
            }
            _ => false,
        }
    }

    /// Use instead of `error_for_status` to preserve Retry-After before reading the body.
    pub fn check(response: &Response) -> Result<(), Self> {
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| retry_delay(value, SystemTime::now()));
        Err(Self::Http {
            status,
            retry_after,
        })
    }

    pub(super) fn retry_after(self) -> Duration {
        match self {
            Self::Http {
                retry_after: Some(delay),
                ..
            } => delay,
            _ => Duration::ZERO,
        }
    }
}

fn retry_delay(value: &str, now: SystemTime) -> Option<Duration> {
    if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(Duration::from_secs(value.parse().unwrap_or(u64::MAX)));
    }
    httpdate::parse_http_date(value)
        .ok()
        .map(|date| date.duration_since(now).unwrap_or_default())
}

impl From<reqwest::Error> for Failure {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            return Self::Timeout;
        }
        if error.is_builder() {
            return Self::Configuration;
        }
        if let Some(status) = error.status() {
            return Self::Http {
                status,
                retry_after: None,
            };
        }
        let mut cause = error.source();
        while let Some(source) = cause {
            if let Some(io) = source.downcast_ref::<io::Error>() {
                match io.kind() {
                    io::ErrorKind::TimedOut => return Self::Timeout,
                    io::ErrorKind::ConnectionReset => return Self::ConnectionReset,
                    io::ErrorKind::ConnectionRefused => return Self::ConnectionRefused,
                    _ => {}
                }
            }
            cause = source.source();
        }
        if error.is_decode() {
            Self::MalformedResponse
        } else {
            Self::Transport
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::{Fake, Faker};

    #[test]
    fn retry_after_http_date_uses_the_remaining_time() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10);

        let delay = retry_delay("Thu, 01 Jan 1970 00:00:15 GMT", now);

        assert_eq!(delay, Some(Duration::from_secs(5)));
    }

    #[test]
    fn oversized_retry_after_cannot_trigger_an_early_retry() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(Faker.fake::<u32>().into());

        let delay = retry_delay("18446744073709551616", now);

        assert_eq!(delay, Some(Duration::from_secs(u64::MAX)));
    }
}
