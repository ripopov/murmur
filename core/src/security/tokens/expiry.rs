//! Mattermost offers local calendar dates but enforces an exact duration.
//! Apply both limits so a preset at the boundary also works across DST.
use super::{Result, Value};
use jiff::{ToSpan, Zoned, civil::Date};

pub(super) const DAY: i64 = 86_400_000;
pub(super) const REQUIRED: &str = "Choose an expiry date.";
pub(super) const PAST: &str = "Choose an expiry in the future.";
pub(super) const LIMIT: &str = "Choose an expiry within the server’s maximum lifetime.";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Expiry {
    Never,
    Week,
    Month,
    Quarter,
    Year,
    Custom(Option<Date>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Lifetime(u32);

impl Expiry {
    const fn days(self) -> Option<u32> {
        match self {
            Self::Week => Some(7),
            Self::Month => Some(30),
            Self::Quarter => Some(90),
            Self::Year => Some(365),
            Self::Never | Self::Custom(_) => None,
        }
    }
}
impl Lifetime {
    pub(in crate::security) fn parse(config: &Value) -> Result<Self> {
        let v = &config["MaximumPersonalAccessTokenLifetimeDays"];
        if v.is_null() || v == "" {
            return Ok(Self(0));
        }
        let days = v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .or_else(|| v.as_str()?.parse().ok())
            .ok_or(LIMIT)?;
        Ok(Self(days))
    }

    #[must_use]
    pub const fn max_days(self) -> Option<u32> {
        if self.0 > 0 { Some(self.0) } else { None }
    }

    #[must_use]
    pub fn allows(self, choice: Expiry) -> bool {
        self.0 == 0 || choice != Expiry::Never && choice.days().is_none_or(|days| days <= self.0)
    }

    #[must_use]
    pub fn initial(self, today: Date) -> Expiry {
        match self.0 {
            0 => Expiry::Never,
            1..=6 => Expiry::Custom(today.checked_add(i64::from(self.0).days()).ok()),
            7..=29 => Expiry::Week,
            _ => Expiry::Month,
        }
    }

    /// Convert a selection into an expiry timestamp in milliseconds.
    ///
    /// # Errors
    /// The date is invalid, in the past or outside the allowed lifetime.
    pub fn resolve(self, choice: Expiry, now: &Zoned) -> Result<i64> {
        let today = now.date();
        let date = match choice {
            Expiry::Never if self.0 == 0 => return Ok(0),
            Expiry::Never | Expiry::Custom(None) => return Err(REQUIRED),
            Expiry::Custom(Some(date)) => date,
            preset => today
                .checked_add(i64::from(preset.days().ok_or(REQUIRED)?).days())
                .map_err(|_| LIMIT)?,
        };
        let duration = i64::from(today.until(date).map_err(|_| LIMIT)?.get_days());
        if self.0 > 0 && duration > i64::from(self.0) {
            return Err(LIMIT);
        }
        let end = now
            .time_zone()
            .to_ambiguous_zoned(date.at(23, 59, 59, 999_000_000))
            .compatible()
            .map_err(|_| LIMIT)?;
        if end.date() != date {
            return Err(LIMIT);
        }
        let expiry = end.timestamp().as_millisecond();
        let at = now.timestamp().as_millisecond();
        if expiry <= at {
            return Err(PAST);
        }
        Ok(self.max_days().map_or(expiry, |n| {
            expiry.min(at.saturating_add(i64::from(n) * DAY))
        }))
    }
}
