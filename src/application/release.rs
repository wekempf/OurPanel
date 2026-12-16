/// Top-level gate for the shell at `/`. Remove once the shell ships unconditionally.
pub const APPLICATION_SHELL: &str = "application_shell";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApplicationShell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release<T> {
    Disabled,
    Enabled(T),
}

impl<T> Release<T> {
    pub(crate) fn resolve(enabled: bool, feature: T) -> Self {
        if enabled {
            Self::Enabled(feature)
        } else {
            Self::Disabled
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReleaseDecisions {
    pub application_shell: Release<ApplicationShell>,
}

impl ReleaseDecisions {
    pub fn states(self) -> [(&'static str, bool); 1] {
        [(
            APPLICATION_SHELL,
            matches!(self.application_shell, Release::Enabled(_)),
        )]
    }
}

#[cfg(test)]
mod tests {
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
}
