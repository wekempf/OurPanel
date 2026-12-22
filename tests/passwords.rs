use fake::Fake;
use ourpanel::{
    adapters::{
        passwords::{self, Outcome, ThrottleKey},
        sqlite::SCHEMA,
    },
    application::{
        accounts::{Accounts, Registration},
        passwords::{Admission, Error, Passwords, authenticate},
    },
    identity::{DisplayName, Username},
    password::{Password, Policy},
};
use std::{net::IpAddr, time::Duration};
use tempfile::tempdir;

#[tokio::test]
async fn independent_production_verifiers_accept_a_normalized_password() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("throttle.key");
    ThrottleKey::create(&file).unwrap();
    let key = ThrottleKey::load(&file).unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let name = Username::new(12_usize.fake()).unwrap();
    let id = db
        .register(
            Registration::FirstAdministrator,
            name.clone(),
            DisplayName::new(12_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    let value = format!("{}é ", 24_usize.fake::<String>());
    let mut saved = Vec::new();
    for _ in 0..2 {
        let verifier = passwords::prepare(Policy::default(), Password::parse(&value).unwrap())
            .await
            .unwrap();
        db.set_password(id, verifier).await.unwrap();
        saved.push(
            db.read(|db| {
                db.query_row("SELECT verifier FROM passwords", [], |r| {
                    r.get::<_, String>(0)
                })
            })
            .await
            .unwrap(),
        );
    }

    let result = authenticate(
        &db,
        &key,
        "192.0.2.1".parse().unwrap(),
        name,
        &value.replace('é', "e\u{301}"),
        1,
    )
    .await
    .unwrap();

    assert!(result == id);
    assert!(saved[0] != saved[1], "salts must be independent");
    assert!(
        saved
            .iter()
            .all(|phc| phc.starts_with("$argon2id$v=19$m=65536,t=3,p=4$"))
    );
}

#[tokio::test]
async fn only_success_upgrades_an_older_verifier_and_clears_only_account_failures() {
    use argon2::{Algorithm, Argon2, Params, Version, password_hash::PasswordHasher};
    let dir = tempdir().unwrap();
    let file = dir.path().join("throttle.key");
    ThrottleKey::create(&file).unwrap();
    let key = ThrottleKey::load(&file).unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let name = Username::new(12_usize.fake()).unwrap();
    let id = db
        .register(
            Registration::FirstAdministrator,
            name.clone(),
            DisplayName::new(12_usize.fake()).unwrap(),
        )
        .await
        .unwrap();
    let value = 24_usize.fake::<String>();
    let source = "192.0.2.1".parse().unwrap();
    let old = Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(8192, 1, 1, Some(32)).unwrap(),
    )
    .hash_password(value.as_bytes())
    .unwrap()
    .to_string();
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO passwords(account,verifier) VALUES(?1,?2)",
            tokio_rusqlite::rusqlite::params![id.bytes(), old],
        )
    })
    .await
    .unwrap();

    let failure = authenticate(&db, &key, source, name.clone(), &format!("{value} "), 10).await;
    let unchanged = db
        .read(|db| {
            db.query_row(
                "SELECT verifier LIKE '%m=8192,t=1,p=1%' FROM passwords",
                [],
                |r| r.get::<_, bool>(0),
            )
        })
        .await
        .unwrap();
    let result = authenticate(&db, &key, source, name, &value, 11).await;
    let observation = db
        .read(|db| {
            db.query_row(
                "SELECT verifier LIKE '%m=65536,t=3,p=4%',
                (SELECT count(*) FROM password_failures),
                (SELECT length(bucket) FROM password_failures) FROM passwords",
                [],
                |r| {
                    Ok((
                        r.get::<_, bool>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
        })
        .await
        .unwrap();

    assert!(matches!(failure, Err(Error::Denied)));
    assert!(unchanged);
    assert!(result == Ok(id));
    assert_eq!(observation, (true, 1, 32));
}

#[tokio::test]
async fn source_and_unknown_name_throttles_are_independent_and_survive_restart() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("throttle.key");
    ThrottleKey::create(&file).unwrap();
    let key = ThrottleKey::load(&file).unwrap();
    let path = dir.path().join("panel.db");
    let db = SCHEMA.create(&path).await.unwrap();
    let ip: IpAddr = "192.0.2.1".parse().unwrap();
    let name = Username::new("First".into()).unwrap();
    for _ in 0..4 {
        let Admission::Allowed(attempt, None) = db
            .admit(name.clone(), key.unknown(&name), key.source(ip), 0)
            .await
            .unwrap()
        else {
            panic!("unexpected delay")
        };
        assert!(matches!(
            db.finish(attempt, Outcome::Rejected, 0).await,
            Err(Error::Denied)
        ));
    }
    db.shutdown(Duration::from_secs(2)).await.unwrap();

    let db = SCHEMA.open(&path, None).await.unwrap();
    let key = ThrottleKey::load(&file).unwrap();
    let mut delayed = Vec::new();
    for (user, source, at) in [
        ("first", "192.0.2.2", 29),
        ("second", "::ffff:192.0.2.1", 29),
        ("second", "192.0.2.2", 29),
        ("first", "192.0.2.1", 30),
    ] {
        let login = Username::new(user.into()).unwrap();
        let result = db
            .admit(
                login.clone(),
                key.unknown(&login),
                key.source(source.parse().unwrap()),
                at,
            )
            .await
            .unwrap();
        delayed.push(matches!(result, Admission::Delayed));
    }

    assert_eq!(delayed, [true, true, false, false]);
}
