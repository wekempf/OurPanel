use super::*;
use crate::identity::{Role, State};
use fake::Fake;

#[test]
fn expiration_is_exclusive_and_rejects_future_activity() {
    let last = (1_u64..1000000).fake();

    let observed =
        [last - 1, last, last + 7_775_999, last + 7_776_000].map(|time| live(last, time, ORDINARY));

    assert_eq!(observed, [false, true, true, false]);
}

#[test]
fn anonymous_sessions_expire_after_a_day() {
    let last = (0_u64..1000000).fake();

    assert_eq!(
        [86399, 86400].map(|age| live(last, last + age, ANONYMOUS)),
        [true, false]
    );
}

#[test]
fn elevation_defaults_to_two_minutes_and_cannot_exceed_fifteen() {
    let mut grants = Grants::default();
    let now = (0_u64..1000000).fake();
    grants.elevate(now);

    let default = [119, 120].map(|age| grants.elevated(ElevationPolicy::default(), now + age));
    let longest =
        [899, 900].map(|age| grants.elevated(ElevationPolicy::minutes(15).unwrap(), now + age));

    assert_eq!(
        (default, longest, ElevationPolicy::minutes(16)),
        ([true, false], [true, false], None)
    );
}

#[test]
fn zero_requires_the_same_document_and_preserves_the_idle_deadline() {
    let policy = ElevationPolicy::minutes(0).unwrap();
    let mut grants = Grants::default();
    let now = (0_u64..1000000).fake();
    grants.elevate(now);

    let access = [(119, true), (119, false), (120, true)]
        .map(|(age, proof)| grants.access(Membership::ACTIVE_ADMIN, policy, now + age, proof));

    assert_eq!(
        access,
        [
            Some(Access::ElevatedAdministrator),
            Some(Access::SignedIn),
            Some(Access::SignedIn)
        ]
    );
}

#[test]
fn even_a_current_grant_cannot_elevate_a_demoted_or_disabled_user() {
    let mut grants = Grants::default();
    let now = (0_u64..1000000).fake();
    grants.elevate(now);

    let access = [
        Membership {
            role: Role::Member,
            state: State::Active,
        },
        Membership {
            role: Role::Administrator,
            state: State::Disabled,
        },
    ]
    .map(|m| grants.access(m, ElevationPolicy::default(), now, true));

    assert_eq!(access, [Some(Access::SignedIn), None]);
}

#[test]
fn fresh_personal_authentication_is_neither_administration_nor_renewed_by_it() {
    let mut grants = Grants::default();
    let now = (0_u64..1000000).fake();
    grants.reauthenticate(now);

    let elevated = grants.elevated(ElevationPolicy::default(), now);
    grants.elevate(now + 299);
    let fresh = [299, 300].map(|age| grants.fresh(now + age));

    assert_eq!((elevated, fresh), (false, [true, false]));
}

#[test]
fn elevated_access_does_not_replace_personal_reauthentication() {
    let access = Access::ElevatedAdministrator;

    let allowed = [
        Requirement::Account,
        Requirement::FreshAccount,
        Requirement::Installation,
    ]
    .map(|r| r.allowed(access, false));

    assert_eq!(allowed, [true, false, true]);
}

#[test]
fn personal_reauthentication_does_not_unlock_administration() {
    let access = Access::SignedIn;

    let allowed = [
        Requirement::FreshAccount,
        Requirement::Users,
        Requirement::Installation,
        Requirement::Integrations,
    ]
    .map(|r| r.allowed(access, true));

    assert_eq!(allowed, [true, false, false, false]);
}
