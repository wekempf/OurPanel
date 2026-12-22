use fake::Fake;
use ourpanel::{
    adapters::{
        passwords,
        sqlite::{Database, SCHEMA},
    },
    application::{
        accounts::{Accounts, Change, Registration},
        administration::{Administration, Error, Invitation, Issue, Rules},
        passkeys::Methods,
        setup::{Credential, Setup},
    },
    identity::{AccountId, Action, DisplayName, Role, State, Username},
    password::{Password, Policy},
    session::ElevationPolicy,
};
use tempfile::tempdir;

async fn household(db: &Database) -> AccountId {
    let admin = db
        .register(
            Registration::FirstAdministrator,
            Username::new("owner".into()).unwrap(),
            DisplayName::new(10_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    db.write(|tx| {
        tx.execute_batch(
            "INSERT INTO installation VALUES(1,'complete',NULL);
         INSERT INTO household VALUES(1,'https://panel.test','panel.test','both',8,0,0,0,0,1,2);
         INSERT INTO passkeys SELECT x'01',id,'First','{}',1,NULL FROM accounts;",
        )
    })
    .await
    .unwrap();
    admin
}
#[tokio::test]
async fn replacing_recovery_invalidates_the_first_link_and_expires_at_thirty_minutes() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let owner = household(&db).await;
    let username = Username::new("OWNER".into()).unwrap();
    let first = db.recover_admin(username.clone(), 1).await.unwrap();

    let second = db.recover_admin(username, 10).await.unwrap();
    let previous = db.recipient(&first, 11).await.err();
    let valid = db.recipient(&second, 1809).await.unwrap();
    let expired = db.recipient(&second, 1810).await.err();

    assert_eq!(
        (previous, valid.id == owner, expired),
        (Some(Error::Closed), true, Some(Error::Closed))
    );
}

#[tokio::test]
async fn recovery_refuses_an_active_member() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    household(&db).await;
    db.write(|tx| {
        tx.execute(
            "INSERT INTO accounts VALUES(randomblob(16),'member','Member','member','active')",
            [],
        )
    })
    .await
    .unwrap();

    let issued = db
        .recover_admin(Username::new("member".into()).unwrap(), 1)
        .await;

    assert_eq!(issued.err(), Some(Error::Invalid));
}

#[tokio::test]
async fn recovery_only_replaces_credentials_and_sessions_when_the_new_credential_commits() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let owner = household(&db).await;
    db.write(|tx|tx.execute_batch(
        "INSERT INTO passwords(account,verifier) SELECT id,'previous' FROM accounts;
         INSERT INTO sessions SELECT randomblob(32),randomblob(16),id,1,1,0 FROM accounts;
         INSERT INTO sessions SELECT randomblob(32),randomblob(16),id,2,2,0 FROM accounts;
         CREATE TRIGGER reject_insert BEFORE INSERT ON passwords BEGIN SELECT RAISE(ABORT,'simulate failed insert'); END;"
    )).await.unwrap();
    let link = db
        .recover_admin(Username::new("owner".into()).unwrap(), 3)
        .await
        .unwrap();
    let credential = || async {
        let password = Password::parse(&32_usize.fake::<String>()).unwrap();
        Credential::Password(
            owner,
            passwords::prepare(Policy::default(), password)
                .await
                .unwrap(),
        )
    };
    let counts = || {
        db.read(|db|db.query_row(
        "SELECT (SELECT count(*) FROM sessions),(SELECT count(*) FROM passkeys),
         (SELECT count(*) FROM passwords WHERE verifier='previous'),(SELECT count(*) FROM enrollment)",
         [],|r| Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?))))
    };

    let failed = db.redeem(&link, credential().await, 4).await;
    let preserved = counts().await.unwrap();
    db.write(|tx| tx.execute_batch("DROP TRIGGER reject_insert"))
        .await
        .unwrap();
    let recovered = db.redeem(&link, credential().await, 5).await;
    let replaced = counts().await.unwrap();
    let replay = db.recipient(&link, 6).await.err();

    assert_eq!(
        (
            failed.err(),
            preserved,
            recovered.map(|id| id == owner),
            replaced,
            replay
        ),
        (
            Some(Error::Unavailable),
            (2, 1, 1, 1),
            Ok(true),
            (0, 0, 0, 0),
            Some(Error::Closed)
        )
    );
}

fn invitation() -> Issue {
    Issue::Invite(Invitation {
        username: Username::new("recipient".into()).unwrap(),
        display: DisplayName::new(10_usize.fake()).unwrap(),
        role: Role::Member,
    })
}

#[tokio::test]
async fn replacing_an_invitation_invalidates_the_previous_link_and_expires_in_a_day() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    household(&db).await;
    let original = db.issue(invitation(), 10).await.unwrap();
    let id = db.recipient(&original, 11).await.unwrap().id;

    let replacement = db.issue(Issue::Replace(id), 100).await.unwrap();
    let old = db.recipient(&original, 101).await.err();
    let before = db.recipient(&replacement, 86499).await.unwrap();
    let expired = db.recipient(&replacement, 86500).await.err();

    assert_eq!(
        (old, before.username.as_str(), expired),
        (Some(Error::Closed), "recipient", Some(Error::Closed))
    );
}

#[tokio::test]
async fn revoking_a_link_does_not_release_the_invited_username() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    household(&db).await;
    let token = db.issue(invitation(), 1).await.unwrap();
    let id = db.recipient(&token, 2).await.unwrap().id;

    db.cancel(id).await.unwrap();
    let revoked = db.recipient(&token, 3).await.err();
    let duplicate = db.issue(invitation(), 3).await.err();

    assert_eq!(
        (revoked, duplicate),
        (Some(Error::Closed), Some(Error::Duplicate))
    );
}

#[tokio::test]
async fn two_recipients_can_only_redeem_the_same_link_once() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let db = SCHEMA.create(&path).await.unwrap();
    let other = SCHEMA.open(&path, None).await.unwrap();
    household(&db).await;
    let token = db.issue(invitation(), 1).await.unwrap();
    let id = db.recipient(&token, 1).await.unwrap().id;
    let credential = || async {
        let value = Password::parse(&32_usize.fake::<String>()).unwrap();
        Credential::Password(
            id,
            passwords::prepare(Policy::default(), value).await.unwrap(),
        )
    };
    let (one, two) = tokio::join!(credential(), credential());

    let (left, right) = tokio::join!(db.redeem(&token, one, 2), other.redeem(&token, two, 2));
    let active = db.find(id).await.unwrap().unwrap().membership.state;

    assert!(matches!(
        (left.err(), right.err()),
        (None, Some(Error::Closed)) | (Some(Error::Closed), None)
    ));
    assert_eq!(active, State::Active);
}

#[tokio::test]
async fn a_policy_change_cannot_strand_an_active_passkey_only_administrator() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    household(&db).await;
    let rules = Rules {
        methods: Methods::Passwords,
        policy: Policy::default(),
        elevation: ElevationPolicy::minutes(0).unwrap(),
        rp: "panel.test".into(),
    };

    let result = db.policy(rules).await;
    let home = db.household().await.unwrap().unwrap();

    assert_eq!(
        (result, home.methods, home.elevation.value()),
        (Err(Error::Lockout), Methods::Both, 2)
    );
}

#[tokio::test]
async fn a_stale_passkey_removal_cannot_bypass_a_new_policy() {
    use ourpanel::application::passkeys::{Error as KeyError, Store};
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let owner = household(&db).await;
    db.write(|tx| {
        tx.execute(
            "INSERT INTO passwords(account,verifier) SELECT id,'synthetic' FROM accounts",
            [],
        )
    })
    .await
    .unwrap();
    db.policy(Rules {
        methods: Methods::Passkeys,
        policy: Policy::default(),
        elevation: ElevationPolicy::default(),
        rp: "panel.test".into(),
    })
    .await
    .unwrap();

    let result = db.remove_passkey(owner, vec![1], Methods::Both).await;

    assert_eq!(result, Err(KeyError::LastMethod));
}

#[tokio::test]
async fn an_administrator_invitation_cannot_survive_a_role_change() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    household(&db).await;
    let token = db.issue(invitation(), 1).await.unwrap();
    let id = db.recipient(&token, 2).await.unwrap().id;

    db.change(id, Change::Lifecycle(Action::SetRole(Role::Administrator)))
        .await
        .unwrap();

    assert_eq!(db.recipient(&token, 3).await.err(), Some(Error::Closed));
}
