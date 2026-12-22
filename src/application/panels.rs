//! A panel identifies a browser profile, never a person or a session.
use super::sessions::Token;
use crate::identity::DisplayName;
use uuid::Uuid;

pub struct Panel {
    pub id: Uuid,
    pub name: Option<DisplayName>,
    pub registered: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    AlreadyRegistered,
    Unavailable,
}

pub trait Panels: Sync {
    fn designate(
        &self,
        current: Option<&Token>,
        name: Option<DisplayName>,
        now: i64,
    ) -> impl Future<Output = Result<Token, Error>> + Send;
    fn panel(&self, token: &Token) -> impl Future<Output = Result<Option<Uuid>, Error>> + Send;
    fn panels(&self) -> impl Future<Output = Result<Vec<Panel>, Error>> + Send;
    fn revoke_panel(&self, id: Uuid) -> impl Future<Output = Result<(), Error>> + Send;
}
