use crate::{
    adapters::passwords::Verifier,
    application::passkeys::{Label, Methods, Registered},
    identity::{AccountId, DisplayName, Username},
    password::Policy,
};

pub struct Household {
    pub origin: String,
    pub rp: String,
    pub methods: Methods,
    pub policy: Policy,
    pub elevation: crate::session::ElevationPolicy,
}
pub struct FirstAdmin {
    pub username: Username,
    pub display: DisplayName,
    pub household: Household,
}
pub enum Credential {
    Password(AccountId, Verifier),
    Passkey(Registered, Label),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Closed,
    Invalid,
    Unavailable,
}

pub trait Setup: Sync {
    fn household(&self) -> impl Future<Output = Result<Option<Household>, Error>> + Send;
    fn claim(
        &self,
        admin: FirstAdmin,
        credential: Credential,
        now: i64,
    ) -> impl Future<Output = Result<AccountId, Error>> + Send;
}
