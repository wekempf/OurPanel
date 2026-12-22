use super::{passkeys::Methods, sessions::Token, setup::Credential};
use crate::{
    identity::{Account, AccountId, DisplayName, Role, Username},
    password::Policy,
    session::ElevationPolicy,
};

pub struct Invitation {
    pub username: Username,
    pub display: DisplayName,
    pub role: Role,
}
pub enum Issue {
    Invite(Invitation),
    Replace(AccountId),
    Reset(AccountId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    Invalid,
    Duplicate,
    Lockout,
    Closed,
}
pub struct Rules {
    pub methods: Methods,
    pub policy: Policy,
    pub elevation: ElevationPolicy,
    pub rp: String,
}
pub trait Administration: Sync {
    fn members(&self) -> impl Future<Output = Result<Vec<Account>, Error>> + Send;
    fn policy(&self, rules: Rules) -> impl Future<Output = Result<(), Error>> + Send;
    fn issue(&self, action: Issue, now: i64) -> impl Future<Output = Result<Token, Error>> + Send;
    fn cancel(&self, id: AccountId) -> impl Future<Output = Result<(), Error>> + Send;
    fn recipient(
        &self,
        token: &Token,
        now: i64,
    ) -> impl Future<Output = Result<Account, Error>> + Send;
    fn redeem(
        &self,
        token: &Token,
        credential: Credential,
        now: i64,
    ) -> impl Future<Output = Result<AccountId, Error>> + Send;
}
