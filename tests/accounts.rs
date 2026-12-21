use std::time::Duration;

use fake::Fake;
use ourpanel::{
    adapters::sqlite::{Database, SCHEMA, Schema},
    application::accounts::{
        Accounts,
        Change::{Lifecycle, Rename, SetDisplayName},
        Error,
        Registration::{FirstAdministrator, Invitation},
    },
    identity::{
        AccountId, Action::*, DisplayName, Membership, Rejection, Role::*, State::*, Username,
    },
};
use tempfile::tempdir;

fn username(value: &str) -> Username {
    Username::new(value.into()).unwrap()
}

async fn first_admin(db: &Database, name: &str) -> AccountId {
    db.register(
        FirstAdministrator,
        username(name),
        DisplayName::new(12_usize.fake()).unwrap(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn version_one_upgrades_to_persistent_accounts_without_creating_an_administrator() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("panel.db");
    Schema::new(&[])
        .create(&path)
        .await
        .unwrap()
        .shutdown(Duration::from_secs(2))
        .await
        .unwrap();

    let db = SCHEMA.open(&path, None).await.unwrap();
    let id = first_admin(&db, "First").await;
    db.shutdown(Duration::from_secs(2)).await.unwrap();
    let reopened = SCHEMA.open(&path, None).await.unwrap();
    let account = reopened.lookup(username("FIRST")).await.unwrap().unwrap();

    assert_eq!(
        (
            account.id == id,
            account.username.as_str(),
            account.membership
        ),
        (true, "First", Membership::ACTIVE_ADMIN)
    );
}

#[tokio::test]
async fn only_one_first_administrator_can_be_created_across_independent_writers() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let a = SCHEMA.create(&path).await.unwrap();
    let b = SCHEMA.open(&path, None).await.unwrap();
    let display = DisplayName::new(8_usize.fake()).unwrap();

    let (left, right) = tokio::join!(
        a.register(FirstAdministrator, username("left"), display.clone()),
        b.register(FirstAdministrator, username("right"), display)
    );
    let outcomes = [left, right].map(|result| result.map(|_| ()));

    assert!(
        matches!(
            outcomes,
            [Ok(()), Err(Error::AlreadyInitialized)] | [Err(Error::AlreadyInitialized), Ok(())]
        ),
        "{outcomes:?}"
    );
}

#[tokio::test]
async fn invitations_cannot_provision_the_first_account() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let name = Username::new(10_usize.fake()).unwrap();
    let display = DisplayName::new(8_usize.fake()).unwrap();

    let result = db.register(Invitation(Administrator), name, display).await;

    assert_eq!(result.map(|_| ()), Err(Error::NotInitialized));
}

#[tokio::test]
async fn invited_and_disabled_accounts_reserve_their_usernames_case_insensitively() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let owner = first_admin(&db, "owner").await;
    let display = DisplayName::new(8_usize.fake()).unwrap();
    let id = db
        .register(Invitation(Member), username("Guest"), display.clone())
        .await
        .unwrap();

    let duplicate = db
        .register(Invitation(Member), username("guest"), display)
        .await;
    db.change(id, Lifecycle(Activate)).await.unwrap();
    db.change(id, Lifecycle(Disable)).await.unwrap();
    let rename = db.change(owner, Rename(username("GUEST"))).await;

    assert_eq!(
        (duplicate.map(|_| ()), rename),
        (Err(Error::UsernameTaken), Err(Error::UsernameTaken))
    );
}

#[tokio::test]
async fn renamed_account_keeps_its_identity_when_the_old_name_is_reused() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let original = first_admin(&db, "old").await;
    let display = DisplayName::new("Zoë Lee".into()).unwrap();

    db.change(original, Rename(username("new"))).await.unwrap();
    db.change(original, SetDisplayName(display.clone()))
        .await
        .unwrap();
    let replacement = db
        .register(Invitation(Member), username("old"), display)
        .await
        .unwrap();
    let renamed = db.lookup(username("New")).await.unwrap().unwrap();

    assert_eq!(
        (
            renamed.id == original,
            renamed.id != replacement,
            renamed.display_name.as_str()
        ),
        (true, true, "Zoë Lee")
    );
}

#[tokio::test]
async fn deleting_an_account_preserves_shared_content_and_releases_only_the_name() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    first_admin(&db, "owner").await;
    let display = DisplayName::new(8_usize.fake()).unwrap();
    let id = db
        .register(Invitation(Member), username("guest"), display.clone())
        .await
        .unwrap();
    db.change(id, Lifecycle(Activate)).await.unwrap();
    let content: i64 = fake::Faker.fake();
    db.write(move |tx| {
        tx.execute("CREATE TABLE shared_board(content INTEGER NOT NULL)", [])?;
        tx.execute("INSERT INTO shared_board VALUES (?1)", [content])
    })
    .await
    .unwrap();

    db.change(id, Lifecycle(Delete)).await.unwrap();
    let replacement = db
        .register(Invitation(Member), username("guest"), display)
        .await
        .unwrap();
    let stale = db.change(id, Lifecycle(Activate)).await;
    let board = db
        .read(|db| {
            db.query_row("SELECT content FROM shared_board", [], |row| {
                row.get::<_, i64>(0)
            })
        })
        .await
        .unwrap();

    assert_eq!(
        (replacement != id, stale, board),
        (true, Err(Error::NotFound), content)
    );
}

#[tokio::test]
async fn only_another_active_administrator_can_protect_a_reset() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let first = first_admin(&db, "first").await;
    let second = db
        .register(
            Invitation(Administrator),
            username("second"),
            DisplayName::new(8_usize.fake()).unwrap(),
        )
        .await
        .unwrap();

    let invited = db.change(first, Lifecycle(ResetCredentials)).await;
    db.change(second, Lifecycle(Activate)).await.unwrap();
    db.change(second, Lifecycle(Disable)).await.unwrap();
    let disabled = db.change(first, Lifecycle(ResetCredentials)).await;
    db.change(second, Lifecycle(Reactivate)).await.unwrap();
    db.change(first, Lifecycle(ResetCredentials)).await.unwrap();
    let reset = db.find(first).await.unwrap().unwrap();

    assert_eq!(
        (invited, disabled, reset.membership),
        (
            Err(Error::Rejected(Rejection::LastAdministrator)),
            Err(Error::Rejected(Rejection::LastAdministrator)),
            Membership {
                role: Administrator,
                state: Invited
            }
        )
    );
}

#[tokio::test]
async fn concurrent_demotion_and_deletion_leave_one_active_administrator() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let a = SCHEMA.create(&path).await.unwrap();
    let b = SCHEMA.open(&path, None).await.unwrap();
    let first = first_admin(&a, "first").await;
    let second = b
        .register(
            Invitation(Member),
            username("second"),
            DisplayName::new(8_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    b.change(second, Lifecycle(Activate)).await.unwrap();
    b.change(second, Lifecycle(SetRole(Administrator)))
        .await
        .unwrap();

    let (demote, delete) = tokio::join!(
        a.change(first, Lifecycle(SetRole(Member))),
        b.change(second, Lifecycle(Delete))
    );
    let left = a.find(first).await.unwrap().map(|a| a.membership);
    let right = b.find(second).await.unwrap().map(|a| a.membership);

    let protected = Err(Error::Rejected(Rejection::LastAdministrator));
    match (demote, delete) {
        (Ok(()), denied) => assert_eq!(
            (denied, left, right),
            (
                protected,
                Some(Membership {
                    role: Member,
                    state: Active
                }),
                Some(Membership::ACTIVE_ADMIN)
            )
        ),
        (denied, Ok(())) => assert_eq!(
            (denied, left, right),
            (protected, Some(Membership::ACTIVE_ADMIN), None)
        ),
        other => panic!("neither writer succeeded: {other:?}"),
    }
}

#[tokio::test]
async fn unreadable_administrator_cannot_justify_deleting_the_only_usable_one() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let first = first_admin(&db, "first").await;
    let second = db
        .register(
            Invitation(Administrator),
            username("second"),
            DisplayName::new(8_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    db.change(second, Lifecycle(Activate)).await.unwrap();
    db.write(move |tx| {
        tx.execute(
            "UPDATE accounts SET id=zeroblob(16) WHERE id=?1",
            [second.bytes()],
        )
    })
    .await
    .unwrap();

    let result = db.change(first, Lifecycle(Delete)).await;
    let retained = db.find(first).await.unwrap().map(|a| a.membership);

    assert_eq!(
        (result, retained),
        (Err(Error::InvalidRecord), Some(Membership::ACTIVE_ADMIN))
    );
}

#[tokio::test]
async fn corrupt_identity_is_not_reinterpreted_as_a_missing_account() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    first_admin(&db, "owner").await;
    db.write(|tx| tx.execute("UPDATE accounts SET id=zeroblob(16)", []))
        .await
        .unwrap();

    let result = db.lookup(username("owner")).await;

    assert_eq!(result.map(|_| ()), Err(Error::InvalidRecord));
}
