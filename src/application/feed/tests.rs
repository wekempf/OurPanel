use super::{Duration, Feed, Period, Work, time};

#[tokio::test(start_paused = true)]
async fn a_manual_refresh_does_not_move_the_server_tick_without_browsers() {
    let today = Period::parse("2026-12-24", "2026-12-25", "UTC".into()).unwrap();
    let feed = Feed::default();
    let start = time::Instant::now();
    let observe = async {
        feed.wake.notified().await;
        feed.work.lock().unwrap().waiting.clear();
        time::sleep(Duration::from_secs(240)).await;
        feed.schedule(today.clone(), true);
        feed.wake.notified().await;
        feed.work.lock().unwrap().waiting.clear();
        feed.wake.notified().await;
        (start.elapsed(), feed.work.lock().unwrap().take())
    };

    let tick = tokio::select! {
        ()=feed.run_schedule(||today.clone())=>unreachable!(),
        tick=observe=>tick,
    };

    assert_eq!(tick, (Duration::from_secs(300), Some(today)));
}

#[test]
fn scheduled_and_manual_refreshes_share_a_queued_or_active_window() {
    let day = Period::parse("2026-12-23", "2026-12-24", "UTC".into()).unwrap();
    let mut work = Work::default();
    work.schedule(day.clone(), false);

    work.schedule(day.clone(), true);
    let first = work.take();
    work.schedule(day.clone(), true);

    assert_eq!((first, work.waiting.len()), (Some(day), 0));
}

#[test]
fn adjacent_weeks_keep_civil_boundaries_across_daylight_saving() {
    let zone = "America/New_York";
    let week = Period::parse("2026-03-08", "2026-03-15", zone.into()).unwrap();

    let adjacent = week.neighbors().collect::<Vec<_>>();

    assert_eq!(
        adjacent,
        [
            Period::parse("2026-03-01", "2026-03-08", zone.into()).unwrap(),
            Period::parse("2026-03-15", "2026-03-22", zone.into()).unwrap()
        ]
    );
}
