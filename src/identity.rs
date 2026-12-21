//! Household account values and lifecycle decisions. Authentication and session
//! freshness are checked separately at the application boundary.
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use uuid::{Uuid, Variant, Version};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccountId(Uuid);

impl AccountId {
    pub fn from_bytes(bytes: [u8; 16]) -> Option<Self> {
        let id = Uuid::from_bytes(bytes);
        (id.get_variant() == Variant::RFC4122 && id.get_version() == Some(Version::Random))
            .then_some(Self(id))
    }

    pub fn bytes(self) -> [u8; 16] {
        self.0.into_bytes()
    }

    pub fn url_segment(self) -> String {
        URL_SAFE_NO_PAD.encode(self.bytes())
    }

    pub fn from_url_segment(segment: &str) -> Option<Self> {
        if segment.len() != 22 {
            return None;
        }
        let mut bytes = [0; 16];
        URL_SAFE_NO_PAD.decode_slice(segment, &mut bytes).ok()?;
        Self::from_bytes(bytes)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidName {
    Username,
    DisplayName,
}

#[derive(Clone)]
pub struct Username(String);

impl Username {
    pub fn new(value: String) -> Result<Self, InvalidName> {
        if !(1..=32).contains(&value.len())
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(InvalidName::Username);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone)]
pub struct DisplayName(String);

impl DisplayName {
    pub fn new(value: String) -> Result<Self, InvalidName> {
        if value.trim().is_empty()
            || value.chars().count() > 80
            || value.chars().any(char::is_control)
        {
            return Err(InvalidName::DisplayName);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Member,
    Administrator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Invited,
    Active,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    UseDashboard,
    ManageOwnAccount,
    ManageUsers,
    ManageInstallation,
    ManageIntegrations,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    AnonymousLan,
    SignedIn,
    ElevatedAdministrator,
}

impl Access {
    pub fn permits(self, permission: Permission) -> bool {
        match permission {
            Permission::UseDashboard => true,
            Permission::ManageOwnAccount => self != Self::AnonymousLan,
            Permission::ManageUsers
            | Permission::ManageInstallation
            | Permission::ManageIntegrations => self == Self::ElevatedAdministrator,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Membership {
    pub role: Role,
    pub state: State,
}

pub struct Account {
    pub id: AccountId,
    pub username: Username,
    pub display_name: DisplayName,
    pub membership: Membership,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Activate,
    Disable,
    Reactivate,
    ResetCredentials,
    SetRole(Role),
    Delete,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    InvalidTransition,
    LastAdministrator,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Update(Membership),
    Delete,
}

#[derive(Debug, PartialEq, Eq)]
pub enum OtherAdministrators {
    NoneActive,
    Active,
}

impl Membership {
    pub const ACTIVE_ADMIN: Self = Self {
        role: Role::Administrator,
        state: State::Active,
    };

    pub fn ordinary_access(self) -> Option<Access> {
        (self.state == State::Active).then_some(Access::SignedIn)
    }

    pub fn elevated_access(self) -> Option<Access> {
        (self == Self::ACTIVE_ADMIN).then_some(Access::ElevatedAdministrator)
    }

    pub fn decide(
        self,
        action: Action,
        others: OtherAdministrators,
    ) -> Result<Decision, Rejection> {
        use State::{Active, Disabled, Invited};
        let update = |state| Decision::Update(Self { state, ..self });
        let next = match (self.state, action) {
            (Invited, Action::Activate) | (Disabled, Action::Reactivate) => update(Active),
            (Active, Action::Disable) => update(Disabled),
            (Active, Action::ResetCredentials) => update(Invited),
            (_, Action::SetRole(role)) => Decision::Update(Self { role, ..self }),
            (_, Action::Delete) => Decision::Delete,
            _ => return Err(Rejection::InvalidTransition),
        };
        if self == Self::ACTIVE_ADMIN
            && next != Decision::Update(Self::ACTIVE_ADMIN)
            && others == OtherAdministrators::NoneActive
        {
            return Err(Rejection::LastAdministrator);
        }
        Ok(next)
    }
}

#[cfg(test)]
mod tests;
