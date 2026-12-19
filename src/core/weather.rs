//! Weather from Open-Meteo (free, no account or key). Optional: it's only
//! fetched when a city is set in settings, at most every 30 minutes, and
//! only when the panel opens.

use crate::core::net::encode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    /// WMO weather interpretation codes, as Open-Meteo returns them.
    pub fn from_code(code: i64) -> Sky {
        match code {
            0 => Sky::Clear,
            1 | 2 => Sky::PartlyCloudy,
            3 => Sky::Cloudy,
            45 | 48 => Sky::Fog,
            51..=57 => Sky::Drizzle,
            61..=67 | 80..=82 => Sky::Rain,
            71..=77 | 85 | 86 => Sky::Snow,
            95..=99 => Sky::Storm,
            _ => Sky::Cloudy,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Sky::Clear => "Clear",
            Sky::PartlyCloudy => "Partly cloudy",
            Sky::Cloudy => "Cloudy",
            Sky::Fog => "Foggy",
            Sky::Drizzle => "Drizzle",
            Sky::Rain => "Rain",
            Sky::Snow => "Snow",
            Sky::Storm => "Thunderstorm",
        }
    }

    /// A glyph present in both Segoe Fluent Icons and MDL2 Assets.
    pub fn glyph(self, day: bool) -> char {
        match self {
            Sky::Clear if day => '\u{E706}',
            Sky::Clear => '\u{E708}',
            Sky::Storm => '\u{E945}',
            _ => '\u{E753}',
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub place: String,
    pub temp: f64,
    pub high: f64,
    pub low: f64,
    pub sky: Sky,
    pub day: bool,
    pub fahrenheit: bool,
}

impl Weather {
    pub fn summary(&self) -> String {
        format!("{}°  {}", self.temp.round(), self.sky.label())
    }
    pub fn high_low(&self) -> String {
        format!("H {}°  L {}°", self.high.round(), self.low.round())
    }
}

pub fn geocode_url(city: &str) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&format=json",
        encode(city.trim())
    )
}

pub fn forecast_url(p: &Place, fahrenheit: bool) -> String {
    let mut u = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,weather_code,is_day&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1",
        p.lat, p.lon
    );
    if fahrenheit {
        u.push_str("&temperature_unit=fahrenheit");
    }
    u
}

pub fn parse_place(json: &str) -> Option<Place> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let r = v.get("results")?.get(0)?;
    Some(Place {
        name: r.get("name")?.as_str()?.to_string(),
        lat: r.get("latitude")?.as_f64()?,
        lon: r.get("longitude")?.as_f64()?,
    })
}

pub fn parse_forecast(json: &str, place: &str, fahrenheit: bool) -> Option<Weather> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let c = v.get("current")?;
    let d = v.get("daily")?;
    Some(Weather {
        place: place.to_string(),
        temp: c.get("temperature_2m")?.as_f64()?,
        sky: Sky::from_code(c.get("weather_code")?.as_i64()?),
        day: c.get("is_day").and_then(|x| x.as_i64()).unwrap_or(1) == 1,
        high: d.get("temperature_2m_max")?.get(0)?.as_f64()?,
        low: d.get("temperature_2m_min")?.get(0)?.as_f64()?,
        fahrenheit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert_eq!(Sky::from_code(0), Sky::Clear);
        assert_eq!(Sky::from_code(2), Sky::PartlyCloudy);
        assert_eq!(Sky::from_code(63), Sky::Rain);
        assert_eq!(Sky::from_code(81), Sky::Rain);
        assert_eq!(Sky::from_code(75), Sky::Snow);
        assert_eq!(Sky::from_code(99), Sky::Storm);
        assert_eq!(Sky::from_code(1234), Sky::Cloudy);
        assert_ne!(Sky::Clear.glyph(true), Sky::Clear.glyph(false));
    }

    #[test]
    fn urls() {
        assert_eq!(
            geocode_url(" Amman "),
            "https://geocoding-api.open-meteo.com/v1/search?name=Amman&count=1&format=json"
        );
        let p = Place {
            name: "X".into(),
            lat: 31.95522,
            lon: 35.94503,
        };
        let u = forecast_url(&p, true);
        assert!(u.contains("latitude=31.955&longitude=35.945"));
        assert!(u.ends_with("temperature_unit=fahrenheit"));
        assert!(!forecast_url(&p, false).contains("fahrenheit"));
    }

    #[test]
    fn parsing() {
        let place =
            parse_place(r#"{"results":[{"name":"Testville","latitude":10.5,"longitude":-3.25}]}"#)
                .unwrap();
        assert_eq!(
            place,
            Place {
                name: "Testville".into(),
                lat: 10.5,
                lon: -3.25
            }
        );
        assert_eq!(parse_place(r#"{"generationtime_ms":0.1}"#), None);
        let w = parse_forecast(
            r#"{"current":{"temperature_2m":17.6,"weather_code":3,"is_day":0},"daily":{"temperature_2m_max":[21.2],"temperature_2m_min":[9.8]}}"#,
            "Testville",
            false,
        )
        .unwrap();
        assert_eq!(w.sky, Sky::Cloudy);
        assert!(!w.day);
        assert_eq!(w.summary(), "18°  Cloudy");
        assert_eq!(w.high_low(), "H 21°  L 10°");
        assert_eq!(parse_forecast("{}", "x", false), None);
    }
}
