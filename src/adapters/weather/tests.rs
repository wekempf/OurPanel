use super::*;
use fake::Fake;

#[test]
fn imperial_output_converts_temperature_and_wind_and_describes_snow() {
    let input=br#"{"current":{"time":1000,"temperature_2m":-2,"apparent_temperature":-5,"weather_code":71,"wind_speed_10m":16,"relative_humidity_2m":77,"is_day":1}}"#;

    let reading = parse(input, Units::Imperial, 1000).unwrap();

    assert_eq!(
        (
            reading.temperature,
            reading.unit,
            reading.feels,
            reading.wind,
            reading.speed,
            reading.condition
        ),
        (28, "°F", 23, 10, "mph", "Light snow")
    );
}

#[test]
fn a_failed_update_marks_the_last_observation_stale_until_it_expires() {
    let input=br#"{"current":{"time":1000,"temperature_2m":22,"apparent_temperature":21,"weather_code":0,"wind_speed_10m":0,"relative_humidity_2m":60,"is_day":0}}"#;
    let mut cache = Cache::default();
    cache.record(Some(parse(input, Units::Metric, 1000).unwrap()));

    let before = cache.view(1000);
    cache.record(None);
    let stale = cache.view(1001);
    let expired = cache.view(1000 + EXPIRE);

    assert!(matches!(
        (before, stale, expired),
        (
            View::Current { .. },
            View::Stale {
                reading: Observation {
                    time: 1000,
                    temperature: 22,
                    condition: "Clear night",
                    ..
                }
            },
            View::Unavailable
        )
    ));
}

#[test]
fn unknown_codes_never_become_clear_sky() {
    let invalid = (100_u8..=255).fake::<u8>();
    let input = serde_json::json!({"current":{"time":1000,"temperature_2m":22,"apparent_temperature":21,"weather_code":invalid,"wind_speed_10m":0,"relative_humidity_2m":60,"is_day":1}});

    let result = parse(input.to_string().as_bytes(), Units::Metric, 1000);

    assert!(matches!(result, Err(Failure::MalformedResponse)));
}

#[test]
fn only_tenths_of_degrees_reach_the_provider() {
    let config = Weather {
        latitude: 12.34567,
        longitude: -45.67891,
        units: Units::Metric,
    };

    let url = url(config);

    assert!(
        url.starts_with("https://api.open-meteo.com/v1/forecast?latitude=12.3&longitude=-45.7&")
    );
}
