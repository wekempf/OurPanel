use super::*;
use fake::Fake;

#[test]
fn url_segment_is_the_unpadded_url_safe_encoding_of_the_uuid_bytes() {
    let id = AccountId::from_bytes([
        255, 255, 255, 255, 255, 255, 79, 255, 175, 255, 255, 255, 255, 255, 255, 255,
    ])
    .unwrap();

    let encoded = id.url_segment();

    assert_eq!(encoded, "________T_-v_________w");
}

#[test]
fn canonical_segment_restores_the_uuid() {
    let id = AccountId::from_url_segment("VQ6EAOKbQdSnFkRmVUQAAA").unwrap();

    assert_eq!(
        Uuid::from_bytes(id.bytes()).to_string(),
        "550e8400-e29b-41d4-a716-446655440000"
    );
}

#[test]
fn invalid_uuid_and_alternate_encodings_are_rejected() {
    for segment in [
        "",
        "VQ6EAOKbQdSnFkRmVUQAAA==",
        "VQ6EAOKbQdSnFkRmVUQAAB",
        "////////T/+v/////////w",
        "AAAAAAAAAAAAAAAAAAAAAA",
        "VQ6EAOKbEdSnFkRmVUQAAA",
        "VQ6EAOKbQdQnFkRmVUQAAA",
    ] {
        assert!(AccountId::from_url_segment(segment).is_none(), "{segment}");
    }
}

#[test]
fn username_preserves_case_and_permitted_punctuation_at_length_boundaries() {
    for value in [
        "A".into(),
        "Some_1.Name-A".into(),
        32_usize.fake::<String>(),
    ] {
        let username = Username::new(value.clone()).unwrap();

        assert_eq!(username.as_str(), value);
    }
}

#[test]
fn username_rejects_invalid_lengths_and_characters() {
    for value in [
        "",
        "two words",
        "a@b",
        "é",
        "abc\0",
        " a",
        "a/",
        &"x".repeat(33),
    ] {
        let result = Username::new(value.into());

        assert!(matches!(result, Err(InvalidName::Username)), "{value:?}");
    }
}

#[test]
fn display_name_length_is_in_unicode_scalars_not_bytes() {
    let value = "李 é🙂".repeat(20);

    let name = DisplayName::new(value.clone()).unwrap();

    assert_eq!(name.as_str(), value);
}

#[test]
fn display_name_rejects_blank_controls_and_overflow() {
    for value in ["", " \u{2003}", "a\nb", "a\0b", &"é".repeat(81)] {
        let result = DisplayName::new(value.into());

        assert!(matches!(result, Err(InvalidName::DisplayName)), "{value:?}");
    }
}

#[test]
fn anonymous_lan_access_is_limited_to_the_dashboard() {
    use Permission::*;
    let permissions = [
        UseDashboard,
        ManageOwnAccount,
        ManageUsers,
        ManageInstallation,
        ManageIntegrations,
    ];

    let granted = permissions.map(|p| Access::AnonymousLan.permits(p));

    assert_eq!(granted, [true, false, false, false, false]);
}

#[test]
fn both_roles_start_with_ordinary_access_only() {
    use Permission::*;
    for role in [Role::Member, Role::Administrator] {
        let membership = Membership {
            role,
            state: State::Active,
        };

        let access = membership.ordinary_access().unwrap();
        let granted = [
            UseDashboard,
            ManageOwnAccount,
            ManageUsers,
            ManageInstallation,
            ManageIntegrations,
        ]
        .map(|p| access.permits(p));

        assert_eq!(granted, [true, true, false, false, false], "{role:?}");
    }
}

#[test]
fn invited_and_disabled_administrators_have_no_account_access() {
    for state in [State::Invited, State::Disabled] {
        let membership = Membership {
            role: Role::Administrator,
            state,
        };

        let access = (membership.ordinary_access(), membership.elevated_access());

        assert_eq!(access, (None, None), "{state:?}");
    }
}

#[test]
fn active_members_cannot_elevate() {
    let member = Membership {
        role: Role::Member,
        state: State::Active,
    };

    assert_eq!(member.elevated_access(), None);
}

#[test]
fn elevated_administrators_can_manage_the_installation_and_use_the_dashboard() {
    use Permission::*;
    let access = Membership::ACTIVE_ADMIN.elevated_access().unwrap();

    let granted = [
        UseDashboard,
        ManageOwnAccount,
        ManageUsers,
        ManageInstallation,
        ManageIntegrations,
    ]
    .map(|p| access.permits(p));

    assert_eq!(granted, [true; 5]);
}

#[test]
fn last_active_administrator_cannot_lose_access() {
    for action in [
        Action::Disable,
        Action::Delete,
        Action::ResetCredentials,
        Action::SetRole(Role::Member),
    ] {
        let decision = Membership::ACTIVE_ADMIN.decide(action, OtherAdministrators::NoneActive);

        assert_eq!(decision, Err(Rejection::LastAdministrator), "{action:?}");
    }
}

#[test]
fn invitation_activation_and_reactivation_are_not_interchangeable() {
    for (state, action) in [
        (State::Invited, Action::Reactivate),
        (State::Disabled, Action::Activate),
        (State::Disabled, Action::ResetCredentials),
        (State::Active, Action::Activate),
        (State::Invited, Action::Disable),
    ] {
        let membership = Membership {
            role: Role::Member,
            state,
        };

        let decision = membership.decide(action, OtherAdministrators::Active);

        assert_eq!(
            decision,
            Err(Rejection::InvalidTransition),
            "{state:?} {action:?}"
        );
    }
}
