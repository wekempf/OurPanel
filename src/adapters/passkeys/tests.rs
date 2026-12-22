use super::*;
use fake::{Fake, Faker};

#[test]
fn require_an_exact_https_origin_compatible_with_the_rp_domain() {
    let allowed = [
        "http://panel.test",
        "https://panel.test/path",
        "https://other.test",
        "https://lan.panel.test:8443",
    ]
    .map(|origin| Ceremonies::new("panel.test", origin).is_ok());

    assert_eq!(allowed, [false, false, false, true]);
}

fn challenge(server: &Ceremonies, binding: Key, now: u64) -> Challenge {
    let (_, state) = server.server.start_discoverable_authentication().unwrap();
    server
        .issue(binding, now, Value::Null, State::Discover(state))
        .unwrap()
}

#[test]
fn wrong_session_consumes_the_challenge_even_when_authentication_fails() {
    let server = Ceremonies::new("panel.test", "https://panel.test").unwrap();
    let original = Key(Faker.fake());
    let mut different = original;
    different.0[0] ^= 1;
    let ticket = challenge(&server, original, 1).ticket;

    let accepted = [different, original].map(|binding| server.take(binding, &ticket, 2).is_ok());

    assert_eq!(accepted, [false, false]);
}

#[test]
fn independent_challenges_expire_at_five_minutes_and_cannot_be_replayed() {
    let server = Ceremonies::new("panel.test", "https://panel.test").unwrap();
    let binding = Key(Faker.fake());
    let first = challenge(&server, binding, 1).ticket;
    let second = challenge(&server, binding, 1).ticket;

    let accepted = [(&first, 300), (&first, 300), (&second, 301)]
        .map(|(ticket, now)| server.take(binding, ticket, now).is_ok());

    assert_eq!(accepted, [true, false, false]);
}
