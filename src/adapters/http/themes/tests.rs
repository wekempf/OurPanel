use super::{should_refresh, valid_id};
use std::time::Duration;

#[test]
fn package_ids_cannot_replace_the_default_or_introduce_path_components() {
    for id in [
        "default",
        "",
        "../outside",
        "a/b",
        "a\\b",
        "%2e%2e",
        &"a".repeat(65),
    ] {
        assert!(!valid_id(id), "{id}");
    }
}

#[test]
fn settings_reuses_the_catalog_until_five_minutes_have_elapsed() {
    let before = should_refresh(true, Duration::from_millis(299_999), false);
    let at_boundary = should_refresh(true, Duration::from_secs(300), false);

    assert_eq!((before, at_boundary), (false, true));
}

#[test]
fn ordinary_page_load_does_not_rescan_an_old_catalog() {
    let refresh = should_refresh(false, Duration::from_secs(3600), false);

    assert!(!refresh);
}

#[test]
fn missing_theme_triggers_a_scan_even_after_a_recent_refresh() {
    let refresh = should_refresh(false, Duration::ZERO, true);

    assert!(refresh);
}
