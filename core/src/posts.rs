use crate::RequestBuilder;
use crate::{Event, Post, Result, Session, field, response};
use reqwest::Method;
use serde_json::{Value, json};

#[derive(Clone)]
pub enum Action {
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

impl Post {
    #[must_use]
    pub fn deleted(&self) -> bool {
        self.source == crate::delivery::Source::Deleted
    }

    // Remote deletions retain a position, never the former text, attachments,
    // integrations or reactions. Local root removals omit the placeholder.
    pub(super) fn deletion(&self, remove: bool) -> Self {
        Self::plain(&json!({
            "id":self.id,"channel_id":self.channel,"root_id":self.root,
            "user_id":self.author,"create_at":self.time,"update_at":self.revision,
            "delete_at":i64::from(!remove),
            "message":if remove { "" } else { "Message deleted" }
        }))
    }
}

impl Session {
    pub(super) fn delete_post(&self, post: &Post) -> Result<Post> {
        if !crate::quote::safe_id(&post.id) || !crate::quote::safe_id(&post.channel) {
            return Err("Invalid deletion target");
        }
        let remove = post.root.is_empty() && post.authored_by(&self.me);
        let link = self.http.connection();
        if remove {
            link.mark_delete(&post.channel, &post.id);
        }
        let result = response(self.request(Method::DELETE, &format!("posts/{}", post.id)));
        if result.is_err() && remove {
            link.take_delete(&post.channel, &post.id);
        }
        result?;
        self.http.clear_cache();
        Ok(post.deletion(remove))
    }

    pub(super) fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}/api/v4/{path}", self.base))
    }
    pub(super) fn set_reaction(&self, id: &str, emoji: &str, add: bool) -> Result<()> {
        if !crate::quote::safe_id(id)
            || !(crate::custom::allowed(emoji) || crate::emoji::lookup(emoji).is_some())
        {
            return Err("Invalid reaction target");
        }
        let request = if add {
            self.request(Method::POST, "reactions")
                .json(&json!({"post_id":id,"user_id":self.me,"emoji_name":emoji}))
        } else {
            self.request(
                Method::DELETE,
                &format!("users/me/posts/{id}/reactions/{emoji}"),
            )
        };
        response(request)?;
        Ok(())
    }
    pub(super) fn action(&self, post: Post, action: Action) -> Result<Event> {
        if post.protected() {
            return Err("This action is unavailable on protected messages");
        }
        let path = format!("posts/{}", post.id);
        let result = match action {
            Action::Delete => return self.delete_post(&post).map(Event::Deleted),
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
                self.set_reaction(&post.id, &emoji, add)?;
                "Reaction updated"
            }
        };
        let v = response(self.get(&path))?;
        Ok(Event::Changed(Post::parse(&v), result))
    }
    pub(super) fn name_directs(&self, data: &mut Value) -> Result<()> {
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
        Ok(())
    }
    pub(super) fn channels(&self, revision: u64, team: String) -> Result<Event> {
        let mut data = response(self.get(&format!("users/me/teams/{team}/channels")))?;
        self.name_directs(&mut data)?;
        let mut members = self.memberships(&team, &data)?;
        let categories = self
            .categories(&team)
            .unwrap_or_else(|_| crate::Category::fallback());
        crate::Category::apply(&categories, &mut members);
        Ok(Event::Channels(
            revision,
            team,
            crate::items(&data),
            members,
            categories,
        ))
    }
}
