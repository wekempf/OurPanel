use super::Attempt;
use fake::Fake;

#[test]
fn attempts_expire_after_fifteen_minutes_and_fail_closed_on_clock_rollback() {
    let attempt = Attempt {
        started: 10,
        origin: 12_usize.fake(),
        registration: None,
    };

    let live = [9, 10, 909, 910].map(|now| attempt.live(now));

    assert_eq!(live, [false, true, true, false]);
}
