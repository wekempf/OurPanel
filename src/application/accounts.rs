//! Identity persistence operations for setup, enrollment and account management.
//! These are not authorization entry points. No HTTP routes use them yet.
use crate::identity::{Account, AccountId, Action, DisplayName, Rejection, Role, Username};

pub enum Registration {
    FirstAdministrator,
    Invitation(Role),
}

pub enum Change {
    Rename(Username),
    SetDisplayName(DisplayName),
    Lifecycle(Action),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Storage(E),
    InvalidRecord,
    UsernameTaken,
    AlreadyInitialized,
    NotInitialized,
    NotFound,
    Rejected(Rejection),
}

pub trait Accounts {
    type StorageError;

    fn register(
        &self,
        registration: Registration,
        username: Username,
        display_name: DisplayName,
    ) -> impl Future<Output = Result<AccountId, Error<Self::StorageError>>> + Send;
    fn find(
        &self,
        id: AccountId,
    ) -> impl Future<Output = Result<Option<Account>, Error<Self::StorageError>>> + Send;
    fn lookup(
        &self,
        username: Username,
    ) -> impl Future<Output = Result<Option<Account>, Error<Self::StorageError>>> + Send;
    fn change(
        &self,
        id: AccountId,
        change: Change,
    ) -> impl Future<Output = Result<(), Error<Self::StorageError>>> + Send;
}
