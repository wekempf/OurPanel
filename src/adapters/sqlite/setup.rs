use super::{Database, passkeys};
use crate::{
    application::{
        passkeys::Methods,
        setup::{Credential, Error, FirstAdmin, Household, Setup},
    },
    identity::AccountId,
    password::Policy,
};
use tokio_rusqlite::rusqlite::{self, Connection, Row, params};

pub(super) fn method_name(methods: Methods) -> &'static str {
    match methods {
        Methods::Passwords => "passwords",
        Methods::Passkeys => "passkeys",
        Methods::Both => "both",
    }
}
fn household(row: &Row<'_>) -> rusqlite::Result<Option<Household>> {
    let phase = row.get::<_, String>(0)?;
    let origin = row.get::<_, Option<String>>(1)?;
    if phase == "awaiting" && origin.is_none() {
        return Ok(None);
    }
    if phase != "complete" {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let methods = match row.get::<_, String>(3)?.as_str() {
        "both" => Methods::Both,
        "passwords" => Methods::Passwords,
        "passkeys" => Methods::Passkeys,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let mut policy = Policy::default()
        .with_minimum(row.get(4)?)
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    policy.uppercase = row.get(5)?;
    policy.lowercase = row.get(6)?;
    policy.digit = row.get(7)?;
    policy.special = row.get(8)?;
    policy.reject_common = row.get(9)?;
    Ok(Some(Household {
        origin: origin.ok_or(rusqlite::Error::InvalidQuery)?,
        rp: row.get(2)?,
        elevation: crate::session::ElevationPolicy::minutes(row.get(10)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        methods,
        policy,
    }))
}
fn initialize(
    tx: &Connection,
    id: AccountId,
    admin: FirstAdmin,
    credential: Credential,
    now: i64,
) -> rusqlite::Result<Option<AccountId>> {
    let changed = tx.execute(
        "UPDATE installation SET phase='complete' WHERE singleton=1 AND phase='awaiting'
         AND NOT EXISTS(SELECT 1 FROM accounts)",
        [],
    )?;
    if changed != 1 {
        return Ok(None);
    }
    let home = admin.household;
    let policy = home.policy;
    tx.execute(
        "INSERT INTO household(singleton,origin,rp,methods,minimum,uppercase,lowercase,
                               digit,special,reject_common) VALUES(1,?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            home.origin,
            home.rp,
            method_name(home.methods),
            policy.minimum(),
            policy.uppercase,
            policy.lowercase,
            policy.digit,
            policy.special,
            policy.reject_common
        ],
    )?;
    tx.execute(
        "INSERT INTO accounts(id,username,display_name,role,state)
         VALUES(?1,?2,?3,'administrator','active')",
        params![id.bytes(), admin.username.as_str(), admin.display.as_str()],
    )?;
    let saved = match credential {
        Credential::Password(_, verifier) => tx.execute(
            "INSERT INTO passwords(account,verifier) VALUES(?1,?2)",
            params![id.bytes(), verifier.0],
        )?,
        Credential::Passkey(key, label) => passkeys::insert(tx, key, label, now)?,
    };
    if saved != 1 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(Some(id))
}
impl Setup for Database {
    async fn household(&self) -> Result<Option<Household>, Error> {
        self.read(|db|db.query_row(
            "SELECT phase,origin,rp,methods,minimum,uppercase,lowercase,digit,special,reject_common,elevation_minutes
             FROM installation LEFT JOIN household USING(singleton) WHERE singleton=1", [], household,
        )).await.map_err(|_|Error::Unavailable)
    }
    async fn claim(
        &self,
        admin: FirstAdmin,
        credential: Credential,
        now: i64,
    ) -> Result<AccountId, Error> {
        let methods = admin.household.methods;
        let id = match &credential {
            Credential::Password(id, _) if methods.passwords() => *id,
            Credential::Passkey(key, _) if methods.passkeys() => key.owner(),
            _ => return Err(Error::Invalid),
        };
        self.write(move |tx| initialize(tx, id, admin, credential, now))
            .await
            .map_err(|_| Error::Unavailable)?
            .ok_or(Error::Closed)
    }
}
