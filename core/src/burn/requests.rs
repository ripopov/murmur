use super::DISAPPEARING;
use crate::{
    Attachment, Feature, Post, Result, Session, pending_id, quote::safe_id, response,
    transfer::Control,
};
use jiff::Timestamp;
use reqwest::Method;
use serde_json::Value;
use zeroize::Zeroizing;

const LOST: &str = "This disappearing message is no longer available";
const DISABLED: &str = "Disappearing messages are unavailable on this server";
const UNCONFIRMED: &str =
    "Delivery could not be confirmed. Check the conversation before sending again.";

/// Excluded from the ordinary outbox, draft serializer, and automatic retries.
pub struct Letter {
    channel: String,
    message: Zeroizing<String>,
    files: Vec<Attachment>,
    pending: String,
}

impl Letter {
    #[must_use]
    pub fn new(
        channel: String,
        author: &str,
        text: String,
        paths: Vec<std::path::PathBuf>,
    ) -> Self {
        Self {
            channel,
            message: Zeroizing::new(text),
            files: paths.into_iter().map(Attachment::local).collect(),
            pending: pending_id(author),
        }
    }
}

/// A short-lived, explicitly opened copy. Cannot be cloned or serialized.
pub struct Opened {
    pub post: Box<Post>,
    message: Zeroizing<String>,
    files: Vec<Attachment>,
}
impl Opened {
    #[must_use]
    pub fn content(&self, now: i64) -> Option<(&str, &[Attachment])> {
        (!self.post.burn.as_deref()?.expired(now))
            .then_some((self.message.as_str(), self.files.as_slice()))
    }
}

/// Only an opened message can issue this request. Do not route it through
/// the gallery or transfer manager, which outlive the disappearing post.
pub struct AttachmentRead {
    file: Attachment,
    deadline: Option<i64>,
}

pub enum View {
    Image(crate::media::Raster),
    Text(Zeroizing<String>),
}
impl Opened {
    #[must_use]
    pub fn preview(&self, index: usize) -> Option<Request> {
        Some(Request::Preview(AttachmentRead {
            file: self.content(now())?.1.get(index)?.clone(),
            deadline: self.post.burn.as_deref()?.deadline(),
        }))
    }
}

pub enum Request {
    Preview(AttachmentRead),
    Open(Box<Post>),
    Erase(Box<Post>),
    Send(Letter),
}
pub enum Reply {
    Open(Opened),
    Erased(String),
    Sent(Opened),
    Preview(View),
}

fn now() -> i64 {
    Timestamp::now().as_millisecond()
}

fn check_target(p: &Post) -> Result<()> {
    if !safe_id(&p.id)
        || !safe_id(&p.channel)
        || !safe_id(&p.author)
        || !p.root.is_empty()
        || p.burn.as_deref().is_none_or(|stamp| stamp.expired(now()))
    {
        return Err(LOST);
    }
    Ok(())
}

#[derive(serde::Serialize)]
struct Payload<'a> {
    r#type: &'a str,
    message: &'a str,
    channel_id: &'a str,
    root_id: &'a str,
    pending_post_id: &'a str,
    file_ids: Vec<&'a String>,
}

impl Session {
    fn open_disappearing(&self, original: &Post) -> Result<Reply> {
        check_target(original)?;
        let stamp = original.burn.as_deref().ok_or(LOST)?;
        let mine = original.author == self.me;
        // Never start a second timer, including when another device opened it.
        let suffix = if mine || stamp.opened_until.is_some() {
            ""
        } else {
            "/reveal"
        };
        let path = format!("posts/{}{suffix}", original.id);
        let mut raw = response(
            self.get(&path)
                .header("X-Requested-With", "XMLHttpRequest")
                .header("Cache-Control", "no-store"),
        )?;
        let mut post = Box::new(Post::parse(&raw));
        check_target(&post)?;
        if post.id != original.id
            || post.author != original.author
            || post.channel != original.channel
            || raw["type"] != DISAPPEARING
            || raw["delete_at"].as_i64().unwrap_or_default() != 0
        {
            return Err(LOST);
        }
        let received = post.burn.as_mut().ok_or(LOST)?;
        if !mine && received.opened_until.is_none() {
            return Err(LOST);
        }
        received.merge(stamp);
        check_target(&post)?;
        let files = Attachment::parse(&raw);
        let message = match raw["message"].take() {
            Value::String(s) => Zeroizing::new(s),
            _ => return Err(LOST),
        };
        if message.trim().is_empty() && files.is_empty() {
            return Err(LOST);
        }
        Ok(Reply::Open(Opened {
            post,
            message,
            files,
        }))
    }

    fn send_disappearing(&self, mut letter: Letter, control: &Control) -> Result<Reply> {
        if !self.config.enabled(Feature::Burn)
            || !safe_id(&letter.channel)
            || (letter.message.trim().is_empty() && letter.files.is_empty())
            || !letter.pending.starts_with(&format!("{}:", self.me))
        {
            return Err(DISABLED);
        }
        // Recheck the flag and license before attaching any private data.
        let caps = self.configure();
        if !caps.enabled(Feature::Burn) {
            return Err(DISABLED);
        }
        if !caps.fits(&letter.message) {
            return Err("Message exceeds the server limit");
        }
        self.prepare_files(&letter.channel, &mut letter.files, control)?;
        let files: Vec<_> = letter.files.iter().map(|f| &f.id).collect();
        let data = Payload {
            r#type: DISAPPEARING,
            message: letter.message.as_str(),
            channel_id: &letter.channel,
            root_id: "",
            pending_post_id: &letter.pending,
            file_ids: files,
        };
        control.commit()?;
        let raw =
            response(self.request(Method::POST, "posts").json(&data)).map_err(|_| UNCONFIRMED)?;
        let p = Post::parse(&raw);
        if raw["type"] != DISAPPEARING
            || !safe_id(&p.id)
            || p.burn.is_none()
            || (&p.channel, &p.author) != (&letter.channel, &self.me)
            || !p.root.is_empty()
            || raw["pending_post_id"]
                .as_str()
                .is_some_and(|id| !id.is_empty() && id != letter.pending)
        {
            return Err(UNCONFIRMED);
        }
        let files = Attachment::parse(&raw);
        Ok(Reply::Sent(Opened {
            post: Box::new(p),
            message: letter.message,
            files,
        }))
    }

    fn private_file(&self, read: AttachmentRead) -> Result<Reply> {
        let expired = || read.deadline.is_some_and(|deadline| deadline <= now());
        if expired() {
            return Err(LOST);
        }
        let error = "This attachment can’t be previewed";
        let view = if read.file.image() {
            let job = crate::media::Job {
                id: read.file.id,
                preview_bounds: None,
                ticket: 0,
            };
            View::Image(self.image(&job).map_err(|_| error)?)
        } else {
            match self.preview(read.file.id) {
                Ok(crate::Event::Preview(_, crate::Preview::Text(text))) => {
                    View::Text(Zeroizing::new(text))
                }
                _ => return Err(error),
            }
        };
        if expired() {
            return Err(LOST);
        }
        Ok(Reply::Preview(view))
    }

    pub(crate) fn burn(&self, request: Request, control: &Control) -> Result<Reply> {
        control.check()?;
        match request {
            Request::Preview(file) => self.private_file(file),
            Request::Open(original) => {
                control.commit()?;
                self.open_disappearing(&original)
            }
            Request::Erase(p) => {
                check_target(&p)?;
                if p.author != self.me
                    && p.burn
                        .as_ref()
                        .is_none_or(|stamp| stamp.opened_until.is_none())
                {
                    return Err(LOST);
                }
                control.commit()?;
                let data = response(self.request(Method::DELETE, &format!("posts/{}/burn", p.id)))?;
                if data["status"] != "OK" {
                    return Err(LOST);
                }
                Ok(Reply::Erased(p.id))
            }
            Request::Send(letter) => self.send_disappearing(letter, control),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Command, Event,
        fixture::{self, Exchange},
    };
    use serde_json::json;

    const FUTURE: i64 = 9_000_000_000_000;
    fn raw(author: &str) -> Value {
        json!({"channel_id":"here","id":"p","user_id":author,"type":"burn_on_read",
            "message":"token","props":{"expire_at":FUTURE,"read_duration":60000}})
    }
    fn job(s: &Session, request: Request) -> Result<Reply> {
        let c = Control::default();
        let id = c.id();
        match s.execute(Command::Burn(request, c))? {
            Event::Burn(ticket, reply) if id == ticket => reply,
            _ => Err("Wrong ticket"),
        }
    }

    #[test]
    fn reveal_resume_burn_and_sender_paths_are_distinct() -> fixture::Test {
        let mut revealed = raw("author");
        revealed["metadata"]["expire_at"] = json!(FUTURE - 1);
        revealed["file_ids"] = json!(["f"]);
        let mine = raw("reader");
        let p = Box::new(Post::parse(&raw("author")));
        let delete = || Exchange::new("DELETE", "posts/p/burn", json!({"status":"OK"}));
        fixture::run(
            vec![
                Exchange::new("GET", "posts/p/reveal", revealed.clone()),
                Exchange::new("GET", "files/f/preview", json!("private text")),
                Exchange::new("GET", "posts/p", revealed),
                delete(),
                Exchange::new("GET", "posts/p", mine.clone()),
                delete(),
            ],
            |s| {
                assert!(job(s, Request::Erase(p.clone())).is_err());
                let Reply::Open(first) = job(s, Request::Open(p))? else {
                    return Err("reveal".into());
                };
                let (body, files) = first.content(FUTURE - 2).ok_or("lost early")?;
                assert_eq!(body, "token");
                assert_eq!(files[0].id, "f");
                assert!(first.preview(1).is_none());
                assert!(
                    matches!(job(s,first.preview(0).ok_or("no preview")?)?,Reply::Preview(View::Text(t)) if t.contains("private text"))
                );
                let stale = AttachmentRead {
                    file: files[0].clone(),
                    deadline: Some(1),
                };
                assert!(job(s, Request::Preview(stale)).is_err());
                assert!(first.content(FUTURE - 1).is_none());
                assert!(!serde_json::to_string(&first.post)?.contains("token"));
                let Reply::Open(again) = job(s, Request::Open(first.post))? else {
                    return Err("resume".into());
                };
                assert!(matches!(job(s,Request::Erase(again.post))?,Reply::Erased(id) if id=="p"));
                let Reply::Open(own) = job(s, Request::Open(Box::new(Post::parse(&mine))))? else {
                    return Err("sender".into());
                };
                assert!(own.content(FUTURE - 1).is_some());
                assert!(matches!(
                    job(s, Request::Erase(own.post))?,
                    Reply::Erased(_)
                ));
                Ok(())
            },
        )
    }

    #[test]
    fn revoked_readers_cannot_load_private_images_or_text() -> fixture::Test {
        let v = json!({"file_ids":["a","b"],"metadata":{"files":[
            {"id":"a","name":"pic.png"},{"id":"b","name":"text.txt"}]}});
        fixture::run(
            vec![
                Exchange::new("GET", "files/a", json!({"message":"token"})).status(403),
                Exchange::new("GET", "files/b/preview", json!({"message":"token"})).status(403),
            ],
            |s| {
                for file in Attachment::parse(&v) {
                    let read = AttachmentRead {
                        file,
                        deadline: Some(FUTURE),
                    };
                    assert!(job(s, Request::Preview(read)).is_err_and(|e| !e.contains("token")));
                }
                Ok(())
            },
        )
    }
    #[test]
    fn missing_deadline_bad_scope_and_revoked_access_fail_closed() -> fixture::Test {
        let replies = [
            ("metadata", json!(null)),
            ("channel_id", json!("different")),
            ("user_id", json!("reader")),
            ("id", json!("other")),
            ("type", json!("")),
            ("delete_at", json!(1)),
            ("restricted", json!(true)),
            ("message", json!("")),
            ("metadata", json!({"expire_at":1})),
        ];
        let count = replies.len();
        let mut script: Vec<_> = replies
            .into_iter()
            .map(|(key, value)| {
                let mut raw = raw("author");
                raw["metadata"] = json!({"expire_at":FUTURE});
                raw[key] = value;
                Exchange::new("GET", "posts/p/reveal", raw)
            })
            .collect();
        script.push(Exchange::new("GET", "posts/p/reveal", json!({"message":"token"})).status(403));
        fixture::run(script, |s| {
            let p = Box::new(Post::parse(&raw("author")));
            for _ in 0..=count {
                assert!(job(s, Request::Open(p.clone())).is_err_and(|e| !e.contains("token")));
            }
            let mut old = raw("author");
            old["props"]["expire_at"] = json!(2);
            assert!(job(s, Request::Open(Box::new(Post::parse(&old)))).is_err());
            Ok(())
        })
    }

    fn config(sku: &str) -> [Exchange; 2] {
        [
            Exchange::new(
                "GET",
                "config/client?format=old",
                json!({"EnableBurnOnRead":"true","BurnOnReadDurationSeconds":"60"}),
            ),
            Exchange::new(
                "GET",
                "license/client?format=old",
                json!({"IsLicensed":"true","SkuShortName":sku}),
            ),
        ]
    }
    #[test]
    fn cancelled_upload_rejected_erase_and_shorter_limits_are_not_successes() -> fixture::Test {
        let mut script = Vec::from(config("advanced"));
        script.extend([
            Exchange::new(
                "GET",
                "config/client?format=old",
                json!({"EnableBurnOnRead":true,"MaxPostSize":2}),
            ),
            Exchange::new(
                "GET",
                "license/client?format=old",
                json!({"IsLicensed":true,"SkuShortName":"advanced"}),
            ),
            Exchange::new("DELETE", "posts/p/burn", json!({"status":"FAIL"})),
        ]);
        fixture::run(script, |s| {
            s.config = s.configure();
            let c = Control::default();
            let letter = Letter::new(
                "here".into(),
                "reader",
                String::new(),
                vec!["private.txt".into()],
            );
            assert!(c.cancel());
            assert!(s.burn(Request::Send(letter), &c).is_err());
            let note = Letter::new("here".into(), "reader", "token".into(), vec![]);
            assert!(job(s, Request::Send(note)).is_err_and(|e| e.contains("limit")));
            assert!(job(s, Request::Erase(Box::new(Post::parse(&raw("reader"))))).is_err());
            Ok(())
        })
    }

    #[test]
    fn recheck_license_send_exact_type_and_never_fall_back_to_normal() -> fixture::Test {
        let note = || Letter::new("here".into(), "reader", "token".into(), vec![]);
        let letter = note();
        let mut script = Vec::from(config("advanced"));
        script.extend(config("enterprise"));
        script.extend(config("advanced"));
        script.push(Exchange::new("POST", "posts", raw("reader")).expect(json!({
            "message":"token","type":"burn_on_read","pending_post_id":letter.pending,
            "channel_id":"here","file_ids":[],"root_id":""
        })));
        script.extend(config("advanced"));
        script.push(Exchange::new(
            "POST",
            "posts",
            json!({"message":"token","channel_id":"here","id":"p","user_id":"reader"}),
        ));
        fixture::run(script, |s| {
            assert!(job(s, Request::Send(note())).is_err());
            s.config = s.configure();
            assert!(s.config.enabled(Feature::Burn));
            assert_eq!(s.config.burn_seconds, 60);
            assert!(job(s, Request::Send(note())).is_err_and(|e| e == DISABLED));
            assert!(
                matches!(job(s,Request::Send(letter))?,Reply::Sent(p) if p.post.protected() && p.post.body!="token" && p.content(0).is_some_and(|(body,_)|body=="token"))
            );
            assert!(job(s, Request::Send(note())).is_err_and(|e| e == UNCONFIRMED));
            Ok(())
        })
    }
}
