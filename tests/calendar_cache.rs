use fake::Fake;
use ourpanel::{
    adapters::sqlite::{Database, SCHEMA},
    application::{
        connection::{Connections, Selection},
        feed::{Period, Refresh},
    },
};
use uuid::Uuid;

async fn connect(db: &Database, revision: i64) {
    let secret = Uuid::new_v4();
    db.reserve(secret).await.unwrap();
    let selection = Selection {
        secret,
        reference: 20_usize.fake(),
        name: 10_usize.fake(),
    };
    assert!(db.replace(revision, Some(selection)).await.unwrap());
}

#[tokio::test]
async fn incomplete_and_failed_attempts_preserve_the_last_complete_window_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.db");
    let db = SCHEMA.create(&path).await.unwrap();
    connect(&db, 0).await;
    let period = Period::parse("2026-12-01", "2027-01-01", "UTC".into()).unwrap();
    let original = serde_json::json!([{"title":10_usize.fake::<String>()}]).to_string();
    db.save_refresh(period.clone(), 1, 100, Refresh::Complete(original.clone()))
        .await
        .unwrap();
    db.shutdown(std::time::Duration::from_secs(2))
        .await
        .unwrap();
    let db = SCHEMA.open(&path, None).await.unwrap();

    for (at, result, outcome) in [
        (200, Refresh::Incomplete("[]".into()), "incomplete"),
        (300, Refresh::Failed, "failed"),
        (400, Refresh::Authentication, "authentication"),
    ] {
        db.save_refresh(period.clone(), 1, at, result)
            .await
            .unwrap();
        let cached = db.cached(&period).await.unwrap().unwrap();

        assert_eq!(
            (
                cached.successful,
                cached.events.as_ref(),
                cached.outcome.as_deref(),
                cached.attempted
            ),
            (Some(100), Some(&original), Some(outcome), Some(at))
        );
    }
}

#[tokio::test]
async fn switching_rejects_a_late_response_and_disconnect_erases_cached_content() {
    let dir = tempfile::tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    connect(&db, 0).await;
    let key = Period::parse("2026-12-01", "2026-12-02", "UTC".into()).unwrap();
    let data =
        || Refresh::Complete(serde_json::json!([{"title":10_usize.fake::<String>()}]).to_string());
    db.save_refresh(key.clone(), 1, 100, data()).await.unwrap();

    connect(&db, 1).await;
    db.save_refresh(key.clone(), 1, 200, data()).await.unwrap();
    let switched = db.cached(&key).await.unwrap().unwrap();
    db.save_refresh(key, 2, 300, data()).await.unwrap();
    db.replace(2, None).await.unwrap();
    let remaining = db.cache_periods().await.unwrap();

    assert_eq!((switched.events, remaining), (None, vec![]));
}

#[tokio::test]
async fn a_provider_edit_expires_day_and_month_without_discarding_the_last_good_events() {
    let dir = tempfile::tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    connect(&db, 0).await;
    let day = Period::parse("2027-01-04", "2027-01-05", "UTC".into()).unwrap();
    let month = Period::parse("2027-01-01", "2027-02-01", "Europe/Paris".into()).unwrap();
    let data = serde_json::json!([{"title":10_usize.fake::<String>()}]).to_string();
    for period in [day.clone(), month.clone()] {
        db.save_refresh(period, 1, 100, Refresh::Complete(data.clone()))
            .await
            .unwrap();
    }

    db.expire_calendar_windows(1).await.unwrap();

    for period in [day, month] {
        let cached = db.cached(&period).await.unwrap().unwrap();
        assert_eq!(
            (cached.attempted, cached.successful, cached.events.as_ref()),
            (Some(0), Some(100), Some(&data))
        );
    }
}

#[tokio::test]
async fn a_successful_empty_report_removes_deleted_events_only_from_its_window() {
    let dir = tempfile::tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("panel.db")).await.unwrap();
    connect(&db, 0).await;
    let key = Period::parse("2026-12-01", "2026-12-02", "UTC".into()).unwrap();
    let other = Period::parse("2026-12-01", "2026-12-02", "Europe/Paris".into()).unwrap();
    let data = serde_json::json!([{"title":10_usize.fake::<String>()}]).to_string();
    for period in [key.clone(), other.clone()] {
        db.save_refresh(period, 1, 100, Refresh::Complete(data.clone()))
            .await
            .unwrap();
    }

    db.save_refresh(key.clone(), 1, 200, Refresh::Complete("[]".into()))
        .await
        .unwrap();
    let cleared = db.cached(&key).await.unwrap().unwrap();
    let retained = db.cached(&other).await.unwrap().unwrap();

    assert_eq!(
        (cleared.events, retained.events),
        (Some("[]".into()), Some(data))
    );
}
