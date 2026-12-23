use super::*;
use fake::Fake;
use jiff::{civil::date, tz::TimeZone};

#[test]
fn principal_uses_the_successful_property_not_a_failed_or_foreign_one() {
    let xml = br#"<multistatus xmlns="DAV:"><response><href>/</href>
      <propstat><prop><current-user-principal><href>/missing</href></current-user-principal>
      </prop><status>HTTP/1.1 404 Not Found</status></propstat>
      <propstat><prop><current-user-principal xmlns="other"><href>/wrong</href></current-user-principal>
      <current-user-principal><href>/people/a%20b/</href></current-user-principal></prop>
      <status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#;

    let principal = Discovery::Principal.parse(xml);

    assert_eq!(principal.as_deref(), Ok("/people/a%20b/"));
}

#[test]
fn calendar_home_requires_an_unambiguous_dav_href() {
    let xml = br#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
      <d:response><d:href>/principal/</d:href><d:propstat><d:prop>
      <c:calendar-home-set><d:href>/first/</d:href><d:href>/second/</d:href></c:calendar-home-set>
      </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"#;

    let home = Discovery::CalendarHome.parse(xml);

    assert_eq!(home, Err(Error::Ambiguous));
}

#[test]
fn lists_event_calendars_but_not_the_parent_or_task_only_collections() {
    let xml = br#"<multistatus xmlns="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
      <response><href>/home/</href><propstat><prop><resourcetype><collection/></resourcetype></prop>
      <status>HTTP/1.1 200 OK</status></propstat></response>
      <response><href>/home/tasks/</href><propstat><prop><resourcetype><collection/><c:calendar/></resourcetype>
      <c:supported-calendar-component-set><c:comp name="VTODO"/></c:supported-calendar-component-set>
      </prop><status>HTTP/1.1 200 OK</status></propstat></response>
      <response><href>/home/events/</href><propstat><prop><resourcetype><collection/><c:calendar/></resourcetype>
      <displayname>Work &amp; play</displayname></prop><status>HTTP/1.1 200 OK</status></propstat></response>
      </multistatus>"#;

    let found = calendars(xml).unwrap();
    let entries = found
        .iter()
        .map(|c| (c.href.as_str(), c.name.as_str()))
        .collect::<Vec<_>>();

    assert_eq!(entries, [("/home/events/", "Work & play")]);
}

#[test]
fn a_failed_report_member_cannot_erase_a_successful_sibling() {
    let uid: String = 12_usize.fake();
    let xml = format!(
        r#"<multistatus xmlns="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
      <response><href>/a.ics</href><propstat><prop><c:calendar-data>BEGIN:VCALENDAR&#13;&#10;BEGIN:VEVENT&#13;&#10;UID:{uid}&#13;&#10;DTSTART;VALUE=DATE:20260101&#13;&#10;SUMMARY:Tea &amp; cake&#13;&#10;END:VEVENT&#13;&#10;END:VCALENDAR</c:calendar-data></prop><status>HTTP/1.1 200 OK</status></propstat></response>
      <response><href>/b.ics</href><status>HTTP/1.1 503 Unavailable</status></response>
      </multistatus>"#
    );
    let window = Window::new(date(2026, 1, 1)..date(2026, 1, 2), &TimeZone::UTC).unwrap();

    let report = resources(xml.as_bytes()).unwrap();
    let titles = report
        .calendars
        .iter()
        .flat_map(|data| crate::adapters::ical::normalize(data, &window).events)
        .map(|event| event.title)
        .collect::<Vec<_>>();

    assert_eq!(
        (report.incomplete, titles),
        (true, vec!["Tea & cake".to_owned()])
    );
}

#[test]
fn an_empty_multistatus_is_a_successful_empty_report() {
    let report = resources(br#"<multistatus xmlns="DAV:"/>"#).unwrap();

    assert_eq!((report.incomplete, report.calendars.len()), (false, 0));
}

#[test]
fn a_truncated_or_wrong_namespace_response_is_not_an_empty_report() {
    for (xml, expected) in [
        (r#"<multistatus xmlns="DAV:">"#, Error::InvalidXml),
        (r#"<multistatus xmlns="other"/>"#, Error::InvalidResponse),
    ] {
        let failure = resources(xml.as_bytes()).err();

        assert_eq!(failure, Some(expected));
    }
}

#[test]
fn dtds_are_rejected_even_without_entity_references() {
    let xml = br#"<!DOCTYPE multistatus><multistatus xmlns="DAV:"/>"#;

    let failure = resources(xml).err();

    assert_eq!(failure, Some(Error::InvalidXml));
}

#[test]
fn response_size_is_checked_before_xml_parsing() {
    let oversized = vec![0; MAX_RESPONSE_BYTES + 1];

    let failure = resources(&oversized).err();

    assert_eq!(failure, Some(Error::TooLarge));
}

#[test]
fn report_uses_exclusive_utc_boundaries_across_a_short_local_day() {
    let zone = TimeZone::get("America/New_York").unwrap();
    let window = Window::new(date(2026, 3, 8)..date(2026, 3, 9), &zone).unwrap();

    let request = query(&window);
    let doc = Document::parse(&request).unwrap();
    let range = doc
        .descendants()
        .find(|node| node.has_tag_name((CAL, "time-range")))
        .unwrap();

    assert_eq!(
        (range.attribute("start"), range.attribute("end")),
        (Some("20260308T050000Z"), Some("20260309T040000Z"))
    );
}
