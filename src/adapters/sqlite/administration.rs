use super::{Database, accounts, passkeys, setup::method_name};
use crate::{
    application::{
        administration::{Administration, Error, Issue, Rules},
        sessions::{Key, Token},
        setup::Credential,
    },
    identity::{Account, AccountId, Action, Role, State, Username},
};
use tokio_rusqlite::rusqlite::{self, Connection, OptionalExtension, params};
use uuid::Uuid;

fn recipient(db: &Connection, key: Key, now: i64) -> rusqlite::Result<Option<Account>> {
    db.query_row(
        "SELECT a.* FROM accounts a JOIN enrollment e ON e.account=a.id
         WHERE e.token_hash=?1 AND e.expires>?2 AND (
            (a.state='invited' AND e.purpose IN ('invitation','reset')) OR
            (a.state='active' AND a.role='administrator' AND e.purpose='recovery'))",
        params![key.0, now],
        accounts::account,
    )
    .optional()?
    .transpose()
    .map_err(|_| rusqlite::Error::InvalidQuery)
}
impl Database {
    /// Only the local operator command issues recovery links, never the HTTP API.
    pub async fn recover_admin(&self, username: Username, now: i64) -> Result<Token, Error> {
        let token = Token::generate().map_err(|_| Error::Unavailable)?;
        let key = token.key();
        let issued = self
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO enrollment(account,token_hash,expires,purpose)
                 SELECT id,?1,?2,'recovery' FROM accounts
                 WHERE username=?3 AND role='administrator' AND state='active'
                   AND EXISTS(SELECT 1 FROM installation WHERE phase='complete')
                 ON CONFLICT(account) DO UPDATE SET token_hash=excluded.token_hash,
                     expires=excluded.expires,purpose=excluded.purpose",
                    params![key.0, now.saturating_add(1800), username.as_str()],
                )
            })
            .await
            .map_err(|_| Error::Unavailable)?;
        if issued == 1 {
            Ok(token)
        } else {
            Err(Error::Invalid)
        }
    }
}

fn save_link(
    db: &Connection,
    id: AccountId,
    key: Key,
    now: i64,
    purpose: &str,
) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO enrollment VALUES(?1,?2,?3,?4)
         ON CONFLICT(account) DO UPDATE SET token_hash=excluded.token_hash,
           expires=excluded.expires,purpose=excluded.purpose",
        params![id.bytes(), key.0, now.saturating_add(86400), purpose],
    )
}
fn persist_policy(db: &Connection, rules: Rules) -> rusqlite::Result<bool> {
    let name = method_name(rules.methods);
    let policy = rules.policy;
    let changed = db.execute(
        "UPDATE household SET methods=?1,minimum=?2,uppercase=?3,lowercase=?4,digit=?5,
         special=?6,reject_common=?7,elevation_minutes=?8,rp=?9
         WHERE singleton=1 AND NOT EXISTS(
            SELECT 1 FROM accounts a WHERE a.state='active'
            AND NOT (?1<>'passkeys' AND EXISTS(SELECT 1 FROM passwords WHERE account=a.id))
            AND NOT (?1<>'passwords' AND EXISTS(SELECT 1 FROM passkeys WHERE account=a.id)))",
        params![
            name,
            policy.minimum(),
            policy.uppercase,
            policy.lowercase,
            policy.digit,
            policy.special,
            policy.reject_common,
            rules.elevation.value(),
            rules.rp
        ],
    )?;
    Ok(changed == 1)
}
impl Administration for Database {
    async fn members(&self) -> Result<Vec<Account>, Error> {
        self.read(|db| {
            db.prepare("SELECT * FROM accounts ORDER BY username")?
                .query_map([], accounts::account)?
                .map(|result| result?.map_err(|_| rusqlite::Error::InvalidQuery))
                .collect()
        })
        .await
        .map_err(|_| Error::Unavailable)
    }
    async fn policy(&self, rules: Rules) -> Result<(), Error> {
        let saved = self
            .write(move |tx| persist_policy(tx, rules))
            .await
            .map_err(|_| Error::Unavailable)?;
        if saved { Ok(()) } else { Err(Error::Lockout) }
    }
    async fn issue(&self, action: Issue, now: i64) -> Result<Token, Error> {
        let token = Token::generate().map_err(|_| Error::Unavailable)?;
        let key = token.key();
        self.write(move |tx| {
            let (id, purpose) = match action {
                Issue::Invite(info) => {
                    let id = AccountId::from_bytes(Uuid::new_v4().into_bytes())
                        .ok_or(rusqlite::Error::InvalidQuery)?;
                    let role = if info.role == Role::Administrator {
                        "administrator"
                    } else {
                        "member"
                    };
                    let changed = tx.execute(
                        "INSERT INTO accounts VALUES(?1,?2,?3,?4,'invited')
                         ON CONFLICT(username) DO NOTHING",
                        params![
                            id.bytes(),
                            info.username.as_str(),
                            info.display.as_str(),
                            role
                        ],
                    )?;
                    if changed == 0 {
                        return Ok(Err(Error::Duplicate));
                    }
                    (id, "invitation")
                }
                Issue::Replace(id) => {
                    let invited: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM accounts WHERE id=?1 AND state='invited')",
                        [id.bytes()],
                        |r| r.get(0),
                    )?;
                    if !invited {
                        return Ok(Err(Error::Invalid));
                    }
                    (id, "invitation")
                }
                Issue::Reset(id) => {
                    let Ok(Some(user)) = accounts::find(tx, id)? else {
                        return Ok(Err(Error::Invalid));
                    };
                    if accounts::transition(tx, id, user.membership, Action::ResetCredentials)?
                        .is_err()
                    {
                        return Ok(Err(Error::Lockout));
                    }
                    (id, "reset")
                }
            };
            save_link(tx, id, key, now, purpose)?;
            Ok(Ok(token))
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }
    async fn cancel(&self, id: AccountId) -> Result<(), Error> {
        self.write(move |tx| tx.execute("DELETE FROM enrollment WHERE account=?1", [id.bytes()]))
            .await
            .map_err(|_| Error::Unavailable)?;
        Ok(())
    }
    async fn recipient(&self, token: &Token, now: i64) -> Result<Account, Error> {
        let key = token.key();
        self.read(move |db| recipient(db, key, now))
            .await
            .map_err(|_| Error::Unavailable)?
            .ok_or(Error::Closed)
    }
    async fn redeem(
        &self,
        token: &Token,
        credential: Credential,
        now: i64,
    ) -> Result<AccountId, Error> {
        let key = token.key();
        self.write(move |tx| {
            let Some(account) = recipient(tx, key, now)? else {
                return Ok(None);
            };
            let id = account.id;
            let methods: String =
                tx.query_row("SELECT methods FROM household WHERE singleton=1", [], |r| {
                    r.get(0)
                })?;
            let permitted = match &credential {
                Credential::Password(owner, _) => *owner == id && methods != "passkeys",
                Credential::Passkey(key, _) => key.owner() == id && methods != "passwords",
            };
            if !permitted {
                return Ok(None);
            }
            let changed = match account.membership.state {
                // The state trigger consumes invitations and reset links.
                State::Invited => tx.execute(
                    "UPDATE accounts SET state='active' WHERE id=?1 AND state='invited'",
                    [id.bytes()],
                )?,
                State::Active if account.membership.role == Role::Administrator => {
                    tx.execute("DELETE FROM sessions WHERE account=?1", [id.bytes()])?;
                    tx.execute("DELETE FROM passwords WHERE account=?1", [id.bytes()])?;
                    tx.execute("DELETE FROM passkeys WHERE account=?1", [id.bytes()])?;
                    tx.execute(
                        "DELETE FROM password_failures WHERE bucket=?1",
                        [id.bytes()],
                    )?;
                    tx.execute(
                        "DELETE FROM enrollment WHERE account=?1 AND purpose='recovery'",
                        [id.bytes()],
                    )?
                }
                _ => return Ok(None),
            };
            if changed != 1 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let inserted = match credential {
                Credential::Password(_, verifier) => tx.execute(
                    "INSERT INTO passwords(account,verifier) VALUES(?1,?2)",
                    params![id.bytes(), verifier.0],
                )?,
                Credential::Passkey(key, label) => passkeys::insert(tx, key, label, now)?,
            };
            if inserted != 1 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            Ok(Some(id))
        })
        .await
        .map_err(|_| Error::Unavailable)?
        .ok_or(Error::Closed)
    }
}
