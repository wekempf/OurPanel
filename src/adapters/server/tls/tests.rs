use super::{CertificateEvent::*, Duration, warning};

#[test]
fn expiry_escalates_at_each_boundary() {
    let threshold = Duration::from_hours(30 * 24);
    let remaining = [
        threshold + Duration::from_secs(1),
        threshold,
        Duration::from_hours(7 * 24),
        Duration::from_hours(24),
        Duration::ZERO,
    ];

    let levels = remaining.map(|time| warning(time, threshold));

    assert_eq!(
        levels,
        [
            None,
            Some(Warning),
            Some(Urgent),
            Some(Critical),
            Some(Expired)
        ]
    );
}

#[test]
fn short_configured_warning_does_not_suppress_urgent_expiry() {
    let threshold = Duration::from_hours(1);

    let level = warning(Duration::from_hours(48), threshold);

    assert_eq!(level, Some(Urgent));
}
