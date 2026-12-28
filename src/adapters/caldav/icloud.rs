use super::{
    Discovery, LIST_CALENDARS, MAX_RESPONSE_BYTES, Resources, calendars, query, resources,
};
use crate::{
    adapters::outbound::{self, Connection, Failure, Replay},
    calendar::Window,
};
use reqwest::{Client, ClientBuilder, Method, StatusCode, header::CONTENT_TYPE};
use std::{collections::HashSet, sync::Arc};
use url::Url;

const ROOT: &str = "https://caldav.icloud.com/";

#[derive(Clone)]
pub struct Credentials(Arc<Login>);

struct Login {
    account: String,
    password: String,
}

impl Credentials {
    pub fn new(account: String, password: String) -> Result<Self, Failure> {
        if account.is_empty()
            || account.len() > 512
            || account.contains(':')
            || account.chars().any(char::is_control)
            || password.is_empty()
            || password.len() > 1024
            || password.chars().any(char::is_control)
        {
            return Err(Failure::Configuration);
        }
        Ok(Self(Arc::new(Login { account, password })))
    }
}

pub struct Collection {
    pub name: String,
    endpoint: Endpoint,
}

impl Collection {
    /// Private connection metadata; never use as a browser-visible identifier.
    pub fn reference(&self) -> &str {
        self.endpoint.0.as_str()
    }
}

#[derive(Clone)]
struct Endpoint(Url);

impl Endpoint {
    fn root() -> Self {
        Self(Url::parse(ROOT).expect("fixed CalDAV origin"))
    }

    fn resolve(&self, href: &str) -> Result<Self, Failure> {
        if href.is_empty()
            || href.len() > 4096
            || href.contains('\\')
            || href.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(Failure::Configuration);
        }
        let url = self.0.join(href).map_err(|_| Failure::Configuration)?;
        let host = url.host_str().ok_or(Failure::Configuration)?;
        let numbered = host
            .strip_prefix('p')
            .and_then(|s| s.strip_suffix("-caldav.icloud.com"))
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
        if url.scheme() != "https"
            || url.port_or_known_default() != Some(443)
            || !(host == "caldav.icloud.com" || numbered)
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.query().is_some()
            || url.as_str().len() > 4096
        {
            return Err(Failure::Configuration);
        }
        Ok(Self(url))
    }
}

#[derive(Clone)]
pub struct ICloud {
    client: Client,
    connection: Connection,
}

pub(super) mod write;
enum Request {
    Privileges,
    Property(Discovery),
    List,
    Report(String),
}

impl ICloud {
    /// Supply a trusted client builder for TLS and DNS configuration. Always
    /// enforce HTTPS and the shared no-redirect, no-automatic-retry policy.
    pub fn new(connection: Connection, builder: ClientBuilder) -> Result<Self, Failure> {
        let client = outbound::client_with(builder.https_only(true))?;
        Ok(Self { client, connection })
    }

    async fn request<T: Send + 'static>(
        &self,
        credentials: &Credentials,
        endpoint: Endpoint,
        request: Request,
        decode: impl Fn(&Endpoint, &[u8]) -> Result<T, Failure> + Clone + Send + 'static,
    ) -> Result<T, outbound::Error> {
        let (method, depth, body) = match request {
            Request::Privileges => (
                "PROPFIND",
                "0",
                r#"<propfind xmlns="DAV:"><prop><current-user-privilege-set/></prop></propfind>"#
                    .to_owned(),
            ),
            Request::Property(step) => ("PROPFIND", "0", step.request().to_owned()),
            Request::List => ("PROPFIND", "1", LIST_CALENDARS.to_owned()),
            Request::Report(xml) => ("REPORT", "1", xml),
        };
        let method = Method::from_bytes(method.as_bytes()).expect("fixed DAV method");
        let depth = reqwest::header::HeaderValue::from_static(depth);
        let client = self.client.clone();
        let login = credentials.0.clone();
        self.connection
            .run(Replay::ReadOnly, move || {
                let request = client
                    .request(method.clone(), endpoint.0.clone())
                    .basic_auth(&login.account, Some(&login.password))
                    .header(CONTENT_TYPE, "application/xml; charset=utf-8")
                    .header("Depth", depth.clone())
                    .body(body.clone());
                let endpoint = endpoint.clone();
                let decode = decode.clone();
                async move {
                    let mut response = request.send().await?;
                    if matches!(
                        response.status(),
                        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                    ) {
                        return Err(Failure::Authentication);
                    }
                    Failure::check(&response)?;
                    if response.status() != StatusCode::MULTI_STATUS
                        || response
                            .content_length()
                            .is_some_and(|n| n > MAX_RESPONSE_BYTES as u64)
                    {
                        return Err(Failure::MalformedResponse);
                    }
                    let mut bytes = Vec::new();
                    while let Some(chunk) = response.chunk().await? {
                        if chunk.len() > MAX_RESPONSE_BYTES - bytes.len() {
                            return Err(Failure::MalformedResponse);
                        }
                        bytes.extend_from_slice(&chunk);
                    }
                    decode(&endpoint, &bytes)
                }
            })
            .await
    }

    pub async fn discover(
        &self,
        credentials: &Credentials,
    ) -> Result<Vec<Collection>, outbound::Error> {
        let mut endpoint = Endpoint::root();
        for step in [Discovery::Principal, Discovery::CalendarHome] {
            endpoint = self
                .request(
                    credentials,
                    endpoint,
                    Request::Property(step),
                    move |base, bytes| {
                        let href = step.parse(bytes).map_err(|_| Failure::MalformedResponse)?;
                        base.resolve(&href)
                    },
                )
                .await?;
        }
        self.request(credentials, endpoint, Request::List, |base, bytes| {
            let mut seen = HashSet::new();
            calendars(bytes)
                .map_err(|_| Failure::MalformedResponse)?
                .into_iter()
                .map(|item| {
                    let endpoint = base.resolve(&item.href)?;
                    if !seen.insert(endpoint.0.clone()) {
                        return Err(Failure::MalformedResponse);
                    }
                    Ok(Collection {
                        name: item.name,
                        endpoint,
                    })
                })
                .collect()
        })
        .await
    }

    /// Revalidate stored metadata too, not just fresh discovery results.
    pub async fn read(
        &self,
        credentials: &Credentials,
        reference: &str,
        window: &Window,
    ) -> Result<Resources, outbound::Error> {
        let endpoint = Endpoint::root()
            .resolve(reference)
            .map_err(outbound::Error::Upstream)?;
        self.request(
            credentials,
            endpoint,
            Request::Report(query(window)),
            |_, bytes| resources(bytes).map_err(|_| Failure::MalformedResponse),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_collections_resolve_against_the_discovered_shard() {
        let home = Endpoint::root()
            .resolve("https://p01-caldav.icloud.com:443/calendars/")
            .unwrap();

        let selected = home.resolve("family/").unwrap();

        assert_eq!(
            selected.0.as_str(),
            "https://p01-caldav.icloud.com/calendars/family/"
        );
    }

    #[test]
    fn only_approved_https_destinations_can_receive_credentials() {
        for reference in [
            "http://caldav.icloud.com/",
            "https://caldav.icloud.com:444/",
            "//caldav.icloud.com.example.test/",
            "//other.icloud.com/",
            "//p-caldav.icloud.com/",
            "//p1a-caldav.icloud.com/",
            "//user@caldav.icloud.com/",
            "//127.0.0.1/",
            "/calendar/#fragment",
            "/calendar/?query",
        ] {
            let rejected = Endpoint::root().resolve(reference).err();

            assert_eq!(rejected, Some(Failure::Configuration), "{reference}");
        }
    }
}
