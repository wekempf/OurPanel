/// Top-level gate for the shell at `/`. Remove once the shell ships unconditionally.
pub const APPLICATION_SHELL: &str = "application_shell";
pub const WEATHER: &str = "weather";
pub const TASKS: &str = "tasks";
pub const DECORATIONS: &str = "calendar_editing";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarDecorations;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HouseholdTasks;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weather;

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
    pub weather: Release<Weather>,
    pub tasks: Release<HouseholdTasks>,
    pub decorations: Release<CalendarDecorations>,
}

impl ReleaseDecisions {
    pub fn states(self) -> [(&'static str, bool); 4] {
        [
            (
                APPLICATION_SHELL,
                matches!(self.application_shell, Release::Enabled(_)),
            ),
            (WEATHER, matches!(self.weather, Release::Enabled(_))),
            (TASKS, matches!(self.tasks, Release::Enabled(_))),
            (DECORATIONS, matches!(self.decorations, Release::Enabled(_))),
        ]
    }
}

#[cfg(test)]
mod tests;
