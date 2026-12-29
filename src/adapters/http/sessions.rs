//! Browser session boundary inside the configured listener.
use crate::{
    adapters::{bootstrap::Role, sqlite::Database},
    application::sessions::{Error, Guest, Session, Sessions, Token},
    session::{ANONYMOUS, Activity, ORDINARY, Requirement},
};
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{Extension, Request},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

const USER: &str = "__Host-ourpanel";
const SECURE_GUEST: &str = "__Host-ourpanel-guest";
const HTTP_GUEST: &str = "ourpanel-http-guest";
const CSRF: &str = "x-csrf-token";
const DOCUMENT: &str = "x-administration-document";
const FORM_LIMIT: usize = 64 * 1024;

pub(super) type Manager = Arc<Sessions<Database>>;

/// Inserted only by the listener after peer, transport and origin checks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Channel {
    LocalHttp,
    LocalHttps,
    RemoteHttps,
    // A separate challenge binding, only on the remote sign-in endpoints.
    RemoteSignIn,
}
impl Channel {
    pub(crate) fn new(role: Role, scheme: &str) -> Option<Self> {
        match (role, scheme) {
            (Role::Lan, "http") => Some(Self::LocalHttp),
            (Role::Lan, "https") => Some(Self::LocalHttps),
            (Role::Remote, "https") => Some(Self::RemoteHttps),
            _ => None,
        }
    }
    fn guest(self) -> Option<(Guest, &'static str)> {
        match self {
            Self::LocalHttp => Some((Guest::Http, HTTP_GUEST)),
            Self::LocalHttps => Some((Guest::Https, SECURE_GUEST)),
            Self::RemoteHttps => None,
            Self::RemoteSignIn => Some((Guest::RemoteSignIn, "__Host-ourpanel-login")),
        }
    }
}

pub(super) fn now() -> Result<u64, StatusCode> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|t| t.as_secs())
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

pub(super) fn status(e: Error) -> StatusCode {
    match e {
        Error::Randomness | Error::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        Error::Unauthorized => StatusCode::UNAUTHORIZED,
        Error::Forbidden | Error::Csrf => StatusCode::FORBIDDEN,
    }
}

fn cookie(name: &'static str, value: Option<&Token>, lifetime: u64) -> CookieJar {
    let mut c = Cookie::build((name, value.map(Token::encode).unwrap_or_default()))
        .path("/")
        .http_only(true)
        .secure(name != HTTP_GUEST)
        .same_site(SameSite::Lax)
        .max_age(time::Duration::seconds(lifetime as i64))
        .build();
    if value.is_none() {
        c.make_removal();
    }
    CookieJar::new().add(c)
}

pub fn authenticated_cookie(token: Option<&Token>) -> CookieJar {
    cookie(USER, token, ORDINARY)
}

const PANEL: &str = "__Host-ourpanel-panel";

pub(super) fn panel_cookie(token: Option<&Token>) -> CookieJar {
    cookie(PANEL, token, 365 * 86400)
}

pub(super) fn supplied_panel(headers: &HeaderMap) -> Result<Option<Token>, StatusCode> {
    supplied_cookie(headers, PANEL)
}

fn supplied_cookie(headers: &HeaderMap, name: &str) -> Result<Option<Token>, StatusCode> {
    // A cookie jar merges duplicate names. Reject ambiguity before selecting a session.
    let mut found = None;
    for line in headers.get_all(header::COOKIE) {
        for pair in line
            .to_str()
            .map_err(|_| StatusCode::BAD_REQUEST)?
            .split(';')
        {
            if let Ok(cookie) = Cookie::parse_encoded(pair.trim().to_owned())
                && cookie.name() == name
            {
                if found.is_some() {
                    return Err(StatusCode::BAD_REQUEST);
                }
                found = Some(Token::parse(cookie.value()).ok_or(StatusCode::BAD_REQUEST)?);
            }
        }
    }
    Ok(found)
}

fn proof(headers: &HeaderMap, name: &str) -> Result<Option<Token>, StatusCode> {
    let mut values = headers.get_all(name).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(StatusCode::FORBIDDEN);
    }
    Token::parse(first.to_str().map_err(|_| StatusCode::FORBIDDEN)?)
        .map(Some)
        .ok_or(StatusCode::FORBIDDEN)
}

async fn mutation_proof(request: &mut Request) -> Result<Option<Token>, StatusCode> {
    if matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) {
        return Ok(None);
    }
    // The listener has validated the value when present. Mutations must have one.
    if !request.headers().contains_key(header::ORIGIN) {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut supplied = proof(request.headers(), CSRF)?;
    let form = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| {
            v.trim()
                .eq_ignore_ascii_case("application/x-www-form-urlencoded")
        });
    // Buffer small scripted mutations before reading session grants too. A slow
    // JSON upload must not extend an authorization snapshot past revocation.
    if form || supplied.is_some() {
        let limit = if !form && request.uri().path() == "/album/upload" {
            super::album::LIMIT
        } else {
            FORM_LIMIT
        };
        let body = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            to_bytes(std::mem::take(request.body_mut()), limit),
        )
        .await
        .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
        if !form {
            *request.body_mut() = Body::from(body);
            return Ok(supplied);
        }
        let mut fields = url::form_urlencoded::Serializer::new(String::new());
        for (key, value) in url::form_urlencoded::parse(&body) {
            if key == "_csrf" {
                if supplied.is_some() {
                    return Err(StatusCode::FORBIDDEN);
                }
                supplied = Some(Token::parse(&value).ok_or(StatusCode::FORBIDDEN)?);
            } else {
                fields.append_pair(&key, &value);
            }
        }
        request.headers_mut().remove(header::CONTENT_LENGTH);
        *request.body_mut() = Body::from(fields.finish());
    }
    supplied.map(Some).ok_or(StatusCode::FORBIDDEN)
}

pub(super) struct Browser {
    session: Session,
    document: Option<Token>,
    channel: Channel,
    cookie: Token,
}

impl Browser {
    pub(super) fn signed_in(&self) -> bool {
        self.session.account().is_some()
    }

    pub(super) async fn recheck(
        &self,
        manager: &Manager,
        required: Requirement,
    ) -> Result<(), StatusCode> {
        let at = now()?;
        let current = manager
            .authenticated(&self.cookie, at)
            .await
            .map_err(status)?;
        if current.account() != self.session.account() {
            return Err(StatusCode::UNAUTHORIZED);
        }
        manager
            .authorize(&current, required, self.document.as_ref(), at)
            .map_err(status)
    }
}

pub(super) async fn identify(
    manager: &Manager,
    channel: Channel,
    headers: &HeaderMap,
    now: u64,
) -> Result<Browser, StatusCode> {
    let document = proof(headers, DOCUMENT)?;
    if channel != Channel::LocalHttp
        && let Some(cookie) = supplied_cookie(headers, USER)?
    {
        match manager.authenticated(&cookie, now).await {
            Ok(session) => {
                return Ok(Browser {
                    session,
                    document,
                    channel,
                    cookie,
                });
            }
            Err(Error::Unauthorized)
                if matches!(channel, Channel::LocalHttps | Channel::RemoteSignIn) => {}
            Err(e) => return Err(status(e)),
        }
    }
    let (transport, name) = channel.guest().ok_or(StatusCode::UNAUTHORIZED)?;
    let cookie = supplied_cookie(headers, name)?.ok_or(StatusCode::UNAUTHORIZED)?;
    let session = manager.guest(&cookie, transport, now).map_err(status)?;
    Ok(Browser {
        session,
        document,
        channel,
        cookie,
    })
}

fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Apply inside the listener boundary. Missing transport evidence fails closed.
pub fn protect(router: Router, manager: Manager, requirement: Requirement) -> Router {
    router.layer(middleware::from_fn(
        move |mut request: Request, next: Next| {
            let manager = manager.clone();
            async move {
                let channel = *request
                    .extensions()
                    .get::<Channel>()
                    .ok_or(StatusCode::FORBIDDEN)?;
                if channel == Channel::LocalHttp && requirement != Requirement::Dashboard {
                    return Err(StatusCode::FORBIDDEN);
                }
                // Do not carry an authenticated snapshot across a slow form upload.
                let supplied = mutation_proof(&mut request).await?;
                let browser = identify(&manager, channel, request.headers(), now()?).await?;
                if let Some(token) = supplied {
                    browser.session.check_csrf(&token).map_err(status)?;
                }
                manager
                    .authorize(
                        &browser.session,
                        requirement,
                        browser.document.as_ref(),
                        now()?,
                    )
                    .map_err(status)?;
                request.extensions_mut().insert(browser.session.clone());
                request.extensions_mut().insert(Arc::new(browser));
                Ok(no_store(next.run(request).await))
            }
        },
    ))
}

async fn csrf(
    manager: Manager,
    channel: Channel,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let at = now()?;
    let response = match identify(&manager, channel, &headers, at).await {
        Ok(browser) => browser.session.csrf().into_response(),
        Err(StatusCode::UNAUTHORIZED) => {
            let (transport, name) = channel.guest().ok_or(StatusCode::UNAUTHORIZED)?;
            let issued = manager.anonymous(transport, at).map_err(status)?;
            (cookie(name, Some(&issued.cookie), ANONYMOUS), issued.csrf).into_response()
        }
        Err(e) => return Err(e),
    };
    Ok(no_store(response))
}

fn activity(manager: Manager, kind: Activity) -> Router {
    let requirement = if kind == Activity::Administration {
        Requirement::Users
    } else {
        Requirement::Dashboard
    };
    let route = post({
        let manager = manager.clone();
        move |Extension(browser): Extension<Arc<Browser>>| async move {
            manager
                .activity(&browser.session, kind, browser.document.as_ref(), now()?)
                .await
                .map_err(status)?;
            let jar = if browser.session.account().is_some() {
                authenticated_cookie(Some(&browser.cookie))
            } else {
                let (_, name) = browser.channel.guest().ok_or(StatusCode::FORBIDDEN)?;
                cookie(name, Some(&browser.cookie), ANONYMOUS)
            };
            Ok::<_, StatusCode>((StatusCode::NO_CONTENT, jar))
        }
    });
    let path = if kind == Activity::Administration {
        "/session/administrative-activity"
    } else {
        "/session/activity"
    };
    protect(Router::new().route(path, route), manager, requirement)
}

/// Compose only with a configured, initialized installation. The synthetic
/// preview deliberately has no session endpoints or database dependency.
pub fn routes(manager: Manager) -> Router {
    Router::new()
        .merge(activity(manager.clone(), Activity::Interaction))
        .merge(activity(manager.clone(), Activity::Administration))
        .route(
            "/session/csrf",
            get(
                move |Extension(channel): Extension<Channel>, headers: HeaderMap| {
                    csrf(manager, channel, headers)
                },
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_never_accepts_http_or_anonymous_fallback() {
        let plain = Channel::new(Role::Remote, "http");
        let secure = Channel::new(Role::Remote, "https").unwrap();

        assert_eq!((plain.is_none(), secure.guest().is_none()), (true, true));
    }
}
