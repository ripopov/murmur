use super::Team;
use crate::{Result, Session, origin, response};
use reqwest::{Method, Url};

const INVALID: &str = "Paste a valid team invitation link or invitation ID";
const OTHER: &str = "This invitation belongs to a different server. Switch accounts to continue.";

#[derive(Clone)]
enum Key {
    Id(String),
    Token(String),
}

/// The capability stays in memory and is scoped to the reviewing account.
/// Never derive Debug or serialize this, even for an expired link.
#[derive(Clone)]
pub struct Offer {
    pub team: Option<Team>,
    base: String,
    me: String,
    key: Key,
}

fn valid(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && value.bytes().all(|c| c.is_ascii_alphanumeric())
}
#[must_use]
pub fn invite_link(server: &str, id: &str) -> Option<String> {
    if !valid(id) {
        return None;
    }
    Some(format!(
        "{}/signup_user_complete/?id={id}",
        origin(server).ok()?
    ))
}
impl Key {
    fn parse(base: &str, raw: &str) -> Result<Self> {
        let raw = raw.trim();
        if valid(raw) {
            return Ok(Self::Id(raw.into()));
        }
        let url = Url::parse(raw).map_err(|_| INVALID)?;
        if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
            return Err(INVALID);
        }
        let base = Url::parse(base).map_err(|_| OTHER)?;
        let prefix = format!("{}/signup_user_complete", base.path().trim_end_matches('/'));
        let path = url.path().trim_end_matches('/');
        if url.origin() != base.origin() || !(path == prefix || path == format!("{prefix}/desktop"))
        {
            return Err(OTHER);
        }
        let mut key = None;
        for (k, v) in url
            .query_pairs()
            .filter(|(k, _)| matches!(k.as_ref(), "id" | "t" | "token" | "invite_id"))
        {
            if key.is_some() || !valid(&v) {
                return Err(INVALID);
            }
            key = Some(match k.as_ref() {
                "id" | "invite_id" => Self::Id(v.into_owned()),
                _ => Self::Token(v.into_owned()),
            });
        }
        key.ok_or(INVALID)
    }
}
pub fn registration(server: &str, raw: &str) -> Result<(&'static str, String)> {
    Ok(match Key::parse(server, raw)? {
        Key::Id(id) => ("iid", id),
        Key::Token(t) => ("t", t),
    })
}
impl Session {
    pub(super) fn preview_invite(&self, raw: &str) -> Result<Offer> {
        let key = Key::parse(&self.base, raw)?;
        let team = if let Key::Id(id) = &key {
            let row = response(self.get(&format!("teams/invite/{id}"))).map_err(
                |_| "Could not load the invitation. Check the connection or request a new link.",
            )?;
            Some(Team::parse(&row).ok_or("Malformed invitation")?)
        } else {
            // The email token has no public preview. Never rely on unsigned
            // display data or redirect parameters carried in the same URL.
            None
        };
        Ok(Offer {
            base: self.base.clone(),
            me: self.me.clone(),
            key,
            team,
        })
    }
    pub(super) fn accept_invite(&self, offer: &Offer) -> Result<String> {
        if self.me != offer.me || self.base != offer.base {
            return Err("Review the invitation from this account");
        }
        let pair = match &offer.key {
            Key::Id(id) => ("invite_id", id),
            Key::Token(t) => ("token", t),
        };
        let row=response(self.request(Method::POST,"teams/members/invite").query(&[pair]))
            .map_err(|_|"Invitation not accepted. Check your account and ask for a new invitation if this one expired.")?;
        self.joined(&row, offer.team.as_ref().map(|t| t.item.id.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invite_urls_cannot_switch_servers_or_installations() -> Result<()> {
        let base = "https://chat.test/sub";
        let link = invite_link(base, "team1").ok_or("link")?;
        assert_eq!(link, "https://chat.test/sub/signup_user_complete/?id=team1");
        assert!(matches!(Key::parse(base,&link)?,Key::Id(id) if id=="team1"));
        assert!(
            matches!(Key::parse(base,&format!("{base}/signup_user_complete/desktop?t=secret&d=unused"))?,Key::Token(t) if t=="secret")
        );
        assert!(matches!(Key::parse(base,"raw123")?,Key::Id(id) if id=="raw123"));
        assert!(invite_link(base, "x?y").is_none());
        for bad in [
            "https://chat.test/signup_user_complete/?id=team1",
            "https://chat.test.invalid/sub/signup_user_complete/?id=team1",
            "https://user:pass@chat.test/sub/signup_user_complete/?id=team1",
            "https://chat.test/sub/signup_user_complete/?id=team1&t=secret",
            "https://chat.test/sub/signup_user_complete/?t=..%2Fsecret",
            "https://chat.test/sub/signup_user_complete/?d=team1",
            "file:///sub/signup_user_complete/?id=team1",
            "",
        ] {
            assert!(Key::parse(base, bad).is_err());
        }
        Ok(())
    }
}
