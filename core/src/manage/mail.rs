//! Server email invitations are explicit actions with per-address receipts.
//! A failed read after submission is not proof that no mail was sent.
mod channels;
mod results;
pub use results::{Delivery, Report};

use super::{Info, Right, Scope};
use crate::{Capabilities, Feature, Result, Session};
use email_address::{EmailAddress, Options};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

const ACCESS: &str = "Email invitations are unavailable. Reload to check your access.";
const CHANNELS: &str = "Channel access changed. Refresh the list and review your selection.";
const ADDRESS: &str = "Enter email addresses separated by commas, spaces or new lines.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Member,
    Guest,
    GuestLink,
}

#[derive(Clone, Copy)]
pub struct Access {
    pub members: bool,
    pub guests: bool,
    pub magic: bool,
}

impl Access {
    #[must_use]
    pub fn for_team(info: &Info, config: &Capabilities) -> Option<Self> {
        if info.kind != "team" || !config.enabled(Feature::EmailInvitations) {
            return None;
        }
        let members = info.allows(Right::Add) && info.allows(Right::Share);
        let guests = config.enabled(Feature::GuestAccounts) && info.allows(Right::Guest);
        (members || guests).then_some(Self {
            members,
            guests,
            magic: guests && config.enabled(Feature::GuestLinks),
        })
    }
    #[must_use]
    pub const fn allows(self, kind: Kind) -> bool {
        match kind {
            Kind::Member => self.members,
            Kind::Guest => self.guests,
            Kind::GuestLink => self.magic,
        }
    }
}

#[derive(Clone)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub private: bool,
    pub guest_allowed: bool,
}

pub struct Audience {
    pub access: Access,
    pub channels: Vec<Channel>,
    team: String,
}

#[derive(Clone)]
pub struct Invitation {
    team: String,
    kind: Kind,
    addresses: Vec<String>,
    channels: Vec<Channel>,
    message: String,
}

fn addresses(raw: &str) -> Result<Vec<String>> {
    let rules = Options::default()
        .without_display_text()
        .without_domain_literal();
    let mut seen = HashSet::new();
    let mut list = Vec::new();
    for token in raw
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
    {
        let address = token.to_lowercase();
        if address.len() > 128
            || address.chars().any(char::is_control)
            || EmailAddress::parse_with_options(&address, rules).is_err()
        {
            return Err(ADDRESS);
        }
        if seen.insert(address.clone()) {
            list.push(address);
        }
    }
    if list.is_empty() {
        return Err(ADDRESS);
    }
    Ok(list)
}

impl Audience {
    /// Resolve the selected IDs to the exact channels shown for this team.
    ///
    /// # Errors
    /// Invalid addresses, disabled invitation types or inaccessible channels.
    pub fn review(
        &self,
        kind: Kind,
        raw: &str,
        rooms: &BTreeSet<String>,
        note: &str,
    ) -> Result<Invitation> {
        if !self.access.allows(kind) {
            return Err(ACCESS);
        }
        let addresses = addresses(raw)?;
        if kind != Kind::Member && rooms.is_empty() {
            return Err("Select at least one channel for guests.");
        }
        let channels: Vec<_> = self
            .channels
            .iter()
            .filter(|row| rooms.contains(&row.id) && (kind == Kind::Member || row.guest_allowed))
            .cloned()
            .collect();
        if channels.len() != rooms.len() {
            return Err(CHANNELS);
        }
        Ok(Invitation {
            team: self.team.clone(),
            kind,
            addresses,
            channels,
            message: note.trim().to_owned(),
        })
    }
}

impl Invitation {
    #[must_use]
    pub const fn kind(&self) -> Kind {
        self.kind
    }
    #[must_use]
    pub fn addresses(&self) -> &[String] {
        &self.addresses
    }
    #[must_use]
    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
    fn payload(&self) -> Value {
        let channels: Vec<_> = self.channels.iter().map(|r| &r.id).collect();
        let mut body = json!({"emails":self.addresses,"message":self.message});
        body[if self.kind == Kind::Member {
            "channelIds"
        } else {
            "channels"
        }] = json!(channels);
        body
    }
    fn check(&self, current: &Audience) -> Result<()> {
        if self.team != current.team || !current.access.allows(self.kind) {
            return Err(ACCESS);
        }
        if self.channels.iter().all(|selected| {
            current.channels.iter().any(|room| {
                room.id == selected.id
                    && room.name == selected.name
                    && room.private == selected.private
                    && (self.kind == Kind::Member || room.guest_allowed)
            })
        }) {
            Ok(())
        } else {
            Err(CHANNELS)
        }
    }
}

impl Session {
    pub(super) fn mail_audience(&self, scope: &Scope, path: &str) -> Result<Audience> {
        let info = self.inspect(scope, path)?;
        let access = Access::for_team(&info, &self.config).ok_or(ACCESS)?;
        let channels = self.invitable_channels(&info)?;
        Ok(Audience {
            team: scope.id().into(),
            access,
            channels,
        })
    }

    pub(super) fn send_invitations(
        &self,
        scope: &Scope,
        path: &str,
        invitation: &Invitation,
    ) -> Result<Report> {
        if invitation.team != scope.id() {
            return Err(ACCESS);
        }
        let current = self.mail_audience(scope, path)?;
        invitation.check(&current)?;
        let endpoint = match invitation.kind {
            Kind::Member => "invite/email",
            Kind::Guest | Kind::GuestLink => "invite-guests/email",
        };
        let mut request = self
            .request(Method::POST, &format!("{path}/{endpoint}"))
            .query(&[("graceful", "true")]);
        if invitation.kind == Kind::GuestLink {
            request = request.query(&[("guest_magic_link", "true")]);
        }
        let response = request.json(&invitation.payload()).send();
        Ok(Report::from_response(invitation, response))
    }
}
#[cfg(test)]
mod tests;
