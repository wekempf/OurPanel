use super::*;
use fake::{Fake, Faker};

#[test]
fn retry_after_http_date_uses_the_remaining_time() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10);

    let delay = retry_delay("Thu, 01 Jan 1970 00:00:15 GMT", now);

    assert_eq!(delay, Some(Duration::from_secs(5)));
}

#[test]
fn oversized_retry_after_cannot_trigger_an_early_retry() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(Faker.fake::<u32>().into());

    let delay = retry_delay("18446744073709551616", now);

    assert_eq!(delay, Some(Duration::from_secs(u64::MAX)));
}
