use tokio_rusqlite::rusqlite::{self, Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use super::{Database, Error as StorageError};
use crate::{
    application::accounts::{Accounts, Change, Error, Registration},
    identity::{
        Account, AccountId, Action, Decision, DisplayName, Membership, OtherAdministrators, Role,
        State, Username,
    },
};

type Failure = Error<StorageError>;

fn role(value: Role) -> &'static str {
    match value {
        Role::Member => "member",
        Role::Administrator => "administrator",
    }
}

fn state(value: State) -> &'static str {
    match value {
        State::Invited => "invited",
        State::Active => "active",
        State::Disabled => "disabled",
    }
}

pub(super) fn account(row: &Row<'_>) -> rusqlite::Result<Result<Account, Failure>> {
    let id: Vec<u8> = row.get("id")?;
    let username = row.get("username")?;
    let display_name = row.get("display_name")?;
    let role = match row.get::<_, String>("role")?.as_str() {
        "member" => Role::Member,
        "administrator" => Role::Administrator,
        _ => return Ok(Err(Error::InvalidRecord)),
    };
    let state = match row.get::<_, String>("state")?.as_str() {
        "invited" => State::Invited,
        "active" => State::Active,
        "disabled" => State::Disabled,
        _ => return Ok(Err(Error::InvalidRecord)),
    };
    let (Some(id), Ok(username), Ok(display_name)) = (
        id.try_into().ok().and_then(AccountId::from_bytes),
        Username::new(username),
        DisplayName::new(display_name),
    ) else {
        return Ok(Err(Error::InvalidRecord));
    };
    Ok(Ok(Account {
        id,
        username,
        display_name,
        membership: Membership { role, state },
    }))
}

pub(super) fn find(
    db: &Connection,
    id: AccountId,
) -> rusqlite::Result<Result<Option<Account>, Failure>> {
    Ok(db
        .query_row("SELECT * FROM accounts WHERE id=?1", [id.bytes()], account)
        .optional()?
        .transpose())
}

pub(super) fn transition(
    tx: &rusqlite::Transaction<'_>,
    id: AccountId,
    current: Membership,
    action: Action,
) -> rusqlite::Result<Result<(), Failure>> {
    if action == Action::Reactivate {
        let blocked: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM household WHERE
             NOT (methods<>'passkeys' AND EXISTS(SELECT 1 FROM passwords WHERE account=?1))
             AND NOT (methods<>'passwords' AND EXISTS(SELECT 1 FROM passkeys WHERE account=?1)))",
            [id.bytes()],
            |row| row.get(0),
        )?;
        if blocked {
            return Ok(Err(Error::Rejected(
                crate::identity::Rejection::InvalidTransition,
            )));
        }
    }
    // A row that cannot be loaded as an account cannot protect against lockout.
    let another = tx.query_row(
        "SELECT * FROM accounts WHERE role='administrator' AND state='active' AND id<>?1 LIMIT 1",
        [id.bytes()], account,
    ).optional()?;
    let others = match another {
        None => OtherAdministrators::NoneActive,
        Some(Ok(_)) => OtherAdministrators::Active,
        Some(Err(error)) => return Ok(Err(error)),
    };
    match current.decide(action, others) {
        Err(e) => return Ok(Err(Error::Rejected(e))),
        Ok(Decision::Delete) => {
            tx.execute("DELETE FROM accounts WHERE id=?1", [id.bytes()])?;
        }
        Ok(Decision::Update(next)) => {
            tx.execute(
                "UPDATE accounts SET role=?1, state=?2 WHERE id=?3",
                params![role(next.role), state(next.state), id.bytes()],
            )?;
        }
    }
    Ok(Ok(()))
}

impl Accounts for Database {
    type StorageError = StorageError;

    async fn register(
        &self,
        registration: Registration,
        username: Username,
        display_name: DisplayName,
    ) -> Result<AccountId, Failure> {
        let id = AccountId::from_bytes(Uuid::new_v4().into_bytes()).ok_or(Error::InvalidRecord)?;
        self.write(move |tx| {
            let populated: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM accounts)", [], |row| row.get(0),
            )?;
            let membership = match (registration, populated) {
                (Registration::FirstAdministrator, false) => Membership::ACTIVE_ADMIN,
                (Registration::FirstAdministrator, true) => {
                    return Ok(Err(Error::AlreadyInitialized));
                }
                (Registration::Invitation(_), false) => return Ok(Err(Error::NotInitialized)),
                (Registration::Invitation(role), true) => Membership { role, state: State::Invited },
            };
            let inserted = tx.execute(
                "INSERT INTO accounts(id, username, display_name, role, state) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(username) DO NOTHING",
                params![
                    id.bytes(), username.as_str(), display_name.as_str(),
                    role(membership.role), state(membership.state),
                ],
            )?;
            if inserted == 0 {
                return Ok(Err(Error::UsernameTaken));
            }
            Ok(Ok(id))
        }).await.map_err(Error::Storage)?
    }

    async fn find(&self, id: AccountId) -> Result<Option<Account>, Failure> {
        self.read(move |db| find(db, id))
            .await
            .map_err(Error::Storage)?
    }

    async fn lookup(&self, username: Username) -> Result<Option<Account>, Failure> {
        self.read(move |db| {
            Ok(db
                .query_row(
                    "SELECT * FROM accounts WHERE username=?1",
                    [username.as_str()],
                    account,
                )
                .optional()?
                .transpose())
        })
        .await
        .map_err(Error::Storage)?
    }

    async fn change(&self, id: AccountId, change: Change) -> Result<(), Failure> {
        self.write(move |tx| {
            let current = match find(tx, id)? {
                Ok(Some(account)) => account.membership,
                Ok(None) => return Ok(Err(Error::NotFound)),
                Err(e) => return Ok(Err(e)),
            };
            match change {
                Change::Rename(name) => {
                    let taken: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM accounts WHERE username=?1 AND id<>?2)",
                        params![name.as_str(), id.bytes()],
                        |row| row.get(0),
                    )?;
                    if taken {
                        return Ok(Err(Error::UsernameTaken));
                    }
                    tx.execute(
                        "UPDATE accounts SET username=?1 WHERE id=?2",
                        params![name.as_str(), id.bytes()],
                    )?;
                }
                Change::SetDisplayName(name) => {
                    tx.execute(
                        "UPDATE accounts SET display_name=?1 WHERE id=?2",
                        params![name.as_str(), id.bytes()],
                    )?;
                }
                Change::Lifecycle(action) => return transition(tx, id, current, action),
            }
            Ok(Ok(()))
        })
        .await
        .map_err(Error::Storage)?
    }
}
