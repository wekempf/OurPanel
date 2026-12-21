use fake::Fake;
use ourpanel::{
    adapters::sqlite::{Database, SCHEMA},
    application::{
        accounts::{Accounts, Change, Registration},
        sessions::{Error, Guest, Revoke, Sessions, Token, Transition},
    },
    identity::{AccountId, Action, DisplayName, Role, Username},
    session::{Activity, ElevationPolicy, Requirement},
};
use std::{sync::Arc, time::Duration};
use tempfile::tempdir;

async fn administrator(db: &Database) -> AccountId {
    db.register(
        Registration::FirstAdministrator,
        Username::new(12_usize.fake()).unwrap(),
        DisplayName::new(8_usize.fake()).unwrap(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn version_two_accounts_can_sign_in_without_persisting_the_bearer_token() {
    use aws_lc_rs::digest;
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use ourpanel::adapters::sqlite::Schema;
    let dir = tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let old = Schema::new(&[include_str!(
        "../src/adapters/sqlite/migrations/0002_accounts.sql"
    )]);
    let db = old.create(&path).await.unwrap();
    let id = administrator(&db).await;
    db.shutdown(Duration::from_secs(2)).await.unwrap();

    let db = Arc::new(SCHEMA.open(&path, None).await.unwrap());
    let manager = Sessions::new(db.clone(), ElevationPolicy::default());
    let issued = manager.login(id, 1).await.unwrap();
    let token = URL_SAFE_NO_PAD.decode(issued.cookie.encode()).unwrap();
    let stored = db
        .read(|db| {
            db.query_row("SELECT token_hash FROM sessions", [], |row| {
                row.get::<_, Vec<u8>>(0)
            })
        })
        .await
        .unwrap();

    assert!(
        stored == digest::digest(&digest::SHA256, &token).as_ref(),
        "expected a SHA-256 digest, not the bearer secret"
    );
}

#[tokio::test]
async fn restart_retains_login_but_not_personal_or_administrative_grants_or_csrf() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let db = Arc::new(SCHEMA.create(&path).await.unwrap());
    let id = administrator(&db).await;
    let manager = Sessions::new(db.clone(), ElevationPolicy::default());
    let login = manager.login(id, 10).await.unwrap();
    let session = manager.authenticated(&login.cookie, 10).await.unwrap();
    let personal = manager
        .transition(&session, Transition::PersonalReauthentication, 11)
        .await
        .unwrap();
    let session = manager.authenticated(&personal.cookie, 11).await.unwrap();
    let elevated = manager
        .transition(&session, Transition::Elevate, 12)
        .await
        .unwrap();
    let session = manager.authenticated(&elevated.cookie, 12).await.unwrap();
    for required in [Requirement::FreshAccount, Requirement::Users] {
        manager.authorize(&session, required, None, 12).unwrap();
    }
    drop(manager);
    Arc::into_inner(db)
        .unwrap()
        .shutdown(Duration::from_secs(2))
        .await
        .unwrap();

    let reopened = Arc::new(SCHEMA.open(&path, None).await.unwrap());
    let manager = Sessions::new(reopened, ElevationPolicy::default());
    let restored = manager.authenticated(&elevated.cookie, 13).await.unwrap();
    let allowed = [
        Requirement::Account,
        Requirement::FreshAccount,
        Requirement::Users,
    ]
    .map(|r| manager.authorize(&restored, r, None, 13));
    let previous = restored.check_csrf(&Token::parse(&elevated.csrf).unwrap());

    assert_eq!(
        (allowed, previous),
        (
            [Ok(()), Err(Error::Forbidden), Err(Error::Forbidden)],
            Err(Error::Csrf)
        )
    );
}

#[tokio::test]
async fn zero_timeout_requires_document_proof_and_exit_rotates_both_tokens() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let manager = Sessions::new(db, ElevationPolicy::minutes(0).unwrap());
    let login = manager.login(id, 0).await.unwrap();
    let ordinary = manager.authenticated(&login.cookie, 0).await.unwrap();
    let elevated = manager
        .transition(&ordinary, Transition::Elevate, 1)
        .await
        .unwrap();
    let proof = Token::parse(elevated.document.as_deref().unwrap()).unwrap();
    let admin = manager.authenticated(&elevated.cookie, 1).await.unwrap();

    let no_document = manager.authorize(&admin, Requirement::Users, None, 2);
    let in_document = manager.authorize(&admin, Requirement::Users, Some(&proof), 2);
    let exited = manager
        .transition(&admin, Transition::Exit, 3)
        .await
        .unwrap();
    let returned = manager.authenticated(&exited.cookie, 3).await.unwrap();
    let old_cookie = manager.authenticated(&elevated.cookie, 3).await.map(|_| ());
    let old_csrf = returned.check_csrf(&Token::parse(&elevated.csrf).unwrap());
    let old_document = manager.authorize(&returned, Requirement::Users, Some(&proof), 3);

    assert_eq!(
        (no_document, in_document, old_cookie, old_csrf, old_document),
        (
            Err(Error::Forbidden),
            Ok(()),
            Err(Error::Unauthorized),
            Err(Error::Csrf),
            Err(Error::Forbidden)
        )
    );
}

#[tokio::test]
async fn failed_rotation_keeps_original_ordinary_session_and_csrf() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let manager = Sessions::new(db.clone(), ElevationPolicy::default());
    let login = manager.login(id, 1).await.unwrap();
    let session = manager.authenticated(&login.cookie, 1).await.unwrap();
    db.write(|tx|tx.execute_batch("CREATE TRIGGER reject BEFORE UPDATE OF token_hash ON sessions BEGIN SELECT RAISE(ABORT,'synthetic'); END")).await.unwrap();

    let failed = manager
        .transition(&session, Transition::Elevate, 2)
        .await
        .map(|_| ());
    let retained = manager.authenticated(&login.cookie, 2).await.unwrap();
    let csrf = retained.check_csrf(&Token::parse(&login.csrf).unwrap());
    let restricted = manager.authorize(&retained, Requirement::Users, None, 2);

    assert_eq!(
        (failed, csrf, restricted),
        (Err(Error::Unavailable), Ok(()), Err(Error::Forbidden))
    );
}

#[tokio::test]
async fn activity_checkpoints_are_coalesced_and_background_work_never_extends_login() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let manager = Sessions::new(db.clone(), ElevationPolicy::default());
    let login = manager.login(id, 100).await.unwrap();
    let mut checkpoints = Vec::new();

    for (at, kind) in [
        (399, Activity::Interaction),
        (400, Activity::Interaction),
        (701, Activity::Background),
    ] {
        let session = manager.authenticated(&login.cookie, at).await.unwrap();
        manager.activity(&session, kind, None, at).await.unwrap();
        checkpoints.push(
            db.read(|db| {
                db.query_row("SELECT last_active FROM sessions", [], |row| {
                    row.get::<_, i64>(0)
                })
            })
            .await
            .unwrap(),
        );
    }
    let expired = manager
        .authenticated(&login.cookie, 400 + 7_776_000)
        .await
        .map(|_| ());

    assert_eq!(
        (checkpoints, expired),
        (vec![100, 400, 400], Err(Error::Unauthorized))
    );
}

#[tokio::test]
async fn ordinary_interaction_does_not_extend_elevation_and_expired_activity_cannot_revive_it() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let manager = Sessions::new(db, ElevationPolicy::default());
    let login = manager.login(id, 0).await.unwrap();
    let session = manager.authenticated(&login.cookie, 0).await.unwrap();
    let elevated = manager
        .transition(&session, Transition::Elevate, 1)
        .await
        .unwrap();

    let admin = manager.authenticated(&elevated.cookie, 120).await.unwrap();
    manager
        .activity(&admin, Activity::Administration, None, 120)
        .await
        .unwrap();
    let admin = manager.authenticated(&elevated.cookie, 239).await.unwrap();
    manager
        .activity(&admin, Activity::Interaction, None, 239)
        .await
        .unwrap();
    let admin = manager.authenticated(&elevated.cookie, 240).await.unwrap();
    let access = [239, 240].map(|now| manager.authorize(&admin, Requirement::Users, None, now));
    let late = manager
        .activity(&admin, Activity::Administration, None, 240)
        .await;

    assert_eq!(
        (access, late),
        ([Ok(()), Err(Error::Forbidden)], Err(Error::Forbidden))
    );
}

#[tokio::test]
async fn role_changes_cannot_revive_elevation_or_allow_a_stale_rotation() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let other = db
        .register(
            Registration::Invitation(Role::Administrator),
            Username::new(15_usize.fake()).unwrap(),
            DisplayName::new(10_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    db.change(other, Change::Lifecycle(Action::Activate))
        .await
        .unwrap();
    let manager = Sessions::new(db.clone(), ElevationPolicy::default());
    let login = manager.login(id, 1).await.unwrap();
    let ordinary = manager.authenticated(&login.cookie, 1).await.unwrap();
    let elevated = manager
        .transition(&ordinary, Transition::Elevate, 2)
        .await
        .unwrap();
    let before = manager.authenticated(&elevated.cookie, 2).await.unwrap();

    for role in [Role::Member, Role::Administrator] {
        db.change(id, Change::Lifecycle(Action::SetRole(role)))
            .await
            .unwrap();
    }
    let stale = manager
        .transition(&before, Transition::Elevate, 3)
        .await
        .map(|_| ());
    let after = manager.authenticated(&elevated.cookie, 3).await.unwrap();
    let access = manager.authorize(&after, Requirement::Users, None, 3);

    assert_eq!(
        (stale, access),
        (Err(Error::Unauthorized), Err(Error::Forbidden))
    );
}

#[tokio::test]
async fn disabled_reset_and_deleted_accounts_lose_all_devices() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    administrator(&db).await;
    let member = db
        .register(
            Registration::Invitation(Role::Member),
            Username::new(15_usize.fake()).unwrap(),
            DisplayName::new(10_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    let manager = Sessions::new(db.clone(), ElevationPolicy::default());
    let mut outcomes = Vec::new();

    for (enable, remove) in [
        (Action::Activate, Action::Disable),
        (Action::Reactivate, Action::ResetCredentials),
        (Action::Activate, Action::Delete),
    ] {
        db.change(member, Change::Lifecycle(enable)).await.unwrap();
        let a = manager.login(member, 1).await.unwrap();
        let b = manager.login(member, 1).await.unwrap();
        db.change(member, Change::Lifecycle(remove)).await.unwrap();
        for cookie in [a.cookie, b.cookie] {
            outcomes.push(manager.authenticated(&cookie, 2).await.map(|_| ()));
        }
        outcomes.push(manager.login(member, 2).await.map(|_| ()));
    }

    assert_eq!(outcomes, [Err(Error::Unauthorized); 9]);
}

#[tokio::test]
async fn revoking_another_device_requires_personal_reauthentication_and_respects_ownership() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let member = db
        .register(
            Registration::Invitation(Role::Member),
            Username::new(15_usize.fake()).unwrap(),
            DisplayName::new(10_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    db.change(member, Change::Lifecycle(Action::Activate))
        .await
        .unwrap();
    let manager = Sessions::new(db, ElevationPolicy::default());
    let primary = manager.login(id, 1).await.unwrap();
    let second = manager.login(id, 2).await.unwrap();
    let foreign = manager.login(member, 3).await.unwrap();
    let session = manager.authenticated(&primary.cookie, 3).await.unwrap();
    let own = manager
        .authenticated(&second.cookie, 3)
        .await
        .unwrap()
        .device()
        .unwrap();
    let other = manager
        .authenticated(&foreign.cookie, 3)
        .await
        .unwrap()
        .device()
        .unwrap();

    let denied = manager.revoke(&session, Revoke::Device(own), 3).await;
    let fresh = manager
        .transition(&session, Transition::PersonalReauthentication, 4)
        .await
        .unwrap();
    let session = manager.authenticated(&fresh.cookie, 4).await.unwrap();
    let wrong = manager.revoke(&session, Revoke::Device(other), 4).await;
    manager
        .revoke(&session, Revoke::Device(own), 4)
        .await
        .unwrap();
    let remaining = manager.devices(&session, 4).await.unwrap().len();
    manager
        .revoke(&session, Revoke::Everywhere, 4)
        .await
        .unwrap();
    let mut results = Vec::new();
    for cookie in [fresh.cookie, second.cookie, foreign.cookie] {
        results.push(manager.authenticated(&cookie, 5).await.map(|_| ()));
    }

    assert_eq!(
        (denied, wrong, remaining, results),
        (
            Err(Error::Forbidden),
            Err(Error::Unauthorized),
            1,
            vec![Err(Error::Unauthorized), Err(Error::Unauthorized), Ok(())]
        )
    );
}

#[tokio::test]
async fn current_device_sign_out_needs_no_fresh_authentication_and_cannot_be_undone_by_rotation() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let manager = Sessions::new(db, ElevationPolicy::default());
    let first = manager.login(id, 1).await.unwrap();
    let other = manager.login(id, 1).await.unwrap();
    let session = manager.authenticated(&first.cookie, 2).await.unwrap();

    manager.revoke(&session, Revoke::Current, 2).await.unwrap();
    let stale = manager
        .transition(&session, Transition::Elevate, 3)
        .await
        .map(|_| ());
    let second = manager.authenticated(&other.cookie, 3).await.map(|_| ());

    assert_eq!((stale, second), (Err(Error::Unauthorized), Ok(())));
}

#[tokio::test]
async fn an_expired_request_snapshot_cannot_renew_or_elevate() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let manager = Sessions::new(db, ElevationPolicy::default());
    let login = manager.login(id, 0).await.unwrap();
    let session = manager
        .authenticated(&login.cookie, 7_775_999)
        .await
        .unwrap();

    let renewed = manager
        .activity(&session, Activity::Interaction, None, 7_776_000)
        .await;
    let elevated = manager
        .transition(&session, Transition::Elevate, 7_776_000)
        .await
        .map(|_| ());

    assert_eq!([renewed, elevated], [Err(Error::Unauthorized); 2]);
}

#[tokio::test]
async fn guest_capacity_evicts_oldest_activity_without_displacing_an_authenticated_session() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = administrator(&db).await;
    let manager = Sessions::new(db, ElevationPolicy::default());
    let login = manager.login(id, 0).await.unwrap();
    let first = manager.anonymous(Guest::Http, 1).unwrap();
    let second = manager.anonymous(Guest::Http, 2).unwrap();
    for at in 3..=1024 {
        manager.anonymous(Guest::Http, at).unwrap();
    }
    let active = manager.guest(&first.cookie, Guest::Http, 1025).unwrap();
    manager
        .activity(&active, Activity::Interaction, None, 1025)
        .await
        .unwrap();

    manager.anonymous(Guest::Https, 1026).unwrap();
    let guests =
        [first, second].map(|issued| manager.guest(&issued.cookie, Guest::Http, 1026).map(|_| ()));
    let user = manager.authenticated(&login.cookie, 1026).await.map(|_| ());

    assert_eq!((guests, user), ([Ok(()), Err(Error::Unauthorized)], Ok(())));
}

#[tokio::test]
async fn anonymous_http_and_https_cookies_are_not_interchangeable_or_persistent() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let manager = Sessions::new(db.clone(), ElevationPolicy::default());
    let login = manager.anonymous(Guest::Http, 10).unwrap();

    let secure = manager.guest(&login.cookie, Guest::Https, 11).map(|_| ());
    let authenticated = manager.authenticated(&login.cookie, 11).await.map(|_| ());
    let restarted = Sessions::new(db, ElevationPolicy::default());
    let restored = restarted.guest(&login.cookie, Guest::Http, 11).map(|_| ());

    assert_eq!(
        [secure, authenticated, restored],
        [Err(Error::Unauthorized); 3]
    );
}
