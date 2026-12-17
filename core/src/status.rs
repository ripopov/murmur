use crate::{Details, Event, Result, Session, response};
use jiff::{Timestamp, ToSpan, Zoned, civil::DateTime};
use reqwest::{Method, blocking::multipart};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub emoji: String,
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub duration: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub expires_at: String,
}

impl Status {
    #[must_use]
    pub fn active(&self) -> bool {
        (!self.emoji.is_empty() || !self.text.trim().is_empty())
            && (self.expires_at.starts_with("0001-")
                || self
                    .expires_at
                    .parse::<Timestamp>()
                    .ok()
                    .is_none_or(|t| t > Timestamp::now()))
    }
    fn prepare(&mut self, local: &str) -> Result<()> {
        self.emoji = self.emoji.trim().trim_matches(':').into();
        self.text = self.text.trim().into();
        if self.text.chars().count() > 100 {
            return Err("Use at most 100 characters for your status");
        }
        self.expires_at = if self.emoji.is_empty() && self.text.is_empty() {
            String::new()
        } else {
            expiration(&self.duration, local, &Zoned::now())?
                .map_or_else(String::new, |t| t.to_string())
        };
        Ok(())
    }
}

fn first_weekday() -> i8 {
    // ISO weekdays indexed from Monday. Use the region, never the language.
    let locale = sys_locale::get_locale().unwrap_or_default();
    let region = locale
        .split('-')
        .skip(1)
        .find(|s| s.len() == 2)
        .unwrap_or_default();
    match region {
        "AF" | "BH" | "DJ" | "DZ" | "EG" | "IQ" | "IR" | "JO" | "KW" | "LY" | "OM" | "QA"
        | "SD" | "SY" => 5,
        "MV" => 4,
        "US" | "CA" | "MX" | "BR" | "JP" | "IL" | "IN" | "PH" | "SA" | "KR" | "TW" | "TH"
        | "HK" | "ID" | "PT" | "SG" | "ZA" | "CO" | "VE" | "PE" | "AR" => 6,
        _ => 0,
    }
}
const BAD_DATE: &str = "Choose a future local time in YYYY-MM-DD HH:MM format";
fn expiration(duration: &str, local: &str, now: &Zoned) -> Result<Option<Timestamp>> {
    let t = match duration {
        "" => return Ok(None),
        "thirty_minutes" | "one_hour" | "four_hours" => {
            let minutes = match duration {
                "one_hour" => 60,
                "four_hours" => 240,
                _ => 30,
            };
            Timestamp::from_second((now.timestamp().as_second().div_euclid(60) + minutes) * 60)
        }
        "today" => now
            .tomorrow()
            .and_then(|d| d.start_of_day())
            .map(|d| d.timestamp()),
        "this_week" => {
            let days = 7 - (now.weekday().to_monday_zero_offset() - first_weekday()).rem_euclid(7);
            now.checked_add(days.days())
                .and_then(|d| d.start_of_day())
                .and_then(|d| d.timestamp().checked_sub(1.millisecond()))
        }
        "date_and_time" => DateTime::strptime("%Y-%m-%d %H:%M", local.trim())
            .and_then(|t| now.time_zone().to_ambiguous_zoned(t).unambiguous())
            .map(|z| z.timestamp()),
        _ => return Err("Unknown expiry"),
    }
    .map_err(|_| BAD_DATE)?;
    if t <= now.timestamp() {
        return Err(BAD_DATE);
    }
    Ok(Some(t))
}

pub enum ProfileChange {
    Details(Details),
    Photo(Option<PathBuf>),
    Availability(String, String, String),
    Custom(Status, String),
    RemoveRecent(Status),
}

impl Session {
    pub(super) fn recent_statuses(&self, epoch: u64) -> Result<Event> {
        let reply = self
            .get("users/me/preferences/custom_status")
            .send()
            .map_err(|_| "Cannot reach server")?;
        if reply.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(Event::RecentStatuses(epoch, vec![]));
        }
        let prefs = crate::decode_response(reply)?;
        let statuses = prefs
            .as_array()
            .ok_or("Malformed preferences")?
            .iter()
            .find(|p| p["name"] == "recent_custom_statuses")
            .and_then(|p| p["value"].as_str())
            .and_then(|s| serde_json::from_str::<Vec<Status>>(s).ok())
            .unwrap_or_default();
        Ok(Event::RecentStatuses(epoch, statuses))
    }
    pub(super) fn change_profile(&self, epoch: u64, change: ProfileChange) -> Result<Event> {
        let path = format!("users/{}", self.me);
        match change {
            ProfileChange::Details(info) => {
                response(self.request(Method::PUT,&format!("{path}/patch")).json(&json!({
                    "first_name":info.first,"last_name":info.last,"nickname":info.nickname,"position":info.position
                })))?;
            }
            ProfileChange::Photo(Some(file)) => {
                let part =
                    multipart::Part::file(file).map_err(|_| "Cannot open the profile image")?;
                response(
                    self.request(Method::POST, &format!("{path}/image"))
                        .multipart(multipart::Form::new().part("image", part)),
                )?;
            }
            ProfileChange::Photo(None) => {
                response(self.request(Method::DELETE, &format!("{path}/image")))?;
            }
            ProfileChange::Availability(status, duration, date) => {
                let mut body = json!({"user_id":self.me,"status":status});
                if status == "dnd"
                    && let Some(t) = expiration(&duration, &date, &Zoned::now())?
                {
                    body["dnd_end_time"] = Value::from(t.as_second());
                }
                let reply = response(
                    self.request(Method::PUT, &format!("{path}/status"))
                        .json(&body),
                )?;
                return Ok(Event::Availability(epoch, crate::field(&reply, "status")));
            }
            ProfileChange::Custom(mut status, local) => {
                status.prepare(&local)?;
                let url = format!("{path}/status/custom");
                if status.active() {
                    response(self.request(Method::PUT, &url).json(&status))?;
                } else {
                    response(self.request(Method::DELETE, &url))?;
                }
            }
            ProfileChange::RemoveRecent(status) => {
                response(
                    self.request(Method::POST, &format!("{path}/status/custom/recent/delete"))
                        .json(&status),
                )?;
                return self.recent_statuses(epoch);
            }
        }
        Ok(Event::ProfileSaved(epoch))
    }
}
#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{Command, People, Preview};

    #[test]
    fn local_times_dst_and_empty_status() -> Result<()> {
        let now = "2026-03-08T00:07:43-05[America/New_York]"
            .parse::<Zoned>()
            .map_err(|_| BAD_DATE)?;
        let at = |value| {
            expiration(value, "", &now)?
                .ok_or(BAD_DATE)
                .map(|t| t.to_string())
        };
        assert_eq!(at("today")?, "2026-03-09T04:00:00Z");
        assert_eq!(at("thirty_minutes")?, "2026-03-08T05:37:00Z");
        assert_eq!(at("one_hour")?, "2026-03-08T06:07:00Z");
        assert_eq!(at("four_hours")?, "2026-03-08T09:07:00Z");
        assert!(at("this_week")?.ends_with("03:59:59.999Z"));
        assert!(at("invalid").is_err());
        assert!(expiration("date_and_time", "2026-03-08 02:20", &now).is_err());
        assert!(expiration("date_and_time", "2026-03-07 02:20", &now).is_err());
        assert!(expiration("date_and_time", "2026-03-09 16:00", &now).is_ok());
        let mut status = Status {
            text: "文".repeat(101),
            ..Status::default()
        };
        assert!(status.prepare("").is_err());
        status.text.clear();
        status.emoji = ":calendar:".into();
        status.prepare("")?;
        assert!(status.active());
        assert_eq!(json!(status), json!({"emoji":"calendar","text":""}));
        status.expires_at = "2000-01-02T03:04:05Z".into();
        assert!(!status.active());
        Ok(())
    }
    pub fn exercise(s: &Session) -> Result<()> {
        let mut people = People::default();
        let change = |v| s.execute(Command::ChangeProfile(3, v));
        let load = |people: &mut People| {
            let cmd = people
                .queue([s.me.as_str()], true)
                .pop()
                .ok_or("no command")?;
            let Event::Profiles(profiles) = s.execute(cmd)? else {
                return Err("no profiles");
            };
            people.resolve(profiles)
        };
        let details = Details {
            first: "Tess".into(),
            last: "Tester".into(),
            nickname: "T".into(),
            position: "QA".into(),
        };
        change(ProfileChange::Details(details.clone()))?;
        load(&mut people)?;
        assert!(people.get(&s.me).is_some_and(|p| p.details == details));
        for status in ["away", "dnd", "offline", "online"] {
            let reply = change(ProfileChange::Availability(
                status.into(),
                "one_hour".into(),
                String::new(),
            ))?;
            assert!(matches!(reply,Event::Availability(3,value) if status==value));
        }
        assert!(
            matches!(s.execute(Command::RecentStatuses(2))?,Event::RecentStatuses(2,rows) if rows.is_empty())
        );
        assert!(
            change(ProfileChange::Availability(
                "bad".into(),
                String::new(),
                String::new()
            ))
            .is_err()
        );
        assert!(
            change(ProfileChange::Custom(
                Status {
                    text: "ok".into(),
                    duration: "date_and_time".into(),
                    ..Status::default()
                },
                "incomplete".into()
            ))
            .is_err()
        );
        let custom = Status {
            emoji: "calendar".into(),
            text: "Testing".into(),
            duration: "four_hours".into(),
            expires_at: String::new(),
        };
        change(ProfileChange::Custom(custom, String::new()))?;
        load(&mut people)?;
        let profile = people.get(&s.me).ok_or("missing profile")?;
        assert!(profile.status.active());
        assert_eq!(profile.status.text, "Testing");
        let Event::RecentStatuses(3, mut list) = s.execute(Command::RecentStatuses(3))? else {
            return Err("no recents");
        };
        let row = list.pop().ok_or("missing recent status")?;
        change(ProfileChange::Custom(Status::default(), String::new()))?;
        assert!(
            matches!(change(ProfileChange::RemoveRecent(row))?, Event::RecentStatuses(3,rows) if rows.is_empty())
        );
        load(&mut people)?;
        assert!(!people.get(&s.me).ok_or("missing profile")?.status.active());
        let dir = tempfile::tempdir().map_err(|_| "tempdir")?;
        let path = dir.path().join("photo.png");
        image::RgbImage::new(100, 100)
            .save(&path)
            .map_err(|_| "image")?;
        change(ProfileChange::Photo(Some(path)))?;
        let picture = load(&mut people)?.pop().ok_or("missing image")?;
        assert!(matches!(
            s.execute(Command::Picture(picture))?,
            Event::Picture(_, Some(Preview::Png(_)))
        ));
        change(ProfileChange::Photo(None))?;
        Ok(())
    }
}
