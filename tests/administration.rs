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
