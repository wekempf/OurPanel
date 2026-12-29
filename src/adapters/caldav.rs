//! CalDAV wire format. All returned hrefs are untrusted references,
//! not authorization to contact another server.
use crate::calendar::Window;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::HashSet;

mod icloud;
pub(crate) use icloud::write::{Access, WriteResult};
pub use icloud::{Collection, Credentials, ICloud};

#[cfg(test)]
mod tests;

const DAV: &str = "DAV:";
const CAL: &str = "urn:ietf:params:xml:ns:caldav";
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_NODES: u32 = 50_000;
const MAX_RESPONSES: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    InvalidXml,
    InvalidResponse,
    MissingProperty,
    Ambiguous,
}

/// Private provider values deliberately have no Debug implementation.
pub struct Calendar {
    pub href: String,
    pub name: String,
}

pub struct Resources {
    pub calendars: Vec<String>,
    pub incomplete: bool,
}

#[derive(Clone, Copy)]
pub enum Discovery {
    Principal,
    CalendarHome,
}

impl Discovery {
    /// Depth-zero PROPFIND body.
    pub fn request(self) -> &'static str {
        match self {
            Self::Principal => {
                r#"<propfind xmlns="DAV:"><prop><current-user-principal/></prop></propfind>"#
            }
            Self::CalendarHome => {
                r#"<propfind xmlns="DAV:"><prop><calendar-home-set xmlns="urn:ietf:params:xml:ns:caldav"/></prop></propfind>"#
            }
        }
    }

    pub fn parse(self, body: &[u8]) -> Result<String, Error> {
        let doc = document(body)?;
        let responses = responses(&doc)?;
        let [response] = responses.as_slice() else {
            return Err(Error::Ambiguous);
        };
        let (ns, name) = match self {
            Self::Principal => (DAV, "current-user-principal"),
            Self::CalendarHome => (CAL, "calendar-home-set"),
        };
        let props = properties(*response)?;
        href(one(&props, ns, name)?)
    }
}

/// Depth-one PROPFIND body for the discovered calendar home.
pub const LIST_CALENDARS: &str = r#"<propfind xmlns="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
<prop><resourcetype/><displayname/><c:supported-calendar-component-set/></prop></propfind>"#;

pub fn calendars(body: &[u8]) -> Result<Vec<Calendar>, Error> {
    let doc = document(body)?;
    let mut found = Vec::new();
    for response in responses(&doc)? {
        let props = properties(response)?;
        let kind = one(&props, DAV, "resourcetype")?;
        if !kind.children().any(|n| n.has_tag_name((CAL, "calendar"))) {
            continue;
        }
        if let Some(supported) = optional(&props, CAL, "supported-calendar-component-set")?
            && !supported
                .children()
                .any(|n| n.has_tag_name((CAL, "comp")) && n.attribute("name") == Some("VEVENT"))
        {
            continue;
        }
        let name = match optional(&props, DAV, "displayname")? {
            Some(node) => scalar(node, 1024)?.trim().to_owned(),
            None => String::new(),
        };
        found.push(Calendar {
            href: href(response)?,
            name,
        });
    }
    Ok(found)
}

/// Depth-one REPORT. Retrieve the original series, not server-expanded copies.
pub fn query(window: &Window) -> String {
    let range = window.instants();
    let start = range.start.strftime("%Y%m%dT%H%M%SZ");
    let end = range.end.strftime("%Y%m%dT%H%M%SZ");
    format!(
        r#"<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
<d:prop><d:getetag/><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR">
<c:comp-filter name="VEVENT"><c:time-range start="{start}" end="{end}"/></c:comp-filter>
</c:comp-filter></c:filter></c:calendar-query>"#
    )
}

pub fn resources(body: &[u8]) -> Result<Resources, Error> {
    let doc = document(body)?;
    let mut result = Resources {
        calendars: Vec::new(),
        incomplete: false,
    };
    for response in responses(&doc)? {
        let data = properties(response)
            .and_then(|props| one(&props, CAL, "calendar-data"))
            .and_then(|node| scalar(node, super::ical::MAX_BYTES));
        match data {
            Ok(value) if !value.trim().is_empty() => result.calendars.push(value),
            _ => result.incomplete = true,
        }
    }
    Ok(result)
}

fn document(body: &[u8]) -> Result<Document<'_>, Error> {
    if body.len() > MAX_RESPONSE_BYTES {
        return Err(Error::TooLarge);
    }
    let xml = str::from_utf8(body).map_err(|_| Error::InvalidXml)?;
    Document::parse_with_options(
        xml,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_NODES,
            entity_resolver: None,
        },
    )
    .map_err(|_| Error::InvalidXml)
}

type Element<'a> = Node<'a, 'a>;

fn responses<'a>(doc: &'a Document<'a>) -> Result<Vec<Element<'a>>, Error> {
    let root = doc.root_element();
    if !root.has_tag_name((DAV, "multistatus")) {
        return Err(Error::InvalidResponse);
    }
    let mut seen = HashSet::new();
    let mut responses = Vec::new();
    for child in root.children().filter(Node::is_element) {
        if child.has_tag_name((DAV, "responsedescription")) {
            continue;
        }
        if !child.has_tag_name((DAV, "response")) {
            return Err(Error::InvalidResponse);
        }
        if responses.len() >= MAX_RESPONSES {
            return Err(Error::TooLarge);
        }
        if !seen.insert(href(child)?) {
            return Err(Error::Ambiguous);
        }
        responses.push(child);
    }
    Ok(responses)
}

fn href(node: Element<'_>) -> Result<String, Error> {
    let value = scalar(child(node, DAV, "href")?, 4096)?;
    if value.is_empty() || value.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(Error::InvalidResponse);
    }
    Ok(value)
}

fn scalar(node: Element<'_>, max: usize) -> Result<String, Error> {
    let mut value = String::new();
    for part in node.children() {
        if part.is_element() {
            return Err(Error::InvalidResponse);
        }
        if part.is_text() {
            value.push_str(part.text().unwrap_or_default());
            if value.len() > max {
                return Err(Error::TooLarge);
            }
        }
    }
    Ok(value)
}

fn properties(response: Element<'_>) -> Result<Vec<Element<'_>>, Error> {
    let mut successful = Vec::new();
    for group in response.children().filter(Node::is_element) {
        if group.has_tag_name((DAV, "status")) {
            return Err(Error::InvalidResponse);
        }
        if !group.has_tag_name((DAV, "propstat")) {
            continue;
        }
        let status = scalar(child(group, DAV, "status")?, 256)?;
        let mut parts = status.split_ascii_whitespace();
        if !matches!(parts.next(), Some("HTTP/1.0" | "HTTP/1.1" | "HTTP/2")) {
            return Err(Error::InvalidResponse);
        }
        match parts.next() {
            Some("200") => successful.extend(
                child(group, DAV, "prop")?
                    .children()
                    .filter(Node::is_element),
            ),
            Some("404") => (), // A missing optional property is normal.
            _ => return Err(Error::InvalidResponse),
        }
    }
    Ok(successful)
}

fn child<'a>(node: Element<'a>, ns: &str, name: &str) -> Result<Element<'a>, Error> {
    unique(node.children().filter(|n| n.has_tag_name((ns, name))))?.ok_or(Error::MissingProperty)
}

fn one<'a>(nodes: &[Element<'a>], ns: &str, name: &str) -> Result<Element<'a>, Error> {
    optional(nodes, ns, name)?.ok_or(Error::MissingProperty)
}

fn optional<'a>(nodes: &[Element<'a>], ns: &str, name: &str) -> Result<Option<Element<'a>>, Error> {
    unique(nodes.iter().copied().filter(|n| n.has_tag_name((ns, name))))
}

fn unique<'a>(
    mut matches: impl Iterator<Item = Element<'a>>,
) -> Result<Option<Element<'a>>, Error> {
    let first = matches.next();
    if matches.next().is_some() {
        return Err(Error::Ambiguous);
    }
    Ok(first)
}
