use fake::Fake;
use ourpanel::{
    adapters::{
        passkeys::{Ceremonies, Enrollment, Subject},
        sqlite::{Database, SCHEMA},
    },
    application::{
        accounts::{Accounts, Registration},
        passkeys::{Error, Label, Methods, Store},
        sessions::{Guest, Sessions},
    },
    identity::{AccountId, DisplayName, Username},
    session::ElevationPolicy,
};
use std::sync::Arc;
use tempfile::tempdir;
use tokio_rusqlite::rusqlite::params;

async fn owner(db: &Database) -> AccountId {
    db.register(
        Registration::FirstAdministrator,
        Username::new(12_usize.fake()).unwrap(),
        DisplayName::new(12_usize.fake()).unwrap(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn enrollment_requires_resident_keys_and_user_verification() {
    let dir = tempdir().unwrap();
    let db = Arc::new(SCHEMA.create(&dir.path().join("panel.db")).await.unwrap());
    let id = owner(&db).await;
    let manager = Sessions::new(db, ElevationPolicy::default());
    let issued = manager.login(id, 1).await.unwrap();
    let session = manager.authenticated(&issued.cookie, 2).await.unwrap();
    let server = Ceremonies::new("panel.test", "https://panel.test").unwrap();
    let subject = Subject {
        owner: id,
        username: &Username::new(12_usize.fake()).unwrap(),
        display: &DisplayName::new(12_usize.fake()).unwrap(),
    };

    let challenge = server
        .enroll(&session, Enrollment::Add, subject, &[], 2)
        .unwrap();
    let selection = &challenge.options["publicKey"]["authenticatorSelection"];

    assert_eq!(
        (
            selection["residentKey"].as_str(),
            selection["userVerification"].as_str()
        ),
        (Some("required"), Some("required"))
    );
}

#[tokio::test]
async fn discoverable_login_uses_an_explicit_prompt_without_a_username() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let manager = Sessions::new(Arc::new(db), ElevationPolicy::default());
    let issued = manager.anonymous(Guest::Https, 1).unwrap();
    let session = manager.guest(&issued.cookie, Guest::Https, 2).unwrap();
    let server = Ceremonies::new("panel.test", "https://panel.test").unwrap();

    let options = server.discover(&session, 2).unwrap().options;
    let public = &options["publicKey"];

    assert_eq!(
        (
            options.get("mediation"),
            public["userVerification"].as_str(),
            public["allowCredentials"].as_array().map(Vec::len)
        ),
        (None, Some("required"), Some(0))
    );
}

#[tokio::test]
async fn concurrent_revocation_cannot_remove_the_last_permitted_method() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let db = SCHEMA.create(&path).await.unwrap();
    let other = SCHEMA.open(&path, None).await.unwrap();
    let id = owner(&db).await;
    db.write(move|tx|tx.execute("INSERT INTO passkeys VALUES(x'01',?1,'First','{}',1,NULL),(x'02',?1,'Second','{}',2,NULL)",[id.bytes()])).await.unwrap();

    let (left, right) = tokio::join!(
        db.remove_passkey(id, vec![1], Methods::Passkeys),
        other.remove_passkey(id, vec![2], Methods::Passkeys)
    );

    assert!(
        matches!(
            (&left, &right),
            (Ok(()), Err(Error::LastMethod)) | (Err(Error::LastMethod), Ok(()))
        ),
        "{left:?} / {right:?}"
    );
}

#[tokio::test]
async fn renaming_a_passkey_cannot_reuse_another_label_on_that_account() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let id = owner(&db).await;
    db.write(move|tx|tx.execute("INSERT INTO passkeys VALUES(x'01',?1,'First','{}',1,NULL),(x'02',?1,'Second','{}',2,NULL)",params![id.bytes()])).await.unwrap();

    let result = db
        .rename_passkey(id, vec![1], Label::new("Second").unwrap())
        .await;

    assert_eq!(result, Err(Error::Duplicate));
}
