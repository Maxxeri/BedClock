use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HourPoint {
    pub hour_label: String,
    pub temp_c: f32,
    pub code: u64,
    pub rain_pct: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WeatherData {
    pub loaded: bool,
    pub city: String,
    pub temp_c: f32,
    pub feels_c: f32,
    pub high_c: f32,
    pub low_c: f32,
    pub humidity: u32,
    pub wind_kmh: f32,
    pub code: u64,
    pub sky: String,
    pub is_day: bool,
    pub hourly: Vec<HourPoint>,
    pub status: String,
}

impl Default for WeatherData {
    fn default() -> Self {
        Self {
            loaded: false,
            city: "Locating…".into(),
            temp_c: 0.0,
            feels_c: 0.0,
            high_c: 0.0,
            low_c: 0.0,
            humidity: 0,
            wind_kmh: 0.0,
            code: 0,
            sky: "Loading".into(),
            is_day: true,
            hourly: Vec::new(),
            status: "Loading weather…".into(),
        }
    }
}

impl WeatherData {
    pub fn format_temp(&self, temp_c: f32, fahrenheit: bool) -> String {
        if !self.loaded {
            return "--°".into();
        }
        let v = if fahrenheit { temp_c * 1.8 + 32.0 } else { temp_c };
        format!("{:.0}°", v)
    }

    pub fn unit_label(fahrenheit: bool) -> &'static str {
        if fahrenheit { "F" } else { "C" }
    }

    pub fn shader_kind(&self) -> f32 {
        match self.code {
            0 => 0.0,
            1..=3 | 45 | 48 => 1.0,
            51..=67 | 80..=82 => 2.0,
            71..=77 | 85 | 86 => 3.0,
            _ => 4.0,
        }
    }
}

pub fn sky_label(code: u64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mainly Clear",
        2 => "Partly Cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 => "Rain",
        71..=77 => "Snow",
        80..=82 => "Showers",
        85 | 86 => "Snow Showers",
        95..=99 => "Thunderstorm",
        _ => "Cloudy",
    }
}

pub fn fetch_weather() -> WeatherData {
    let get = |u: &str| {
        ureq::get(u)
            .timeout(Duration::from_secs(10))
            .call()
            .ok()?
            .into_json::<serde_json::Value>()
            .ok()
    };

    let Some(loc) = get("https://ipwho.is/") else {
        return WeatherData {
            status: "Weather unavailable".into(),
            ..Default::default()
        };
    };
    let (Some(lat), Some(lon)) = (loc["latitude"].as_f64(), loc["longitude"].as_f64()) else {
        return WeatherData {
            status: "Location unavailable".into(),
            ..Default::default()
        };
    };
    let city = loc["city"].as_str().unwrap_or("Local").to_string();

    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day\
         &hourly=temperature_2m,weather_code,precipitation_probability\
         &daily=temperature_2m_max,temperature_2m_min\
         &forecast_days=2&timezone=auto"
    );

    let Some(w) = get(&url) else {
        return WeatherData {
            city,
            status: "Forecast unavailable".into(),
            ..Default::default()
        };
    };

    let cur = &w["current"];
    let temp_c = cur["temperature_2m"].as_f64().unwrap_or(0.0) as f32;
    let feels_c = cur["apparent_temperature"].as_f64().unwrap_or(temp_c as f64) as f32;
    let humidity = cur["relative_humidity_2m"].as_u64().unwrap_or(0) as u32;
    let wind_kmh = cur["wind_speed_10m"].as_f64().unwrap_or(0.0) as f32;
    let code = cur["weather_code"].as_u64().unwrap_or(0);
    let is_day = cur["is_day"].as_u64().unwrap_or(1) == 1;
    let high_c = w["daily"]["temperature_2m_max"][0].as_f64().unwrap_or(temp_c as f64) as f32;
    let low_c = w["daily"]["temperature_2m_min"][0].as_f64().unwrap_or(temp_c as f64) as f32;

    let current_time = cur["time"].as_str().unwrap_or("");
    let mut start_idx = 0usize;
    if let Some(times) = w["hourly"]["time"].as_array() {
        let prefix = current_time.get(..13).unwrap_or("");
        if !prefix.is_empty() {
            if let Some(found) = times
                .iter()
                .position(|t| t.as_str().unwrap_or("").starts_with(prefix))
            {
                start_idx = found;
            }
        }
    }

    let mut hourly = Vec::new();
    if let (Some(times), Some(temps), Some(codes)) = (
        w["hourly"]["time"].as_array(),
        w["hourly"]["temperature_2m"].as_array(),
        w["hourly"]["weather_code"].as_array(),
    ) {
        let probs = w["hourly"]["precipitation_probability"].as_array();
        for i in start_idx..(start_idx + 12).min(times.len()) {
            let t_str = times[i].as_str().unwrap_or("");
            let hour_label = if i == start_idx {
                "Now".into()
            } else {
                t_str.get(11..13).unwrap_or("--").to_string()
            };
            let tc = temps.get(i).and_then(|v| v.as_f64()).unwrap_or(temp_c as f64) as f32;
            let c = codes.get(i).and_then(|v| v.as_u64()).unwrap_or(code);
            let rp = probs
                .and_then(|arr| arr.get(i))
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            hourly.push(HourPoint {
                hour_label,
                temp_c: tc,
                code: c,
                rain_pct: rp,
            });
        }
    }

    WeatherData {
        loaded: true,
        city,
        temp_c,
        feels_c,
        high_c,
        low_c,
        humidity,
        wind_kmh,
        code,
        sky: sky_label(code).into(),
        is_day,
        hourly,
        status: "Updated".into(),
    }
}
