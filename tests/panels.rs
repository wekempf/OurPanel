use fake::Fake;
use ourpanel::{
    adapters::sqlite::SCHEMA,
    application::panels::{Error, Panels},
    identity::DisplayName,
};
use std::time::Duration;
use tempfile::tempdir;

#[tokio::test]
async fn a_panel_survives_restart_without_any_account_or_session() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let db = SCHEMA.create(&path).await.unwrap();
    let token = db.designate(None, None, 11).await.unwrap();
    let id = db.panel(&token).await.unwrap().unwrap();
    db.shutdown(Duration::from_secs(2)).await.unwrap();

    let reopened = SCHEMA.open(&path, None).await.unwrap();
    let recovered = reopened.panel(&token).await.unwrap();
    let counts = reopened
        .read(|db| {
            db.query_row(
                "SELECT (SELECT count(*) FROM sessions),(SELECT count(*) FROM accounts)",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
        })
        .await
        .unwrap();

    assert_eq!((recovered, counts), (Some(id), (0, 0)));
}

#[tokio::test]
async fn revoking_one_of_two_identically_named_profiles_leaves_the_other_registered() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let name = DisplayName::new(12_usize.fake()).unwrap();
    let first = db.designate(None, Some(name.clone()), 1).await.unwrap();
    let second = db.designate(None, Some(name), 2).await.unwrap();
    let remove = db.panel(&first).await.unwrap().unwrap();

    db.revoke_panel(remove).await.unwrap();
    let removed = db.panel(&first).await.unwrap();
    let remaining = db.panel(&second).await.unwrap();
    let listed = db.panels().await.unwrap();

    let ids: Vec<_> = listed.iter().map(|panel| panel.id).collect();

    assert_eq!(
        (removed, ids),
        (None, vec![remaining.expect("second profile remains")])
    );
}

#[tokio::test]
async fn repeat_designation_cannot_orphan_the_current_profile() {
    let dir = tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    let first = db.designate(None, None, 1).await.unwrap();

    let duplicate = db.designate(Some(&first), None, 2).await.err();
    let original = db.panel(&first).await.unwrap();

    assert_eq!(
        (duplicate, original.is_some()),
        (Some(Error::AlreadyRegistered), true)
    );
}
