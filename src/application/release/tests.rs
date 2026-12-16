use super::*;

#[derive(Debug, PartialEq)]
struct Calendar {
    sync: Release<Sync>,
}

#[derive(Debug, PartialEq)]
struct Sync;

#[test]
fn disabling_a_parent_suppresses_its_enabled_child() {
    let calendar = Calendar {
        sync: Release::Enabled(Sync),
    };

    let decision = Release::resolve(false, calendar);

    assert_eq!(decision, Release::Disabled);
}

#[test]
fn enabling_a_parent_preserves_a_disabled_child() {
    let calendar = Calendar {
        sync: Release::Disabled,
    };

    let decision = Release::resolve(true, calendar);

    assert_eq!(
        decision,
        Release::Enabled(Calendar {
            sync: Release::Disabled
        })
    );
}
