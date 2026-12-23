use super::*;
use fake::Fake;
use jiff::civil::date;

#[test]
fn a_one_time_errand_needs_no_date_or_successor() {
    let errand = Schedule::new(None, Repeat::Once).unwrap();

    let next = errand.next(date(2027, 1, 1));

    assert_eq!(next, Ok(None));
}
#[test]
fn a_chore_needs_a_first_due_date() {
    let result = Schedule::new(None, Repeat::Weekly);

    assert_eq!(result, Err(Invalid::MissingDate));
}
#[test]
fn a_late_weekly_chore_stays_on_its_original_weekday() {
    let weekly = Schedule::new(Some(date(2026, 12, 23)), Repeat::Weekly).unwrap();

    let next = weekly.next(date(2027, 1, 1)).unwrap().unwrap();

    assert_eq!(next.due(), Some(date(2027, 1, 6)));
}
#[test]
fn checking_off_tomorrows_chore_early_does_not_recreate_it() {
    let daily = Schedule::new(Some(date(2026, 12, 31)), Repeat::Daily).unwrap();

    let next = daily.next(date(2026, 12, 30)).unwrap().unwrap();

    assert_eq!(next.due(), Some(date(2027, 1, 1)));
}
#[test]
fn a_month_end_chore_returns_to_the_31st_after_leap_day() {
    let january = Schedule::new(Some(date(2028, 1, 31)), Repeat::Monthly).unwrap();

    let february = january.next(date(2028, 1, 31)).unwrap().unwrap();
    let march = february.next(date(2028, 2, 29)).unwrap().unwrap();

    assert_eq!(
        (february.due(), march.due()),
        (Some(date(2028, 2, 29)), Some(date(2028, 3, 31)))
    );
}
#[test]
fn a_blank_title_is_not_a_task() {
    let schedule = Schedule::new(None, Repeat::Once).unwrap();
    let person = 10_usize.fake::<String>();

    let result = Task::new("  ", &person, schedule);

    assert!(matches!(result, Err(Invalid::Title)));
}
