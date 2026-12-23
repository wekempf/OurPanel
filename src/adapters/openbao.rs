//! Operator-managed OpenBao authentication. Never cache a token across accesses.
use reqwest::header::HeaderValue;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::Semaphore;

mod kv;
pub use kv::{Error, Store};

const MAX_TOKEN: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenError {
    Read(io::ErrorKind),
    NotFile,
    TooLarge,
    Invalid,
    Worker,
}

#[derive(Clone)]
pub struct TokenFile {
    path: PathBuf,
    reader: Arc<Semaphore>,
}

impl TokenFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            reader: Arc::new(Semaphore::new(1)),
        }
    }

    /// Resolve the path afresh so an atomic file replacement takes effect even
    /// when the service has been running since before the rotation.
    pub async fn read(&self) -> Result<HeaderValue, TokenError> {
        let permit = self
            .reader
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| TokenError::Worker)?;
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            // Keep admission until the filesystem operation actually finishes,
            // even if the caller is cancelled while waiting for it.
            let _permit = permit;
            read(&path)
        })
        .await
        .map_err(|_| TokenError::Worker)?
    }
}

fn read(path: &Path) -> Result<HeaderValue, TokenError> {
    let failure = |error: io::Error| TokenError::Read(error.kind());
    if !fs::metadata(path).map_err(failure)?.is_file() {
        return Err(TokenError::NotFile);
    }
    let file = File::open(path).map_err(failure)?;
    if !file.metadata().map_err(failure)?.is_file() {
        return Err(TokenError::NotFile);
    }
    let mut bytes = Vec::new();
    file.take((MAX_TOKEN + 3) as u64)
        .read_to_end(&mut bytes)
        .map_err(failure)?;
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> Result<HeaderValue, TokenError> {
    let token = bytes
        .strip_suffix(b"\r\n")
        .or_else(|| bytes.strip_suffix(b"\n"))
        .unwrap_or(bytes);
    if token.len() > MAX_TOKEN {
        return Err(TokenError::TooLarge);
    }
    if token.is_empty() || !token.iter().all(u8::is_ascii_graphic) {
        return Err(TokenError::Invalid);
    }
    let mut value = HeaderValue::from_bytes(token).map_err(|_| TokenError::Invalid)?;
    value.set_sensitive(true);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::Fake;

    #[test]
    fn accepts_a_single_optional_line_ending_without_changing_the_token() {
        let token: String = 32_usize.fake();
        for ending in ["", "\n", "\r\n"] {
            let line = format!("{token}{ending}");

            let header = parse(line.as_bytes()).unwrap();

            assert!(
                header.as_bytes() == token.as_bytes(),
                "token changed during parsing"
            );
        }
    }

    #[test]
    fn header_debug_output_does_not_disclose_the_token() {
        let token: String = 32_usize.fake();

        let header = parse(token.as_bytes()).unwrap();

        assert!(!format!("{header:?}").contains(&token));
    }

    #[test]
    fn rejects_empty_multiline_and_nonprinting_values() {
        for invalid in [
            b"".as_slice(),
            b"\r\n",
            b"a\nb",
            b"a\n\n",
            b"a\r",
            b" a",
            b"a ",
            b"a\0",
            b"\xff",
        ] {
            let failure = parse(invalid).err();

            assert_eq!(failure, Some(TokenError::Invalid));
        }
    }

    #[test]
    fn line_ending_does_not_consume_the_token_budget() {
        let mut input = vec![b'a'; MAX_TOKEN];
        input.extend_from_slice(b"\r\n");

        let length = parse(&input).map(|header| header.len());

        assert_eq!(length, Ok(MAX_TOKEN));
    }

    #[test]
    fn rejects_the_first_byte_over_budget() {
        let input = vec![b'a'; MAX_TOKEN + 1];

        let failure = parse(&input).err();

        assert_eq!(failure, Some(TokenError::TooLarge));
    }
}
