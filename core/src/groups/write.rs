use super::{Group, Reply, Result, Rights, Session, checked, path, safe_id, valid_name};
use reqwest::{Method, blocking::RequestBuilder};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const DENIED: &str = "Group permissions have changed. Reload to review access.";
const CONFLICT: &str = "This group changed elsewhere. Reload and review its details.";
const UNCERTAIN: &str = "The change was not confirmed. Reload the directory before trying again.";
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Edit,
    Members,
    Archive,
    Restore,
}
impl Change {
    pub(super) const fn permission(self) -> &'static str {
        match self {
            Self::Members => "manage_custom_group_members",
            Self::Edit => "edit_custom_group",
            Self::Archive => "delete_custom_group",
            Self::Restore => "restore_custom_group",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Default)]
pub struct Fields {
    pub display: String,
    pub name: String,
    pub description: String,
}
impl Fields {
    #[must_use]
    pub fn from_group(group: &Group) -> Self {
        Self {
            display: group.display.clone(),
            name: group.name.clone(),
            description: group.description.clone(),
        }
    }

    /// # Errors
    /// Invalid or reserved handles and names beyond the server's UTF-8 limits.
    pub fn validate(&self) -> Result<()> {
        if self.display.trim().is_empty()
            || self.display.len() > 128
            || self.display.chars().any(char::is_control)
        {
            return Err("Enter a group name of up to 128 bytes");
        }
        if !valid_name(&self.name) {
            return Err(
                "Use 1–64 lowercase letters, digits, dots, underscores or hyphens. The names all, channel and here are reserved.",
            );
        }
        if self.description.len() > 1024 {
            return Err("Use at most 1,024 bytes for the description");
        }
        Ok(())
    }
    fn body(&self) -> Result<Value> {
        self.validate()?;
        Ok(
            json!({"display_name":self.display.trim(),"name":self.name,"description":self.description,"allow_reference":true}),
        )
    }
    fn patch(&self, base: &Group, current: &Group) -> Result<Value> {
        self.validate()?;
        let mut delta = json!({});
        for (field, old, latest, next) in [
            ("name", &base.name, &current.name, &self.name),
            (
                "display_name",
                &base.display,
                &current.display,
                &self.display,
            ),
            (
                "description",
                &base.description,
                &current.description,
                &self.description,
            ),
        ] {
            if old != next && latest != next {
                if old != latest {
                    return Err(CONFLICT);
                }
                delta[field] = json!(next);
            }
        }
        // Enable name collision checks on the server when renaming the handle.
        if delta["name"].is_string() {
            delta["allow_reference"] = json!(true);
        }
        Ok(delta)
    }
}

fn selected(ids: &[String]) -> Result<BTreeSet<&str>> {
    if ids.is_empty() || ids.iter().any(|id| !safe_id(id)) {
        return Err("Choose at least one valid member");
    }
    Ok(ids.iter().map(String::as_str).collect())
}

fn write(request: RequestBuilder) -> Result<Value> {
    let reply = request.send().map_err(|_| UNCERTAIN)?;
    let status = reply.status();
    if status.is_success() {
        return reply.json().map_err(|_| UNCERTAIN);
    }
    Err(match status.as_u16() {
        401 | 403 => DENIED,
        409 => "This mention is already in use.",
        400 => {
            let code = reply.json::<Value>().unwrap_or_default();
            if code["id"].as_str().is_some_and(|s| {
                s.contains("unique_name")
                    || s.contains("existing_username")
                    || s.contains("existing_group")
            }) {
                "This mention is already in use."
            } else {
                "The group change was rejected. Check the names and members."
            }
        }
        429 => "Rate limited. Try again later.",
        _ => UNCERTAIN,
    })
}

impl Session {
    fn permitted_group(&self, id: &str, action: Change) -> Result<Group> {
        let item = checked(&crate::response(self.get(&path(id)?))?, id)?;
        if !item.custom() || !Rights::load(self).allowed(&item, action) {
            return Err(DENIED);
        }
        Ok(item)
    }
    pub(super) fn create_group(&self, fields: &Fields, ids: &[String]) -> Result<Group> {
        let mut body = fields.body()?;
        body["source"] = json!("custom");
        body["user_ids"] = json!(selected(ids)?);
        if !Rights::load(self).create() {
            return Err(DENIED);
        }
        let raw = write(self.request(Method::POST, "groups").json(&body))?;
        Group::parse(&raw)
            .filter(|group| group.custom() && group.name == fields.name && group.references)
            .ok_or(UNCERTAIN)
    }
    pub(super) fn update_group(&self, base: &Group, fields: &Fields) -> Result<Group> {
        if !base.custom() || base.archived {
            return Err(DENIED);
        }
        let current = self.permitted_group(&base.id, Change::Edit)?;
        let delta = fields.patch(base, &current)?;
        if delta == json!({}) {
            return Ok(current);
        }
        let body = write(
            self.request(Method::PUT, &format!("{}/patch", path(&base.id)?))
                .json(&delta),
        )?;
        let next = checked(&body, &base.id)?;
        if !next.custom() || !next.references || fields.patch(base, &next)? != json!({}) {
            return Err(UNCERTAIN);
        }
        Ok(next)
    }
    pub(super) fn archive_group(&self, base: &Group, archive: bool) -> Result<Group> {
        if !base.custom() || base.archived == archive {
            return Err(DENIED);
        }
        let action = if archive {
            Change::Archive
        } else {
            Change::Restore
        };
        let latest = self.permitted_group(&base.id, action)?;
        if Fields::from_group(&latest) != Fields::from_group(base) {
            return Err(CONFLICT);
        }
        let resource = path(&base.id)?;
        let req = if archive {
            self.request(Method::DELETE, &resource)
        } else {
            self.request(Method::POST, &format!("{resource}/restore"))
        };
        let next = checked(&write(req)?, &base.id)?;
        if !next.custom() || next.archived != archive {
            return Err(UNCERTAIN);
        }
        Ok(next)
    }
    pub(super) fn change_members(&self, id: &str, ids: &[String], add: bool) -> Result<Reply> {
        let mut users = selected(ids)?;
        let _ = self.permitted_group(id, Change::Members)?;
        let method = if add { Method::POST } else { Method::DELETE };
        let result = write(
            self.request(method, &format!("{}/members", path(id)?))
                .json(&json!({"user_ids":users})),
        )?;
        for entry in result.as_array().ok_or(UNCERTAIN)? {
            if entry["group_id"] != id
                || (entry["delete_at"].as_i64().ok_or(UNCERTAIN)? == 0) != add
                || !users.remove(entry["user_id"].as_str().ok_or(UNCERTAIN)?)
            {
                return Err(UNCERTAIN);
            }
        }
        if !users.is_empty() {
            return Err(UNCERTAIN);
        }
        Ok(Reply::Membership(id.to_owned()))
    }
}
