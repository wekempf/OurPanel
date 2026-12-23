//! Fixed Open-Meteo endpoint. Coordinates stay in the operator configuration
//! and the outbound query, never the browser response or failure diagnostics.
use super::{
    bootstrap::{Units, Weather},
    outbound::{self, Connection, Failure, Policy, Replay},
};
use crate::telemetry::Telemetry;
use serde::{Deserialize, Serialize};
use std::{sync::RwLock, time::Duration};
use tokio::time::{self, MissedTickBehavior};

const LIMIT: usize = 32 * 1024;
const FRESH: i64 = 45 * 60;
const EXPIRE: i64 = 3 * 60 * 60;

#[derive(Deserialize)]
struct Report {
    current: Current,
}
#[derive(Deserialize)]
struct Current {
    time: i64,
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: u8,
    wind_speed_10m: f64,
    weather_code: u8,
    is_day: u8,
}
#[derive(Clone, Copy, Serialize)]
pub(crate) struct Observation {
    time: i64,
    temperature: i16,
    feels: i16,
    humidity: u8,
    wind: u16,
    unit: &'static str,
    speed: &'static str,
    condition: &'static str,
    icon: &'static str,
}
#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub(crate) enum View {
    Unavailable,
    Current { reading: Observation },
    Stale { reading: Observation },
}
#[derive(Default)]
struct Cache {
    last: Option<Observation>,
    failed: bool,
}
impl Cache {
    fn record(&mut self, result: Option<Observation>) {
        if let Some(reading) = result
            && self.last.is_none_or(|last| reading.time >= last.time)
        {
            self.last = Some(reading);
            self.failed = false;
        } else {
            self.failed = true;
        }
    }
    fn view(&self, now: i64) -> View {
        let Some(reading) = self.last else {
            return View::Unavailable;
        };
        let age = now.saturating_sub(reading.time);
        if !(-300..EXPIRE).contains(&age) {
            View::Unavailable
        } else if self.failed || age >= FRESH {
            View::Stale { reading }
        } else {
            View::Current { reading }
        }
    }
}

fn parse(bytes: &[u8], units: Units, now: i64) -> Result<Observation, Failure> {
    let invalid = Failure::MalformedResponse;
    let data = serde_json::from_slice::<Report>(bytes)
        .map_err(|_| invalid)?
        .current;
    if !(-300..EXPIRE).contains(&now.saturating_sub(data.time))
        || data.relative_humidity_2m > 100
        || data.is_day > 1
        || !(-120.0..=80.0).contains(&data.temperature_2m)
        || !(-160.0..=120.0).contains(&data.apparent_temperature)
        || !(0.0..=500.0).contains(&data.wind_speed_10m)
    {
        return Err(invalid);
    }
    let (condition, icon) = match data.weather_code {
        0 if data.is_day == 0 => ("Clear night", "☾"),
        0 => ("Clear sky", "☀"),
        1 => ("Mainly clear", if data.is_day == 0 { "☾" } else { "☀" }),
        2 => ("Partly cloudy", "☁"),
        3 => ("Overcast", "☁"),
        45 | 48 => ("Fog", "≋"),
        51 | 53 | 55 => ("Drizzle", "☂"),
        56 | 57 => ("Freezing drizzle", "☂"),
        61 => ("Light rain", "☂"),
        63 => ("Rain", "☂"),
        65 => ("Heavy rain", "☂"),
        66 | 67 => ("Freezing rain", "☂"),
        71 => ("Light snow", "❄"),
        73 | 77 => ("Snow", "❄"),
        75 => ("Heavy snow", "❄"),
        80..=82 => ("Rain showers", "☂"),
        85 | 86 => ("Snow showers", "❄"),
        95 => ("Thunderstorm", "⚡"),
        96 | 99 => ("Thunderstorm with hail", "⚡"),
        _ => return Err(invalid),
    };
    let (unit, speed, wind) = match units {
        Units::Metric => ("°C", "km/h", data.wind_speed_10m),
        Units::Imperial => ("°F", "mph", data.wind_speed_10m / 1.609344),
    };
    let temperature = |c: f64| {
        match units {
            Units::Metric => c,
            Units::Imperial => c * 1.8 + 32.0,
        }
        .round() as i16
    };
    Ok(Observation {
        time: data.time,
        temperature: temperature(data.temperature_2m),
        feels: temperature(data.apparent_temperature),
        humidity: data.relative_humidity_2m,
        wind: wind.round() as u16,
        unit,
        speed,
        condition,
        icon,
    })
}

pub struct Forecast {
    client: Option<reqwest::Client>,
    connection: Option<Connection>,
    config: Weather,
    cache: RwLock<Cache>,
}
fn url(config: Weather) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.1}&longitude={:.1}&timeformat=unixtime&current=temperature_2m,apparent_temperature,weather_code,relative_humidity_2m,wind_speed_10m,is_day",
        config.latitude, config.longitude
    )
}
impl Forecast {
    pub fn new(config: Weather, telemetry: Telemetry, builder: reqwest::ClientBuilder) -> Self {
        Self {
            client: outbound::client_with(builder.https_only(true)).ok(),
            connection: Connection::new(Policy::default(), telemetry).ok(),
            config,
            cache: RwLock::default(),
        }
    }
    async fn read(&self) -> Option<Observation> {
        let client = self.client.clone()?;
        let config = self.config;
        self.connection
            .as_ref()?
            .run(Replay::ReadOnly, move || {
                let request = client.get(url(config));
                async move {
                    let mut response = request.send().await?;
                    Failure::check(&response)?;
                    let mut bytes = Vec::new();
                    while let Some(chunk) = response.chunk().await? {
                        if chunk.len() > LIMIT - bytes.len() {
                            return Err(Failure::MalformedResponse);
                        }
                        bytes.extend_from_slice(&chunk);
                    }
                    parse(&bytes, config.units, jiff::Timestamp::now().as_second())
                }
            })
            .await
            .ok()
    }
    pub(crate) fn view(&self) -> View {
        self.cache.read().map_or(View::Unavailable, |cache| {
            cache.view(jiff::Timestamp::now().as_second())
        })
    }
    pub async fn supervise(&self) {
        let mut timer = time::interval(Duration::from_mins(15));
        timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            timer.tick().await;
            let result = self.read().await;
            if let Ok(mut cache) = self.cache.write() {
                cache.record(result);
            }
        }
    }
}

#[cfg(test)]
mod tests;
