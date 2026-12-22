//! Pure browser-session decisions. All timestamps are Unix seconds supplied by the caller.
use crate::identity::{Access, Membership, Permission};

pub const ORDINARY: u64 = 90 * 86400;
pub const ANONYMOUS: u64 = 86400;
pub const CHECKPOINT: u64 = 300;
const PERSONAL: u64 = 300;
const DEFAULT_MINUTES: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElevationPolicy(u8);

impl Default for ElevationPolicy {
    fn default() -> Self {
        Self(DEFAULT_MINUTES)
    }
}

impl ElevationPolicy {
    pub fn minutes(value: u8) -> Option<Self> {
        (value <= 15).then_some(Self(value))
    }
    pub fn value(self) -> u8 {
        self.0
    }
    pub fn document_only(self) -> bool {
        self.0 == 0
    }
    fn seconds(self) -> u64 {
        u64::from(if self.document_only() {
            DEFAULT_MINUTES
        } else {
            self.0
        }) * 60
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Background,
    Interaction,
    Administration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    Dashboard,
    Account,
    FreshAccount,
    Users,
    Installation,
    Integrations,
}

impl Requirement {
    pub fn allowed(self, access: Access, fresh: bool) -> bool {
        let permission = match self {
            Self::Dashboard => Permission::UseDashboard,
            Self::Account => Permission::ManageOwnAccount,
            Self::FreshAccount if !fresh => return false,
            Self::FreshAccount => Permission::ManageOwnAccount,
            Self::Users => Permission::ManageUsers,
            Self::Installation => Permission::ManageInstallation,
            Self::Integrations => Permission::ManageIntegrations,
        };
        access.permits(permission)
    }
}

pub fn live(last: u64, now: u64, limit: u64) -> bool {
    now.checked_sub(last).is_some_and(|age| age < limit)
}

#[derive(Default, Clone, Copy)]
pub struct Grants {
    personal: Option<u64>,
    administrative: Option<u64>,
    verified_admin: Option<u64>,
}

impl Grants {
    pub fn reauthenticate(&mut self, now: u64) {
        self.personal = Some(now);
    }
    pub fn elevate(&mut self, now: u64) {
        self.verified_admin = Some(now);
        self.administrative = Some(now);
    }
    pub fn administrative_activity(&mut self, now: u64) {
        self.administrative = Some(now);
    }
    pub fn recently_elevated(self, now: u64) -> bool {
        self.verified_admin
            .is_some_and(|at| live(at, now, PERSONAL))
    }
    pub fn exit(&mut self) {
        self.verified_admin = None;
        self.administrative = None;
    }
    pub fn fresh(self, now: u64) -> bool {
        self.personal.is_some_and(|at| live(at, now, PERSONAL))
    }
    pub fn elevated(self, policy: ElevationPolicy, now: u64) -> bool {
        self.administrative
            .is_some_and(|at| live(at, now, policy.seconds()))
    }
    pub fn access(
        self,
        membership: Membership,
        policy: ElevationPolicy,
        now: u64,
        document_matches: bool,
    ) -> Option<Access> {
        if self.elevated(policy, now) && (!policy.document_only() || document_matches) {
            membership
                .elevated_access()
                .or_else(|| membership.ordinary_access())
        } else {
            membership.ordinary_access()
        }
    }
}

#[cfg(test)]
mod tests;
