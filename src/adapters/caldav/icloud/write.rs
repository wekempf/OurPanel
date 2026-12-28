use super::*;
use crate::adapters::{
    caldav::{CAL, DAV, document, href, one, properties, responses, scalar},
    ical::edit::fingerprint,
};
use reqwest::header::{HeaderValue, IF_MATCH, IF_NONE_MATCH};

#[derive(Default, Clone, Copy, serde::Serialize)]
pub(crate) struct Access {
    pub create: bool,
    pub edit: bool,
    pub delete: bool,
}
pub(crate) enum WriteResult {
    Saved,
    Conflict,
    Forbidden,
    Unknown,
}
pub(crate) struct Object {
    endpoint: Endpoint,
    tag: Option<HeaderValue>,
    pub data: String,
}
fn member(collection: &Endpoint, href: &str) -> Result<Endpoint, Failure> {
    let url = collection.resolve(href)?;
    let root = collection.0.path();
    let file = url
        .0
        .path()
        .strip_prefix(root)
        .ok_or(Failure::Configuration)?;
    if !root.ends_with('/')
        || collection.0.origin() != url.0.origin()
        || file.is_empty()
        || file.contains(['/', '%'])
    {
        return Err(Failure::Configuration);
    }
    Ok(url)
}
impl ICloud {
    pub(crate) async fn access(
        &self,
        login: &Credentials,
        reference: &str,
    ) -> Result<Access, outbound::Error> {
        let endpoint = Endpoint::root()
            .resolve(reference)
            .map_err(outbound::Error::Upstream)?;
        self.request(login, endpoint, Request::Privileges, |base, bytes| {
            let invalid = |_| Failure::MalformedResponse;
            let doc = document(bytes).map_err(invalid)?;
            let records = responses(&doc).map_err(invalid)?;
            let [record] = records.as_slice() else {
                return Err(Failure::MalformedResponse);
            };
            if base.resolve(&href(*record).map_err(invalid)?)?.0 != base.0 {
                return Err(Failure::MalformedResponse);
            }
            let props = properties(*record).map_err(invalid)?;
            let Ok(set) = one(&props, DAV, "current-user-privilege-set") else {
                return Ok(Access::default());
            };
            let has = |name: &str| {
                set.children()
                    .filter(|n| n.has_tag_name((DAV, "privilege")))
                    .any(|p| p.children().any(|n| n.has_tag_name((DAV, name))))
            };
            let all = has("all") || has("write");
            Ok(Access {
                create: all || has("bind"),
                edit: all || has("write-content"),
                delete: all || has("unbind"),
            })
        })
        .await
    }
    pub(crate) fn new_object(&self, reference: &str, uid: uuid::Uuid) -> Result<Object, Failure> {
        let base = Endpoint::root().resolve(reference)?;
        Ok(Object {
            endpoint: member(&base, &format!("{uid}.ics"))?,
            tag: None,
            data: String::new(),
        })
    }
    pub(crate) async fn object(
        &self,
        login: &Credentials,
        reference: &str,
        window: &Window,
        version: String,
    ) -> Result<Option<Object>, outbound::Error> {
        let endpoint = Endpoint::root()
            .resolve(reference)
            .map_err(outbound::Error::Upstream)?;
        let reference = reference.to_owned();
        self.request(
            login,
            endpoint,
            Request::Report(query(window)),
            move |base, bytes| {
                let invalid = |_| Failure::MalformedResponse;
                let doc = document(bytes).map_err(invalid)?;
                let mut found = None;
                for record in responses(&doc).map_err(invalid)? {
                    let props = properties(record).map_err(invalid)?;
                    let data = scalar(
                        one(&props, CAL, "calendar-data").map_err(invalid)?,
                        crate::adapters::ical::MAX_BYTES,
                    )
                    .map_err(invalid)?;
                    if fingerprint(&reference, &data) != version {
                        continue;
                    }
                    let tag = scalar(one(&props, DAV, "getetag").map_err(invalid)?, 512)
                        .map_err(invalid)?;
                    if found.is_some()
                        || tag.len() < 2
                        || !tag.starts_with('"')
                        || !tag.ends_with('"')
                        || tag[1..tag.len() - 1].contains('"')
                    {
                        return Err(Failure::MalformedResponse);
                    }
                    let tag =
                        HeaderValue::from_str(&tag).map_err(|_| Failure::MalformedResponse)?;
                    found = Some(Object {
                        endpoint: member(base, &href(record).map_err(invalid)?)?,
                        tag: Some(tag),
                        data,
                    });
                }
                Ok(found)
            },
        )
        .await
    }
    pub(crate) async fn save(
        &self,
        login: &Credentials,
        object: Object,
        body: Option<String>,
    ) -> WriteResult {
        let client = self.client.clone();
        let login = login.0.clone();
        self.connection
            .run(Replay::Once, move || {
                let url = object.endpoint.0.clone();
                let request = match &body {
                    Some(text) => client
                        .put(url)
                        .header(CONTENT_TYPE, "text/calendar; charset=utf-8")
                        .body(text.clone()),
                    None => client.delete(url),
                }
                .basic_auth(&login.account, Some(&login.password));
                let request = match &object.tag {
                    Some(tag) => request.header(IF_MATCH, tag.clone()),
                    None => request.header(IF_NONE_MATCH, "*"),
                };
                async move {
                    let response = request.send().await?;
                    match response.status().as_u16() {
                        200 | 201 | 204 => Ok(WriteResult::Saved),
                        404 | 409 | 412 => Ok(WriteResult::Conflict),
                        401 | 403 | 405 => Ok(WriteResult::Forbidden),
                        _ => {
                            Failure::check(&response)?;
                            Ok(WriteResult::Unknown)
                        }
                    }
                }
            })
            .await
            .unwrap_or(WriteResult::Unknown)
    }
}
