use crate::{Event, Post, Result, Session, field, response};
use reqwest::{Method, blocking::RequestBuilder};
use serde_json::{Value, json};

#[derive(Clone, PartialEq, Eq)]
pub enum Collection {
    Search(String, String),
    Saved,
    Pinned(String),
    Thread(String),
}

#[derive(Clone)]
pub enum Action {
    Edit(String),
    Delete,
    Pin(bool),
    Save(bool),
    React(String, bool),
}

pub fn posts(v: &Value) -> Result<Vec<Post>> {
    let mut rows: Vec<_> = v["posts"]
        .as_object()
        .ok_or("Malformed history")?
        .values()
        .map(Post::parse)
        .collect();
    rows.sort_by_key(|p| p.time);
    Ok(rows)
}

impl Session {
    pub(super) fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}/api/v4/{path}", self.base))
            .bearer_auth(&self.token)
    }
    pub(super) fn collection(&self, query: Collection) -> Result<Event> {
        let request = match &query {
            Collection::Search(team, terms) => self
                .request(
                    Method::POST,
                    &if team.is_empty() {
                        "posts/search".to_owned()
                    } else {
                        format!("teams/{team}/posts/search")
                    },
                )
                .json(&json!({"terms":terms,"is_or_search":false,"per_page":100})),
            Collection::Saved => self.get("users/me/posts/flagged?per_page=100"),
            Collection::Pinned(id) => self.get(&format!("channels/{id}/pinned")),
            Collection::Thread(id) => self.get(&format!("posts/{id}/thread")),
        };
        let mut rows = posts(&response(request)?)?;
        if !matches!(query, Collection::Thread(_)) {
            rows.reverse();
        }
        Ok(Event::Collection(query, rows))
    }
    pub(super) fn action(&self, post: Post, action: Action) -> Result<Event> {
        let path = format!("posts/{}", post.id);
        let result = match action {
            Action::Edit(body) => {
                let v = response(
                    self.request(Method::PUT, &format!("{path}/patch"))
                        .json(&json!({"message":body})),
                )?;
                return Ok(Event::Edited(Post::parse(&v)));
            }
            Action::Delete => {
                response(self.request(Method::DELETE, &path))?;
                return Ok(Event::Deleted(post));
            }
            Action::Pin(pin) => {
                let verb = if pin { "pin" } else { "unpin" };
                response(self.request(Method::POST, &format!("{path}/{verb}")))?;
                if pin { "Pinned" } else { "Unpinned" }
            }
            Action::Save(save) => {
                let (method, url) = if save {
                    (Method::PUT, "users/me/preferences")
                } else {
                    (Method::POST, "users/me/preferences/delete")
                };
                response(self.request(method,url).json(&json!([{"category":"flagged_post","user_id":self.me,"name":post.id,"value":"true"}])))?;
                return Ok(Event::Saved(post.id, save));
            }
            Action::React(emoji, add) => {
                if add {
                    response(
                        self.request(Method::POST, "reactions")
                            .json(&json!({"post_id":post.id,"user_id":self.me,"emoji_name":emoji})),
                    )?;
                } else {
                    response(self.request(
                        Method::DELETE,
                        &format!("users/me/posts/{}/reactions/{emoji}", post.id),
                    ))?;
                }
                "Reaction updated"
            }
        };
        let v = response(self.get(&path))?;
        Ok(Event::Changed(Post::parse(&v), result))
    }
    pub(super) fn channels(&self, team: String) -> Result<Event> {
        let mut data = response(self.get(&format!("users/me/teams/{team}/channels")))?;
        let mut peers = std::collections::HashMap::new();
        for row in data.as_array().ok_or("Malformed channel list")? {
            if row["type"] == "D" {
                let name = field(row, "name");
                let peer = name.split("__").find(|s| *s != self.me).unwrap_or(&self.me);
                peers.insert(field(row, "id"), peer.to_owned());
            }
        }
        let mut names = std::collections::HashMap::new();
        for group in peers.values().collect::<Vec<_>>().chunks(100) {
            let users = response(self.request(Method::POST, "users/ids").json(group))?;
            for u in users.as_array().ok_or("Malformed profiles")? {
                names.insert(field(u, "id"), field(u, "username"));
            }
        }
        for row in data.as_array_mut().ok_or("Malformed channel list")? {
            if let Some(peer) = peers.get(&field(row, "id")) {
                row["display_name"] = json!(format!(
                    "@{}",
                    names.get(peer).map_or("Unknown user", String::as_str)
                ));
            }
        }
        let mut members = self.memberships(&team, &data)?;
        let categories = self
            .categories(&team)
            .unwrap_or_else(|_| crate::Category::fallback());
        crate::Category::apply(&categories, &mut members);
        Ok(Event::Channels(
            team,
            crate::items(&data),
            members,
            categories,
        ))
    }
}
