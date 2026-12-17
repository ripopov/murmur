//! Resolve limits and defaults against one clock reading. The date alone
//! stays civil. A date with a time is submitted as a UTC timestamp.
use super::INVALID;
use crate::{Result, field};
use jiff::{
    Timestamp, ToSpan, Zoned,
    civil::{Date, DateTime},
    tz::TimeZone,
};
use serde_json::Value;

pub struct DateSpec {
    pub with_time: bool,
    pub zone: String,
    pub interval: u16,
    pub manual: bool,
    now: Zoned,
    min: Option<Zoned>,
    max: Option<Zoned>,
}

fn relative(value: &str, now: &Zoned) -> Option<Zoned> {
    let delta = match value {
        "today" => 0.days(),
        "tomorrow" => 1.days(),
        "yesterday" => (-1).days(),
        _ if value.starts_with(['-', '+'])
            && (3..=5).contains(&value.len())
            && value.is_ascii() =>
        {
            let (n, unit) = value.split_at(value.len() - 1);
            let n = n.parse::<i32>().ok()?;
            match unit {
                "d" => n.days(),
                "w" => n.weeks(),
                "m" => n.months(),
                "H" => return now.checked_add(n.hours()).ok(),
                "M" => return now.checked_add(n.minutes()).ok(),
                "S" => return now.checked_add(n.seconds()).ok(),
                _ => return None,
            }
        }
        _ => return None,
    };
    now.checked_add(delta).and_then(|d| d.start_of_day()).ok()
}
fn resolve(value: &str, now: &Zoned) -> Option<Zoned> {
    if let Some(t) = relative(value, now) {
        return Some(t);
    }
    let zone = now.time_zone();
    if let Ok(t) = value.parse::<Timestamp>() {
        return Some(t.to_zoned(zone.clone()));
    }
    let time = if value.len() == 10 {
        value.parse::<Date>().ok()?.at(0, 0, 0, 0)
    } else {
        value.parse::<DateTime>().ok()?
    };
    zone.to_ambiguous_zoned(time).unambiguous().ok()
}

impl DateSpec {
    pub(super) fn parse(raw: &Value) -> Result<Self> {
        let settings = &raw["datetime_config"];
        let zone = field(settings, "location_timezone");
        let now = if zone.is_empty() {
            Zoned::now()
        } else {
            Timestamp::now().to_zoned(TimeZone::get(&zone).map_err(|_| INVALID)?)
        };
        let bound = |key| match field(settings, key).as_str() {
            "" => Ok(None),
            s => resolve(s, &now).map(Some).ok_or(INVALID),
        };
        let interval = settings["time_interval"]
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .filter(|n| *n != 0 && 1440 % n == 0)
            .unwrap_or(60);
        Ok(Self {
            with_time: raw["type"] == "datetime",
            zone,
            interval,
            manual: settings["manual_time_entry"] == true,
            min: bound("min_date")?,
            max: bound("max_date")?,
            now,
        })
    }
    #[must_use]
    pub fn display(&self, value: &str) -> String {
        let Some(t) = resolve(value, &self.now) else {
            return value.into();
        };
        if self.with_time {
            t.strftime("%Y-%m-%d %H:%M:%S").to_string()
        } else {
            t.date().to_string()
        }
    }
    pub(super) fn encode(&self, value: &str) -> Result<String> {
        let Some(t) = resolve(value.trim(), &self.now) else {
            return Err("Enter a valid date and unambiguous local time");
        };
        let after = |l: &Zoned, r: &Zoned| {
            if self.with_time {
                l > r
            } else {
                l.date() > r.date()
            }
        };
        if self.min.as_ref().is_some_and(|v| after(v, &t))
            || self.max.as_ref().is_some_and(|v| after(&t, v))
        {
            return Err("Choose a date in the allowed range");
        }
        Ok(if self.with_time {
            t.timestamp().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
        } else {
            t.date().to_string()
        })
    }
    #[must_use]
    pub fn limits(&self) -> String {
        let mut hints = vec![];
        if !self.zone.is_empty() {
            hints.push(self.zone.clone());
        }
        if let Some(v) = &self.min {
            hints.push(format!("From {}", self.display(&v.timestamp().to_string())));
        }
        if let Some(v) = &self.max {
            hints.push(format!(
                "Until {}",
                self.display(&v.timestamp().to_string())
            ));
        }
        hints.join("  ·  ")
    }
}
