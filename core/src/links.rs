//! Parse desktop and web navigation without trusting a link as a server
//! address. Only match the origin and base path of a configured session.
use crate::quote::safe_id;
use reqwest::Url;

pub(crate) fn web_url(input: &str, max: usize) -> bool {
    input.chars().count() <= max
        && !input.contains(['\\', '\n', '\r', '\t'])
        && !input.chars().any(char::is_control)
        && Url::parse(input).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Channel(String),
    Person(String),
    Group(String),
    Post(String),
    Thread(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub team: Option<String>,
    pub target: Target,
}

fn path<'a>(base: &Url, link: &'a Url) -> Option<&'a str> {
    if base.origin() != link.origin() || link.password().is_some() || !link.username().is_empty() {
        return None;
    }
    link.path()
        .strip_prefix(base.path().trim_end_matches('/'))?
        .strip_prefix('/')
}

impl Destination {
    /// Resolve a candidate with no I/O. Team-less paths use the active team.
    #[must_use]
    pub fn parse(server: &str, input: &str) -> Option<Self> {
        if input.len() > 8192
            || input.contains('\\')
            || input.chars().any(|c| c.is_whitespace() || c.is_control())
            || input
                .split('/')
                .any(|p| matches!(p, "." | "..") || p.to_ascii_lowercase().contains("%2e"))
        {
            return None;
        }
        let base = Url::parse(&crate::origin(server).ok()?).ok()?;
        let link = input
            .strip_prefix("mattermost://")
            .map_or_else(
                || Url::parse(input),
                |rest| Url::parse(&format!("{}://{rest}", base.scheme())),
            )
            .ok()?;
        let path = path(&base, &link)?.trim_end_matches('/');
        let mut parts = path.split('/');
        let first = parts.next()?;
        let second = parts.next()?;
        let (team, kind, name) = match parts.next() {
            Some(part) if parts.next().is_none() && safe_id(first) => {
                let team = (first != "_redirect").then(|| first.to_owned());
                (team, second, part)
            }
            None => (None, first, second),
            _ => return None,
        };
        let target = match kind {
            "pl" if safe_id(name) => Target::Post(name.into()),
            "threads" if safe_id(name) => Target::Thread(name.into()),
            "channels" if safe_id(name) => Target::Channel(name.into()),
            "messages" if safe_id(name) => Target::Group(name.into()),
            "messages" => {
                let peer = name
                    .strip_prefix('@')
                    .or_else(|| name.strip_prefix("%40"))?;
                if peer.is_empty()
                    || peer.len() > 64
                    || !peer
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
                {
                    return None;
                }
                Target::Person(peer.to_ascii_lowercase())
            }
            _ => return None,
        };
        Some(Self { team, target })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "https://chat.example.invalid:8050/matter/";
    #[test]
    fn channels_permalinks_and_threads_in_base_path() {
        for (link, team, target) in [
            (
                "orbit/channels/design",
                Some("orbit"),
                Target::Channel("design".into()),
            ),
            (
                "channels/off-topic/",
                None,
                Target::Channel("off-topic".into()),
            ),
            ("_redirect/pl/a12?x=y", None, Target::Post("a12".into())),
            (
                "orbit/pl/00ab#reply",
                Some("orbit"),
                Target::Post("00ab".into()),
            ),
            (
                "orbit/threads/abcdef",
                Some("orbit"),
                Target::Thread("abcdef".into()),
            ),
            (
                "messages/@Test.dev",
                None,
                Target::Person("test.dev".into()),
            ),
            (
                "orbit/messages/%40alex",
                Some("orbit"),
                Target::Person("alex".into()),
            ),
            (
                "orbit/messages/b2d",
                Some("orbit"),
                Target::Group("b2d".into()),
            ),
        ] {
            let expected = Destination {
                team: team.map(str::to_owned),
                target,
            };
            for scheme in ["https", "mattermost"] {
                let url = format!("{scheme}://chat.example.invalid:8050/matter/{link}");
                assert_eq!(Destination::parse(BASE, &url).as_ref(), Some(&expected));
            }
        }
        assert!(
            Destination::parse(
                "http://127.0.0.1:8000",
                "mattermost://127.0.0.1:8000/channels/design"
            )
            .is_some()
        );
    }
    #[test]
    fn reject_other_servers_auth_callbacks_and_non_navigation() {
        for url in [
            "mattermost://chat.example.invalid/matter/t/pl/a",
            "https://other.invalid:8050/matter/t/pl/a",
            "https://chat.example.invalid:8050/matter2/t/pl/a",
            "https://user@chat.example.invalid:8050/matter/t/pl/a",
            "https://chat.example.invalid:8050/x/../matter/t/pl/a",
            "http://chat.example.invalid:8050/matter/channels/name",
            "mattermost://chat.example.invalid:8050/matter/login/desktop?server_token=test",
            "mattermost://chat.example.invalid:8050/matter/messages/@",
            "mattermost://chat.example.invalid:8050/matter/t/pl/",
            "mattermost://chat.example.invalid:8050/matter/t/pl/a/b",
            "mattermost://chat.example.invalid:8050/matter/t/pl/a%2Fb",
            "mattermost://chat.example.invalid:8050/matter/t/pl/x\\y",
            "mattermost://chat.example.invalid:8050/matter/t/pl/a\n",
            "javascript:alert(1)",
        ] {
            assert_eq!(Destination::parse(BASE, url), None);
        }
    }
}
