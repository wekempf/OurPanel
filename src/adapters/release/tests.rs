use super::*;
use fake::{Fake, Faker};
use open_feature::provider::NoOpProvider;

#[tokio::test]
async fn missing_file_enables_the_shell() {
    let file = None;

    let resolved = resolve(file).await.unwrap();

    assert_eq!(
        resolved,
        (
            Source::ImplicitDefaults,
            ReleaseDecisions {
                remote: Release::Disabled,
                sleep: Release::Disabled,
                decorations: Release::Disabled,
                tasks: Release::Enabled(HouseholdTasks),
                weather: Release::Enabled(Weather),
                application_shell: Release::Enabled(ApplicationShell)
            }
        )
    );
}

#[tokio::test]
async fn present_file_with_no_toggle_disables_the_shell() {
    for text in ["", "[release]\n"] {
        let resolved = resolve(Some(text)).await.unwrap();

        assert_eq!(
            resolved,
            (
                Source::File,
                ReleaseDecisions {
                    remote: Release::Disabled,
                    sleep: Release::Disabled,
                    decorations: Release::Disabled,
                    tasks: Release::Disabled,
                    weather: Release::Disabled,
                    application_shell: Release::Disabled
                }
            ),
            "profile: {text:?}"
        );
    }
}

#[tokio::test]
async fn upcoming_profile_enables_the_shell() {
    let upcoming = include_str!("../../../deploy/toggles/upcoming.toml");

    let resolved = resolve(Some(upcoming)).await.unwrap();

    assert_eq!(
        resolved,
        (
            Source::File,
            ReleaseDecisions {
                decorations: Release::Disabled,
                tasks: Release::Disabled,
                weather: Release::Disabled,
                sleep: Release::Disabled,
                remote: Release::Disabled,
                application_shell: Release::Enabled(ApplicationShell)
            }
        )
    );
}

#[tokio::test]
async fn safe_profile_disables_the_shell() {
    let safe = include_str!("../../../deploy/toggles/safe.toml");

    let resolved = resolve(Some(safe)).await.unwrap();

    assert_eq!(
        resolved,
        (
            Source::File,
            ReleaseDecisions {
                decorations: Release::Disabled,
                tasks: Release::Disabled,
                weather: Release::Disabled,
                sleep: Release::Disabled,
                remote: Release::Disabled,
                application_shell: Release::Disabled
            }
        )
    );
}

#[tokio::test]
async fn decorations_require_both_the_shell_and_explicit_opt_in() {
    for (shell, expected) in [
        (true, Release::Enabled(CalendarDecorations)),
        (false, Release::Disabled),
    ] {
        let text = format!("[release]\napplication_shell={shell}\ncalendar_editing=true");

        let (_, decisions) = resolve(Some(&text)).await.unwrap();

        assert_eq!(decisions.decorations, expected);
    }
}

#[tokio::test]
async fn sleep_mode_requires_the_shell_but_not_calendar_editing() {
    for (shell, expected) in [
        (true, Release::Enabled(SleepMode)),
        (false, Release::Disabled),
    ] {
        let config = format!("[release]\napplication_shell={shell}\nsleep_mode=true");

        let (_, decisions) = resolve(Some(&config)).await.unwrap();

        assert_eq!(decisions.sleep, expected, "shell={shell}");
    }
}

#[tokio::test]
async fn disabling_the_shell_also_disables_weather() {
    let config = "[release]\nweather=true\napplication_shell=false";

    let (_, decisions) = resolve(Some(config)).await.unwrap();

    assert_eq!(decisions.weather, Release::Disabled);
}

#[tokio::test]
async fn remote_access_requires_explicit_shell_and_remote_flags() {
    for (shell, expected) in [
        (true, Release::Enabled(RemoteAccess)),
        (false, Release::Disabled),
    ] {
        let config = format!("[release]\napplication_shell={shell}\nremote_access=true");

        let (_, decisions) = resolve(Some(&config)).await.unwrap();

        assert_eq!(decisions.remote, expected);
    }
}

#[test]
fn invalid_documents_reject_the_entire_configuration() {
    let unknown = format!(
        "[release]\napplication_shell = true\nunknown_{} = false",
        Faker.fake::<u64>()
    );
    let cases = [
        ("[release", LoadError::InvalidToml),
        ("[other]", LoadError::UnknownSection),
        ("release = true", LoadError::InvalidSection),
        (&unknown, LoadError::UnknownToggle),
        (
            "[release]\napplication_shell = 'true'",
            LoadError::ExpectedBoolean,
        ),
        (
            "[release.application_shell]\nenabled = true",
            LoadError::ExpectedBoolean,
        ),
    ];

    for (document, expected) in cases {
        let result = parse_flags(document);

        assert_eq!(result, Err(expected));
    }
}

#[tokio::test]
async fn failed_evaluation_does_not_fall_back_to_defaults() {
    let unavailable = NoOpProvider::default();

    let result = evaluate(unavailable).await;

    assert_eq!(result, Err(LoadError::Evaluation));
}
