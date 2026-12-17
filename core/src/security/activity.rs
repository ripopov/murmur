use super::{Result, Session, Target, accepted, response};
use crate::{auth::label, field, quote::safe_id};
use reqwest::Method;
use serde_json::{Value, json};

pub struct Device {
    pub target: Target,
    pub platform: String,
    pub system: String,
    pub browser: String,
    pub mobile: bool,
    pub oauth: bool,
    pub first: i64,
    pub last: i64,
    pub expires: i64,
}

pub struct Audit {
    pub at: i64,
    pub action: String,
    pub ip: String,
    pub session: String,
}

pub struct Application {
    pub target: Target,
    pub name: String,
    pub description: String,
    pub site: String,
}

pub struct Page<T> {
    pub rows: Vec<T>,
    pub index: u32,
    pub more: bool,
}
const INVALID: &str = "The server returned an invalid account record";

fn rows(data: &Value) -> Result<&[Value]> {
    match data {
        Value::Array(values) => Ok(values),
        Value::Null => Ok(&[]),
        _ => Err(INVALID),
    }
}
pub(super) fn check_user(s: &Session, row: &Value) -> Result<()> {
    if row["user_id"] != s.me {
        return Err(INVALID);
    }
    Ok(())
}
pub(super) fn sessions(s: &Session) -> Result<Vec<Device>> {
    let list = response(s.get("users/me/sessions"))?;
    let mut devices = Vec::new();
    for row in rows(&list)? {
        check_user(s, row)?;
        let props = &row["props"];
        if props["type"] == "UserAccessToken" {
            continue;
        }
        let device = field(row, "device_id");
        let system = label(props, "os", "Unknown");
        let platform = if device.contains("apple") {
            "iOS".to_owned()
        } else if device.contains("android") || system.contains("Android") {
            "Android".to_owned()
        } else {
            label(props, "platform", &system)
        };
        devices.push(Device {
            target: Target::parse(s, row)?,
            platform,
            system,
            browser: if props["browser"] == "Unknown/0.0" {
                "Unknown".into()
            } else {
                label(props, "browser", "Unknown")
            },
            mobile: !device.is_empty() || props["isMobile"] == "true",
            oauth: row["is_oauth"] == true,
            first: row["create_at"].as_i64().ok_or(INVALID)?,
            last: row["last_activity_at"].as_i64().ok_or(INVALID)?,
            expires: row["expires_at"].as_i64().unwrap_or_default(),
        });
    }
    devices.sort_by_key(|row| std::cmp::Reverse(row.last));
    Ok(devices)
}
fn action(row: &Value) -> String {
    let raw = label(row, "action", "Account activity");
    let path = raw.split(['?', '#']).next().unwrap_or_default();
    let route = path.strip_prefix("/api/v4/").unwrap_or(path);
    let kind = match route {
        "users/login" => match row["extra_info"]
            .as_str()
            .and_then(|v| v.split_whitespace().next())
        {
            Some("attempt" | "attempted") => "Sign-in attempt",
            Some("authenticated") => "Credentials accepted",
            Some("success") => "Signed in",
            Some("fail" | "failure" | "failed") => "Sign-in failed",
            _ => "Sign in",
        },
        "users/logout" => "Sign out",
        "users/password/reset/send" => "Request password reset",
        "users/password/reset" => "Reset password",
        "users/email/verify" => "Verify email",
        "oauth/authorize" => "Authorize application",
        "oauth/deauthorize" => "Disconnect application",
        s if s.ends_with("/sessions/revoke") => "Revoke session",
        s if s.ends_with("/sessions/revoke/all") => "Revoke all sessions",
        s if s.ends_with("/password") => "Change password",
        s if s.ends_with("/mfa") => "Update two-factor authentication",
        s if s.ends_with("/patch") => "Update account",
        _ => path,
    };
    kind.to_owned()
}

pub(super) fn page<T>(
    s: &Session,
    resource: &str,
    index: u32,
    parse: impl Fn(&Value) -> Result<T>,
) -> Result<Page<T>> {
    const SIZE: usize = 50;
    let data = response(s.get(&format!("users/me/{resource}?page={index}&per_page={SIZE}")))?;
    let records = rows(&data)?;
    Ok(Page {
        rows: records.iter().map(parse).collect::<Result<_>>()?,
        index,
        more: records.len() >= SIZE && index < u32::MAX,
    })
}

pub(super) fn history(s: &Session, index: u32) -> Result<Page<Audit>> {
    page(s, "audits", index, |row| {
        check_user(s, row)?;
        let session = field(row, "session_id");
        Ok(Audit {
            at: row["create_at"].as_i64().ok_or(INVALID)?,
            action: action(row),
            ip: label(row, "ip_address", "—"),
            session: if safe_id(&session) {
                session
            } else {
                "—".into()
            },
        })
    })
}

pub(super) fn apps(s: &Session, index: u32) -> Result<Page<Application>> {
    page(s, "oauth/apps/authorized", index, |row| {
        Ok(Application {
            target: Target::parse(s, row)?,
            name: label(row, "name", "Unnamed application"),
            description: label(row, "description", ""),
            site: label(row, "homepage", ""),
        })
    })
}

pub(super) fn revoke(s: &Session, target: &Target) -> Result<()> {
    accepted(
        s.request(Method::POST, "users/me/sessions/revoke")
            .json(&json!({"session_id":target.checked(s)?})),
    )
}

pub(super) fn disconnect(s: &Session, target: &Target) -> Result<()> {
    // Deauthorization is a site route even for installations with a subpath.
    accepted(
        s.http
            .post(format!("{}/oauth/deauthorize", s.base))
            .bearer_auth(&s.token)
            .json(&json!({"client_id":target.checked(s)?})),
    )
}
