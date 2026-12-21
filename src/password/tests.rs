use super::*;
use fake::Fake;

#[test]
fn normalization_preserves_case_and_spaces_and_counts_composed_characters() {
    let password = Password::parse(" E\u{301}abcDe ").unwrap();

    assert_eq!(
        (password.text(), Policy::default().check(&password, false)),
        (" ÉabcDe ", Ok(()))
    );
}

#[test]
fn policy_checks_the_length_after_normalization() {
    let short = Password::parse("e\u{301}123456").unwrap();

    assert_eq!(
        Policy::default().check(&short, false),
        Err(Violation::Length)
    );
}

#[test]
fn minimum_and_maximum_are_code_points_not_utf8_bytes() {
    let longest = Password::parse(&"🦊".repeat(128)).unwrap();
    let policy = Policy::default().with_minimum(128).unwrap();

    assert_eq!(policy.check(&longest, false), Ok(()));
}

#[test]
fn reject_oversize_passwords_before_expensive_work() {
    for text in ["x".repeat(129), "é".repeat(2049)] {
        assert!(matches!(Password::parse(&text), Err(Violation::Length)));
    }
}

#[test]
fn unsupported_minimums_are_rejected() {
    assert_eq!(
        [7, 129].map(|n| Policy::default().with_minimum(n)),
        [Err(Violation::Length); 2]
    );
}

#[test]
fn composition_recognizes_unicode_letters_decimal_digits_and_symbols_but_not_spaces() {
    let policy = Policy {
        uppercase: true,
        lowercase: true,
        digit: true,
        special: true,
        ..Policy::default()
    };

    let results = ["Äé١🙂    ", "Äé١     ", "Äé½!    ", "ÄÄ١!    ", "éé١!    "]
        .map(|text| policy.check(&Password::parse(text).unwrap(), false));

    assert_eq!(
        results,
        [
            Ok(()),
            Err(Violation::Special),
            Err(Violation::Digit),
            Err(Violation::Lowercase),
            Err(Violation::Uppercase)
        ]
    );
}

#[test]
fn blocklist_defaults_on_and_can_be_disabled() {
    let value = Password::parse(&16_usize.fake::<String>()).unwrap();
    let mut policy = Policy::default();

    let blocked = policy.check(&value, true);
    policy.reject_common = false;

    assert_eq!(
        (blocked, policy.check(&value, true)),
        (Err(Violation::Common), Ok(()))
    );
}

#[test]
fn consecutive_failures_escalate_and_cap_at_fifteen_minutes() {
    let now = (10000_i64..100000).fake();

    let delays =
        [1, 2, 3, 4, 5, 6, 7, 8, 9].map(|count| Failures { count, last: now }.remaining(now));

    assert_eq!(delays, [0, 0, 0, 30, 60, 120, 300, 900, 900]);
}

#[test]
fn delay_and_failure_history_expire_independently() {
    let prior = Failures { count: 4, last: 10 };

    let delays = [39, 40].map(|now| prior.remaining(now));
    let counts = [1809, 1810].map(|now| Failures::next(Some(prior), now).count);

    assert_eq!((delays, counts), ([1, 0], [5, 1]));
}
