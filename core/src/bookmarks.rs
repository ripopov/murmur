//! Channel bookmarks have their own permissions, file ownership and ordering.
//! Never treat a file id without matching file metadata as a download grant.
use crate::{
    Attachment, Feature, Result, Selection, Session, emoji, field, manage::Scope, quote::safe_id,
    response, transfer::Control,
};
use reqwest::{Method, Url};
use serde_json::{Value, json};
use std::{collections::HashSet, path::PathBuf};

pub const LIMIT: usize = 50;
const CHANGED: &str = "The bookmarks changed. Reload them before trying again.";
const INVALID: &str = "Invalid channel bookmarks response";
const BAD_URL: &str = "Use an HTTP or HTTPS link without credentials (up to 1024 characters)";
const DISABLED: &str = "Channel bookmarks unavailable";

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub enum Action {
    Add,
    Edit,
    Delete,
    Order,
}
impl Action {
    pub(crate) const ALL: [Self; 4] = [Self::Add, Self::Edit, Self::Delete, Self::Order];
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Edit => "edit",
            Self::Delete => "delete",
            Self::Order => "order",
        }
    }
}
pub type Rights = HashSet<Action>;

#[derive(Clone, PartialEq, Eq)]
pub enum Target {
    Link(String),
    File(Box<Attachment>),
    Board(String),
    Unavailable,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub id: String,
    pub name: String,
    pub emoji: String,
    pub target: Target,
    updated: i64,
    order: usize,
    managed: bool,
}
impl Bookmark {
    #[must_use]
    pub const fn managed(&self) -> bool {
        self.managed
    }
    fn parse(channel: &str, base: &str, row: &Value) -> Result<Self> {
        let id = field(row, "id");
        let name = field(row, "display_name");
        if !safe_id(&id) || row["channel_id"] != channel || name.trim().is_empty() {
            return Err(INVALID);
        }
        let url = field(row, "link_url");
        let target = match row["type"].as_str() {
            Some("link") if valid_url(&url) => Target::Link(url),
            Some("board")
                if url.starts_with('/')
                    && !url.starts_with("//")
                    && valid_url(&format!("{base}{url}")) =>
            {
                Target::Board(format!("{base}{url}"))
            }
            Some("file") => Attachment::from_result(&row["file"])
                .filter(|f| f.id == row["file_id"])
                .map_or(Target::Unavailable, |f| Target::File(Box::new(f))),
            _ => Target::Unavailable,
        };
        Ok(Self {
            id,
            name,
            emoji: field(row, "emoji"),
            target,
            updated: row["update_at"].as_i64().unwrap_or_default(),
            order: row["sort_order"]
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .ok_or(INVALID)?,
            managed: !matches!(row["type"].as_str(), Some("link" | "file")),
        })
    }
}

fn valid_url(input: &str) -> bool {
    input.chars().count() <= 1024
        && !input.contains(['\\', '\n', '\r', '\t'])
        && !input.chars().any(char::is_control)
        && Url::parse(input).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
        })
}

pub enum Source {
    Link(String),
    File(PathBuf),
    KeepFile,
}
pub struct Form {
    pub name: String,
    pub emoji: String,
    pub source: Source,
}
impl Form {
    fn payload(&self, original: Option<&Bookmark>) -> Result<Value> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err("Give the bookmark a name of 1–64 characters");
        }
        let icon = self.emoji.trim().trim_matches(':');
        let icon = if icon.is_ascii() {
            icon
        } else {
            emoji::all()
                .find(|s| s.glyph == icon)
                .map_or(icon, |s| s.name)
        };
        if !icon.is_empty() && !safe_id(icon) && emoji::lookup(icon).is_none() {
            return Err("Choose an emoji or enter its shortcode");
        }
        let mut data = json!({"display_name":name, "emoji":icon});
        let kind = match &self.source {
            Source::Link(link) => {
                if !valid_url(link.trim()) {
                    return Err(BAD_URL);
                }
                if let Some(old) = original {
                    let Target::Link(url) = &old.target else {
                        return Err(CHANGED);
                    };
                    if url != link.trim() {
                        data["image_url"] = json!("");
                    }
                }
                data["link_url"] = json!(link.trim());
                "link"
            }
            Source::File(_) | Source::KeepFile => {
                if original.is_some_and(|old| !matches!(old.target, Target::File(_)))
                    || original.is_none() && matches!(self.source, Source::KeepFile)
                {
                    return Err("Choose a file");
                }
                "file"
            }
        };
        if original.is_none() {
            data["type"] = json!(kind);
        }
        Ok(data)
    }
}

pub enum Request {
    List,
    Permissions,
    Save(Option<Box<Bookmark>>, Form),
    Delete(Box<Bookmark>),
    Move(Box<Bookmark>, usize, Vec<String>),
}
pub enum Reply {
    Listed(Vec<Bookmark>),
    Permissions(Rights),
    Changed,
}

fn parse_list(raw: &Value, channel: &str, base: &str) -> Result<Vec<Bookmark>> {
    let mut ids = HashSet::new();
    let mut rows = vec![];
    if raw.is_null() {
        return Ok(rows);
    }
    for item in raw.as_array().ok_or(INVALID)? {
        if item["delete_at"].as_i64().unwrap_or_default() != 0 {
            continue;
        }
        let row = Bookmark::parse(channel, base, item)?;
        if !ids.insert(row.id.clone()) {
            return Err(INVALID);
        }
        rows.push(row);
    }
    rows.sort_by_key(|row| row.order);
    Ok(rows)
}

impl Session {
    pub(super) fn bookmarks(
        &self,
        channel: &str,
        request: Request,
        control: &Control,
    ) -> Result<Reply> {
        control.check()?;
        if !self.config.enabled(Feature::Bookmarks) || !safe_id(channel) {
            return Err(DISABLED);
        }
        let path = format!("channels/{channel}/bookmarks");
        if matches!(request, Request::Permissions) {
            let info = self.inspect(
                &Scope::Channel(channel.into()),
                &format!("channels/{channel}"),
            )?;
            return Ok(Reply::Permissions(info.bookmark_rights()));
        }
        let rows = parse_list(&response(self.get(&path))?, channel, &self.base)?;
        let item_path = |original: &Bookmark| {
            if rows.contains(original) {
                Ok(format!("{path}/{}", original.id))
            } else {
                Err(CHANGED)
            }
        };
        let request = match request {
            Request::List | Request::Permissions => return Ok(Reply::Listed(rows)),
            Request::Save(original, form) => {
                let (method, endpoint) = if let Some(ref old) = original {
                    if old.managed() {
                        return Err(DISABLED);
                    }
                    (Method::PATCH, item_path(old)?)
                } else {
                    if rows.len() >= LIMIT {
                        return Err("Each channel can have up to 50 bookmarks");
                    }
                    (Method::POST, path)
                };
                let mut payload = form.payload(original.as_deref())?;
                if let Source::File(file) = form.source {
                    if !self.config.enabled(Feature::Uploads) {
                        return Err(Selection::DISABLED);
                    }
                    let mut attachment = Attachment::local(file);
                    let config = response(self.get("config/client?format=old"))?;
                    self.upload(
                        channel,
                        &mut attachment,
                        &config,
                        control,
                        (0, 1),
                        "files?bookmark=true",
                    )?;
                    payload["file_id"] = json!(attachment.id);
                }
                self.request(method, &endpoint).json(&payload)
            }
            Request::Delete(row) => {
                if row.managed() {
                    return Err(DISABLED);
                }
                self.request(Method::DELETE, &item_path(&row)?)
            }
            Request::Move(row, index, order) => {
                if index >= rows.len() || !rows.iter().map(|r| &r.id).eq(&order) {
                    return Err(CHANGED);
                }
                self.request(Method::POST, &format!("{}/sort_order", item_path(&row)?))
                    .json(&index)
            }
        };
        control.commit()?;
        response(request)?;
        // An edit by another member may replace the bookmark ID. Refetch the
        // canonical list on every successful write, including a reordering.
        Ok(Reply::Changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Command, Event,
        fixture::{self, Exchange, Test},
    };

    const PATH: &str = "channels/chat/bookmarks";
    fn link() -> Value {
        json!({"channel_id":"chat","id":"docs","sort_order":0,"type":"link","display_name":"Docs","link_url":"https://docs.example.org","emoji":"star","update_at":36})
    }
    fn file() -> Value {
        json!({"channel_id":"chat","id":"minutes","sort_order":1,"type":"file","display_name":"Minutes","file_id":"text","file":{"id":"text","name":"../report.txt"}})
    }
    fn license() -> Vec<Exchange> {
        vec![
            Exchange::new("GET", "config/client?format=old", json!({})),
            Exchange::new(
                "GET",
                "license/client?format=old",
                json!({"IsLicensed":"true"}),
            ),
        ]
    }
    fn form(source: Source) -> Form {
        Form {
            name: "  Cases  ".into(),
            emoji: ":star:".into(),
            source,
        }
    }
    #[test]
    fn list_tombstones_boards_and_restricted_files() -> Test {
        let board = json!({"channel_id":"chat","id":"board","sort_order":2,"type":"board","display_name":"Board","link_url":"/project/board"});
        let mut b = file();
        b["file"]["restricted"] = json!(true);
        let mut rows = parse_list(
            &json!([board,b,{"delete_at":1},link()]),
            "chat",
            "https://example.org",
        )?;
        assert_eq!(rows.len(), 3);
        assert!(matches!(rows[0].target, Target::Link(_)));
        assert!(matches!(rows[1].target, Target::Unavailable));
        assert!(rows[2].managed());
        assert!(
            matches!(&rows[2].target,Target::Board(s) if s=="https://example.org/project/board")
        );
        b["file"] = json!({"id":"other","name":"other.txt"});
        rows = parse_list(&json!([b]), "chat", "")?;
        assert!(matches!(rows[0].target, Target::Unavailable));
        for value in [json!([link(), link()]), json!([{"id":"a"}]), json!({})] {
            assert!(parse_list(&value, "chat", "").is_err());
        }
        assert!(parse_list(&json!([file()]), "other", "").is_err());
        assert!(parse_list(&Value::Null, "chat", "")?.is_empty());
        Ok(())
    }
    #[test]
    fn validate_targets_and_normalize_user_input() -> Test {
        for url in [
            "file:///tmp/x",
            "javascript:unsafe",
            "http://u:p@example.org",
            "//example.org",
            "https://host\r\nx",
        ] {
            assert_eq!(form(Source::Link(url.into())).payload(None), Err(BAD_URL));
        }
        let mut entry = form(Source::Link(" https://test/ ".into()));
        entry.emoji = "⭐".into();
        assert_eq!(
            entry.payload(None)?,
            json!({"type":"link","display_name":"Cases","emoji":"star","link_url":"https://test/"})
        );
        entry.emoji = "x/y".into();
        assert!(entry.payload(None).is_err());
        entry.name = "字".repeat(65);
        assert!(entry.payload(None).is_err());
        let item = Bookmark::parse("chat", "", &file())?;
        let Target::File(f) = &item.target else {
            return Err(INVALID.into());
        };
        assert_eq!(f.name, "report.txt");
        assert_eq!(
            form(Source::KeepFile).payload(Some(&item))?,
            json!({"display_name":"Cases","emoji":"star"})
        );
        assert!(form(Source::KeepFile).payload(None).is_err());
        assert_eq!(
            form(Source::File("file".into())).payload(None)?["type"],
            "file"
        );
        Ok(())
    }
    #[test]
    fn create_edit_move_delete_and_reject_stale_writes() -> Test {
        let mut script = license();
        let latest = || Exchange::new("GET", PATH, json!([file(), link()]));
        let item = format!("{PATH}/docs");
        script.extend([
            Exchange::new("GET",PATH,json!([])),
            Exchange::new("POST",PATH,link()).expect(json!({"type":"link","display_name":"Cases","emoji":"star","link_url":"https://test/"})),
            latest(),latest(),
            Exchange::new("PATCH",&item,json!({"updated":link()})).expect(json!({"display_name":"Cases","emoji":"star","link_url":"https://test/","image_url":""})),
            latest(),
            Exchange::new("POST",&format!("{item}/sort_order"),json!([file(),link()])).expect(json!(1)),
            latest(),
            Exchange::new("DELETE",&item,link()),
            Exchange::new("GET",PATH,json!([file()])),
            latest(),
        ]);
        fixture::run(script, |s| {
            assert!(
                s.bookmarks("chat", Request::List, &Control::default())
                    .is_err()
            );
            s.config = s.configure();
            let job = |req| s.bookmarks("chat", req, &Control::default());
            let save = |old| Request::Save(old, form(Source::Link("https://test/".into())));
            assert!(matches!(job(save(None))?, Reply::Changed));
            let c = Control::default();
            let id = c.id();
            let Event::Bookmarks(ch, ticket, Ok(Reply::Listed(list))) =
                s.execute(Command::Bookmarks("chat".into(), Request::List, c))?
            else {
                return Err(INVALID.into());
            };
            assert_eq!(ch, "chat");
            assert_eq!(ticket, id);
            let row = Box::new(list[0].clone());
            job(save(Some(row.clone())))?;
            job(Request::Move(
                row.clone(),
                1,
                vec!["docs".into(), "minutes".into()],
            ))?;
            job(Request::Delete(row.clone()))?;
            assert!(matches!(job(Request::Delete(row.clone())), Err(CHANGED)));
            assert!(matches!(job(Request::Move(row, 0, vec![])), Err(CHANGED)));
            Ok(())
        })
    }
    #[test]
    fn files_use_the_bookmark_upload_endpoint_and_do_not_leak_local_paths() -> Test {
        let mut script = license();
        let data = file();
        script.extend([
            Exchange::new("GET", PATH, json!([])),
            Exchange::new("GET", "config/client?format=old", json!({})),
            Exchange::new(
                "POST",
                "files?bookmark=true",
                json!({"file_infos":[data["file"]]}),
            ),
            Exchange::new("POST", PATH, data).expect(
                json!({"type":"file","display_name":"Cases","emoji":"star","file_id":"text"}),
            ),
        ]);
        fixture::run(script, |s| {
            s.config = s.configure();
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("report.txt");
            std::fs::write(&path, "Text")?;
            let cmd = Request::Save(None, form(Source::File(path)));
            assert!(matches!(
                s.bookmarks("chat", cmd, &Control::default())?,
                Reply::Changed
            ));
            Ok(())
        })
    }
    #[test]
    fn protect_managed_boards_and_enforce_server_limit_before_upload() -> Test {
        let board = json!({"channel_id":"chat","id":"board","sort_order":2,"type":"board","display_name":"Board","link_url":"/project/board"});
        let rows: Vec<_> = (0..LIMIT)
            .map(|i| {
                let mut b = link();
                b["id"] = json!(format!("item{i}"));
                b
            })
            .collect();
        let mut script = license();
        script.extend([
            Exchange::new("GET", PATH, json!(rows)),
            Exchange::new("GET", PATH, json!([board])),
            Exchange::new("GET", PATH, json!([board])),
        ]);
        fixture::run(script, |s| {
            s.config = s.configure();
            let job = |cmd| s.bookmarks("chat", cmd, &Control::default());
            let item = Box::new(Bookmark::parse("chat", &s.base, &board)?);
            assert!(job(Request::Save(None, form(Source::File("unknown".into())))).is_err());
            assert!(matches!(job(Request::Delete(item.clone())), Err(DISABLED)));
            assert!(matches!(
                job(Request::Save(Some(item), form(Source::KeepFile))),
                Err(DISABLED)
            ));
            Ok(())
        })
    }
    #[test]
    fn permission_loading_and_cancel_before_transfer() -> Test {
        let mut script = license();
        script.extend([
            Exchange::new("GET", "channels/chat", json!({"id":"chat","type":"D"})),
            Exchange::new("GET", "channels/chat/stats", json!({})),
            Exchange::new(
                "GET",
                "channels/chat/members/reader",
                json!({"user_id":"reader"}),
            ),
        ]);
        fixture::run(script, |s| {
            s.config = s.configure();
            let c = Control::default();
            assert!(
                matches!(s.bookmarks("chat",Request::Permissions,&c)?,Reply::Permissions(rights) if rights.contains(&Action::Add))
            );
            assert!(c.cancel());
            assert!(matches!(
                s.bookmarks("chat", Request::List, &c),
                Err(crate::transfer::CANCELLED)
            ));
            Ok(())
        })
    }
}
