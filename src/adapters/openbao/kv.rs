use super::{TokenError, TokenFile};
use crate::{
    adapters::{
        bootstrap::OpenBao,
        outbound::{self, Connection, Failure, Replay},
    },
    application::connection::{Secret, Secrets},
};
use reqwest::{Certificate, Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use std::{io::Read, time::Duration};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Configuration,
    Token(TokenError),
    Timeout,
    Upstream(outbound::Error),
}

#[derive(Clone)]
pub struct Store {
    client: Client,
    token: TokenFile,
    connection: Connection,
    data: String,
    metadata: String,
}

#[derive(Serialize)]
struct Create<'a> {
    options: Options,
    data: &'a Secret,
}
#[derive(Serialize)]
struct Options {
    cas: u8,
}
#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
}
#[derive(Deserialize)]
struct Version {
    version: u64,
}

impl Store {
    pub async fn new(settings: &OpenBao, connection: Connection) -> Result<Self, Error> {
        let mut builder = Client::builder().https_only(true).no_proxy();
        if let Some(path) = settings.trusted_ca.clone() {
            let certs = tokio::task::spawn_blocking(move || {
                let file = std::fs::File::open(path).map_err(|_| Error::Configuration)?;
                let mut pem = Vec::new();
                file.take(1024 * 1024 + 1)
                    .read_to_end(&mut pem)
                    .map_err(|_| Error::Configuration)?;
                if pem.len() > 1024 * 1024 {
                    return Err(Error::Configuration);
                }
                Certificate::from_pem_bundle(&pem).map_err(|_| Error::Configuration)
            })
            .await
            .map_err(|_| Error::Configuration)??;
            if certs.is_empty() {
                return Err(Error::Configuration);
            }
            builder = builder.tls_certs_only(certs);
        }
        let base = format!("{}/v1/{}", settings.address, settings.mount);
        Ok(Self {
            client: outbound::client_with(builder).map_err(|_| Error::Configuration)?,
            token: TokenFile::new(settings.token_file.clone()),
            connection,
            data: format!("{base}/data/{}", settings.prefix),
            metadata: format!("{base}/metadata/{}", settings.prefix),
        })
    }

    async fn request<T: Send + 'static>(
        &self,
        method: Method,
        url: String,
        body: Option<Vec<u8>>,
        decode: fn(&[u8]) -> Result<T, Failure>,
    ) -> Result<T, Error> {
        let token = tokio::time::timeout(Duration::from_secs(5), self.token.read())
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(Error::Token)?;
        let replay = if method == Method::GET {
            Replay::ReadOnly
        } else {
            Replay::Once
        };
        let client = self.client.clone();
        self.connection
            .run(replay, move || {
                let mut request = client
                    .request(method.clone(), &url)
                    .header("X-Vault-Token", token.clone());
                if let Some(data) = &body {
                    request = request
                        .header("content-type", "application/json")
                        .body(data.clone());
                }
                let deletion = method == Method::DELETE;
                async move {
                    let mut response = request.send().await?;
                    if deletion && response.status() == StatusCode::NO_CONTENT {
                        return decode(&[]);
                    }
                    if matches!(
                        response.status(),
                        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                    ) {
                        return Err(Failure::Authentication);
                    }
                    Failure::check(&response)?;
                    if response.status() != StatusCode::OK {
                        return Err(Failure::MalformedResponse);
                    }
                    let mut bytes = Vec::new();
                    while let Some(chunk) = response.chunk().await? {
                        if bytes.len() + chunk.len() > 65536 {
                            return Err(Failure::MalformedResponse);
                        }
                        bytes.extend_from_slice(&chunk);
                    }
                    decode(&bytes)
                }
            })
            .await
            .map_err(Error::Upstream)
    }
}

impl Secrets for Store {
    type Error = Error;
    async fn create(&self, id: Uuid, secret: &Secret) -> Result<(), Error> {
        let body = serde_json::to_vec(&Create {
            options: Options { cas: 0 },
            data: secret,
        })
        .map_err(|_| Error::Configuration)?;
        self.request(
            Method::POST,
            format!("{}/{id}", self.data),
            Some(body),
            |bytes| {
                let reply: Envelope<Version> =
                    serde_json::from_slice(bytes).map_err(|_| Failure::MalformedResponse)?;
                if reply.data.version != 1 {
                    return Err(Failure::MalformedResponse);
                }
                Ok(())
            },
        )
        .await
    }
    async fn load(&self, id: Uuid) -> Result<Secret, Error> {
        self.request(Method::GET, format!("{}/{id}", self.data), None, |bytes| {
            let reply: Envelope<Envelope<Secret>> =
                serde_json::from_slice(bytes).map_err(|_| Failure::MalformedResponse)?;
            Ok(reply.data.data)
        })
        .await
    }
    async fn remove(&self, id: Uuid) -> Result<(), Error> {
        self.request(
            Method::DELETE,
            format!("{}/{id}", self.metadata),
            None,
            |bytes| {
                if !bytes.is_empty() {
                    return Err(Failure::MalformedResponse);
                }
                Ok(())
            },
        )
        .await
    }
}
