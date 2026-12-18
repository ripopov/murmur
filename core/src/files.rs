mod document;
pub use document::DOCUMENT_LIMIT;
mod intake;
pub use intake::Selection;
mod staged;
use crate::{
    Event, Post, Result, Session, field, response,
    transfer::{self, Control},
};
use reqwest::{Method, blocking::multipart};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub use staged::Manifest;
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_size: Option<(u16, u16)>,
    local: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    capture: Option<staged::Blob>,
}

fn safe_name(raw: &str) -> String {
    let name = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim_matches([' ', '.']);
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return "attachment".into();
    }
    let name = name.replace([':', '<', '>', '"', '|', '?', '*'], "_");
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].into_iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|s| {
            matches!(
                s,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if reserved { format!("_{name}") } else { name }
}
impl Attachment {
    #[must_use]
    pub fn pasted_text(&self) -> bool {
        self.capture.is_some() && self.name == "pasted-text.txt"
    }
    pub(crate) fn capture_id(&self) -> Option<&str> {
        self.capture.as_ref().map(|b| b.id.as_str())
    }
    #[must_use]
    pub fn local(path: PathBuf) -> Self {
        let name = safe_name(
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default(),
        );
        Self {
            id: String::new(),
            name,
            image_size: None,
            local: Some(path),
            capture: None,
        }
    }
    fn accessible(info: &Value) -> bool {
        info["redacted"] != true
            && info["restricted"] != true
            && info["delete_at"].as_i64().is_none_or(|t| t == 0)
    }
    fn dimensions(info: &Value) -> Option<(u16, u16)> {
        let w = u16::try_from(info["width"].as_u64()?).ok()?;
        let h = u16::try_from(info["height"].as_u64()?).ok()?;
        (w > 0 && h > 0).then_some((w, h))
    }
    pub(super) fn from_result(info: &Value) -> Option<Self> {
        let id = info["id"].as_str()?;
        if !Self::accessible(info)
            || id.is_empty()
            || id.len() > 128
            || !id.bytes().all(|c| c.is_ascii_alphanumeric())
        {
            return None;
        }
        Some(Self {
            id: id.into(),
            name: safe_name(info["name"].as_str()?),
            image_size: Self::dimensions(info),
            local: None,
            capture: None,
        })
    }
    pub(super) fn parse(post: &Value) -> Vec<Self> {
        if !Self::accessible(post) {
            return vec![];
        }
        post["file_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|id| {
                !id.is_empty() && id.len() <= 128 && id.bytes().all(|c| c.is_ascii_alphanumeric())
            })
            .filter_map(|id| {
                let info = post["metadata"]["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|f| f["id"] == id);
                if (info.is_none()
                    && post["metadata"]["redacted_file_count"]
                        .as_u64()
                        .is_some_and(|n| n > 0))
                    || info.is_some_and(|row| !Self::accessible(row))
                {
                    return None;
                }
                Some(Self {
                    id: id.into(),
                    name: info
                        .map_or_else(|| "attachment".into(), |f| safe_name(&field(f, "name"))),
                    image_size: info.and_then(Self::dimensions),
                    local: None,
                    capture: None,
                })
            })
            .collect()
    }
}

pub enum Preview {
    Jpeg(Vec<u8>),
    Png(Vec<u8>),
    Text(String),
}
const FILE_ERROR: &str = "Could not transfer attachment";
pub fn file_limit(config: &Value) -> u64 {
    let val = &config["MaxFileSize"];
    val.as_u64()
        .or_else(|| val.as_str()?.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(u64::MAX)
}
fn validate_upload(config: &Value, size: u64) -> Result<()> {
    let enabled = &config["EnableFileAttachments"];
    if enabled == false || enabled == "false" {
        return Err(Selection::DISABLED);
    }
    if size > file_limit(config) {
        return Err(Selection::LARGE);
    }
    Ok(())
}
impl Session {
    pub(super) fn upload(
        &self,
        channel: &str,
        file: &mut Attachment,
        config: &Value,
        control: &Control,
        (index, count): (usize, usize),
        endpoint: &'static str,
    ) -> Result<bool> {
        control.check()?;
        let (reader, size): (Box<dyn Read + Send>, u64) = if let Some(path) = &file.local {
            let (handle, size) = intake::open(path)?;
            validate_upload(config, size)?;
            (Box::new(handle.take(size)), size)
        } else if let Some(blob) = &file.capture {
            validate_upload(config, blob.size)?;
            (blob.reader(&self.capture_dir()?)?, blob.size)
        } else if crate::quote::safe_id(&file.id) {
            return Ok(false);
        } else {
            return Err(FILE_ERROR);
        };
        let part = multipart::Part::reader_with_length(
            control.reader(reader, Some(size), index, count),
            size,
        );
        let form = multipart::Form::new()
            .text("channel_id", channel.to_owned())
            .part("files", part.file_name(file.name.clone()));
        let reply = self
            .request(Method::POST, endpoint)
            .timeout(Duration::from_secs(300))
            .multipart(form)
            .send()
            .map_err(|_| {
                if control.cancelled() {
                    transfer::CANCELLED
                } else {
                    FILE_ERROR
                }
            })?;
        if reply.status() == reqwest::StatusCode::PAYLOAD_TOO_LARGE {
            return Err(Selection::LARGE);
        }
        let data = crate::decode_response(reply)?;
        *file = Attachment::from_result(&data["file_infos"][0]).ok_or(FILE_ERROR)?;
        Ok(true)
    }
    pub(super) fn prepare_files(
        &self,
        channel: &str,
        files: &mut [Attachment],
        control: &Control,
    ) -> Result<()> {
        control.check()?;
        if files.len() > Selection::LIMIT {
            return Err(Selection::TOO_MANY);
        }
        let mut config = Value::Null;
        if files
            .iter()
            .any(|f| f.local.is_some() || f.capture.is_some())
        {
            config = response(self.get("config/client?format=old"))?;
            for file in files.iter() {
                if let Some(path) = &file.local {
                    validate_upload(&config, intake::open(path)?.1)?;
                } else if let Some(blob) = &file.capture {
                    validate_upload(&config, blob.size)?;
                }
            }
        }
        let count = files.len();
        for index in 0..count {
            if self.upload(
                channel,
                &mut files[index],
                &config,
                control,
                (index, count),
                "files",
            )? {
                control.checkpoint(files);
            }
        }
        control.check()
    }
    pub(super) fn send(&self, p: &mut Post) -> Result<()> {
        self.send_with(p, &Control::default())
    }
    pub(super) fn send_event(&self, mut p: Post, control: &Control) -> Event {
        let result = self.send_with(&mut p, control);
        p.failed = result.is_err();
        Event::Transfer(transfer::Update::Sent(control.id(), Box::new(p), result))
    }
    pub(super) fn send_with(&self, p: &mut Post, control: &Control) -> Result<()> {
        if let Some(msg) = p.priority.problem(&self.config, &p.root, &p.body) {
            return Err(msg);
        }
        let wire = p.wire(&p.body);
        if !self.config.fits(&wire) {
            return Err("Message exceeds the server limit");
        }
        self.prepare_files(&p.channel, &mut p.files, control)?;
        let ids: Vec<_> = p.files.iter().map(|f| &f.id).collect();
        let mut body = json!({"channel_id":p.channel,"message":wire,"pending_post_id":p.pending,"root_id":p.root,"file_ids":ids});
        if p.priority.active() {
            body["metadata"]["priority"] = p.priority.json();
        }
        if let Some(copy) = &p.original {
            body["props"] = copy.props();
        }
        if let Some(q) = &p.quote {
            body["props"][crate::quote::PROPERTY] = json!(q.id);
        }
        control.commit()?;
        let v = response(self.request(Method::POST, "posts").json(&body))?;
        let mut confirmed = Post::parse(&v);
        if !crate::quote::safe_id(&confirmed.id)
            || confirmed.channel != p.channel
            || confirmed.author != p.author
            || confirmed.root != p.root
            || (!confirmed.pending.is_empty() && confirmed.pending != p.pending)
        {
            return Err("Delivery unconfirmed. Check the conversation before retrying.");
        }
        confirmed.pending.clone_from(&p.pending);
        // A server can reorder attachments or omit a rejected file. Match by ID.
        for file in &mut confirmed.files {
            if let Some(sent) = p.files.iter().find(|f| f.id == file.id) {
                file.clone_from(sent);
            }
        }
        *p = confirmed;
        Ok(())
    }
    pub(super) fn download(&self, id: &str, path: &Path, control: &Control) -> Result<()> {
        control.check()?;
        if !crate::quote::safe_id(id) {
            return Err(FILE_ERROR);
        }
        let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or(FILE_ERROR)?)
            .map_err(|_| FILE_ERROR)?;
        let data = self
            .get(&format!("files/{id}"))
            .timeout(Duration::from_secs(300))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|_| FILE_ERROR)?;
        let total = data.content_length();
        let mut measured = control.reader(data, total, 0, 1);
        let copied = std::io::copy(&mut measured, temp.as_file_mut()).map_err(|_| {
            if control.cancelled() {
                transfer::CANCELLED
            } else {
                FILE_ERROR
            }
        })?;
        if total.is_some_and(|len| len != copied) {
            return Err(FILE_ERROR);
        }
        temp.as_file().sync_all().map_err(|_| FILE_ERROR)?;
        control.commit()?;
        temp.persist_noclobber(path)
            .map_err(|_| "Cannot save here. Choose a new filename.")?;
        Ok(())
    }
    pub(super) fn preview(&self, id: String) -> Result<Event> {
        if !crate::quote::safe_id(&id) {
            return Err(FILE_ERROR);
        }
        let path = format!("files/{id}");
        let data = self
            .get(&format!("{path}/preview"))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .or_else(|e| {
                // A missing derivative may be read from the original. Never
                // retry a permission failure through a different route.
                if !e
                    .status()
                    .is_some_and(|s| matches!(s.as_u16(), 400 | 404 | 415 | 501))
                {
                    return Err(e);
                }
                self.get(&path)
                    .send()
                    .and_then(reqwest::blocking::Response::error_for_status)
            })
            .map_err(|_| FILE_ERROR)?;
        let mut bytes = Vec::new();
        data.take(1_048_577)
            .read_to_end(&mut bytes)
            .map_err(|_| FILE_ERROR)?;
        decode_preview(id, bytes)
    }
}
pub fn decode_preview(id: String, bytes: Vec<u8>) -> Result<Event> {
    if bytes.len() > 1_048_576 {
        return Err("Preview too large. Download the file instead.");
    }
    let format = image::guess_format(&bytes).ok();
    if matches!(
        format,
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    ) {
        let (width, height) = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|_| FILE_ERROR)?
            .into_dimensions()
            .map_err(|_| "Invalid image")?;
        if width.max(height) > 8192 || width.saturating_mul(height) > 4_194_304 {
            return Err("Image dimensions too large");
        }
    }
    let view = if format == Some(image::ImageFormat::Jpeg) {
        Preview::Jpeg(bytes)
    } else if format == Some(image::ImageFormat::Png) {
        Preview::Png(bytes)
    } else {
        Preview::Text(
            String::from_utf8(bytes)
                .ok()
                .filter(|s| !s.contains('\0'))
                .ok_or("Unsupported preview")?,
        )
    };
    Ok(Event::Preview(id, view))
}
#[cfg(test)]
pub mod tests {
    use super::*;
    #[test]
    fn only_a_missing_preview_can_fall_back_to_the_original() -> crate::fixture::Test {
        use crate::fixture::Exchange;
        crate::fixture::run(
            vec![
                Exchange::new("GET", "files/img/preview", json!(null)).status(403),
                Exchange::new("GET", "files/text/preview", json!(null)).status(404),
                Exchange::new("GET", "files/text", json!("hello")),
            ],
            |s| {
                assert!(s.preview("img".into()).is_err());
                assert!(
                    matches!(s.preview("text".into())?,Event::Preview(_,Preview::Text(t)) if t.contains("hello"))
                );
                Ok(())
            },
        )
    }

    #[test]
    fn cancelled_and_unconfirmed_delivery_preserve_the_same_unsent_post() -> crate::fixture::Test {
        use crate::fixture::Exchange;
        crate::fixture::run(
            vec![
                Exchange::new(
                    "POST",
                    "posts",
                    json!({"id":"unrelated","channel_id":"other","user_id":"reader"}),
                ),
                Exchange::new(
                    "POST",
                    "posts",
                    json!({"id":"delivered","channel_id":"room","user_id":"reader","message":"review"}),
                ),
            ],
            |s| {
                let mut post =
                    crate::outgoing("room".into(), s.me.clone(), "review".into(), String::new());
                let pending = post.pending.clone();
                for attempt in 0..3 {
                    let control = Control::default();
                    let id = control.id();
                    if attempt == 0 {
                        assert!(control.cancel());
                    }
                    let Event::Transfer(transfer::Update::Sent(ticket, row, result)) =
                        s.execute(crate::Command::Send(post, control))?
                    else {
                        return Err("Missing send event".into());
                    };
                    assert_eq!(ticket, id);
                    assert_eq!(result.is_err(), attempt < 2);
                    assert_eq!(row.failed, attempt < 2);
                    assert_eq!(row.pending, pending);
                    assert_eq!(row.body, "review");
                    post = *row;
                }
                assert_eq!(post.id, "delivered");
                Ok(())
            },
        )
    }

    #[test]
    fn preview_limits() -> Result<()> {
        for bytes in [vec![0; 1_048_577], vec![0], vec![255, 216, 255]] {
            assert!(decode_preview(String::new(), bytes).is_err());
        }
        for width in [4, 8193] {
            for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
                let mut out = std::io::Cursor::new(Vec::new());
                image::DynamicImage::new_rgb8(width, 2)
                    .write_to(&mut out, format)
                    .map_err(|_| FILE_ERROR)?;
                assert_eq!(
                    decode_preview(String::new(), out.into_inner()).is_ok(),
                    width == 4
                );
            }
        }
        Ok(())
    }
    #[test]
    fn account_limits() {
        let a = json!({"MaxFileSize":"64"});
        let b = json!({"MaxFileSize":4_294_967_296_u64,"EnableFileAttachments":false});
        assert!(validate_upload(&a, 65).is_err());
        assert!(validate_upload(&b, 1).is_err());
        assert!(validate_upload(&a, 64).is_ok());
        assert!(validate_upload(&json!({"MaxFileSize":"4294967296"}), 4_294_967_296).is_ok());
    }
    #[test]
    fn sanitize() {
        assert_eq!(safe_name("../../topic.txt"), "topic.txt");
        assert_eq!(safe_name("C:\\folder\\file.txt"), "file.txt");
        for invalid in ["..", "  .  ", "a\0b", "fake\u{202e}gpj.exe"] {
            assert_eq!(safe_name(invalid), "attachment");
        }
        for reserved in ["CON.txt", "prn.txt", "cOm2.log", "LPT1", "LPT³", "CONOUT$"] {
            assert_eq!(safe_name(reserved), format!("_{reserved}"));
        }
        assert_eq!(safe_name("a:b?c*.txt"), "a_b_c_.txt");
        assert_eq!(safe_name("hidden:stream"), "hidden_stream");
        assert_eq!(safe_name("image.png"), "image.png");
    }
    pub fn round_trip(s: &Session, channel: &str) -> Result<()> {
        use crate::{Revision, RevisionResult};
        let dir = tempfile::tempdir().map_err(|_| FILE_ERROR)?;
        let path = dir.path().join("message.txt");
        let mut outgoing = crate::outgoing(
            channel.to_owned(),
            s.me.clone(),
            String::new(),
            String::new(),
        );
        outgoing.files.push(Attachment::local(path.clone()));
        assert!(s.send(&mut outgoing).is_err());
        std::fs::write(&path, "Test text").map_err(|_| FILE_ERROR)?;
        s.send(&mut outgoing)?;
        let file = &outgoing.files[0];
        let v = response(s.get(&format!("posts/{}", outgoing.id)))?;
        assert_eq!(Post::parse(&v).files[0].id, file.id);
        let mut feed = crate::collections::Feed::default();
        let crate::Command::Collection(query) = feed.open(crate::Collection::Files(
            String::new(),
            format!("in:{channel}"),
            crate::file_search::Kind::Documents,
        )) else {
            return Err("Expected file search");
        };
        let batch = s.collection(&query)?;
        feed.apply(&query, Ok(batch));
        assert!(feed.files.iter().any(|hit| hit.file.id == file.id
            && hit.post == outgoing.id
            && hit.channel == channel
            && hit.size == 9));
        assert!(s.download(&file.id, &path, &Control::default()).is_err());
        let dest = dir.path().join("copy.txt");
        s.download(&file.id, &dest, &Control::default())?;
        assert_eq!(std::fs::read(&dest).map_err(|_| FILE_ERROR)?, b"Test text");
        assert!(
            matches!(s.preview(file.id.clone())?,Event::Preview(_,Preview::Text(t)) if t=="Test text")
        );
        assert_eq!(s.document(&file.id, &Control::default())?, b"Test text");
        let edit = |p: &crate::Post, body: &str, keep: &[Attachment]| match s
            .revise(&Revision::new(p, body, keep))?
        {
            RevisionResult::Saved(row) => Ok(row),
            _ => Err("Unexpected conflict"),
        };
        let with_text = edit(&Post::parse(&v), "Test caption", &outgoing.files)?;
        let cleared = edit(&with_text, "", &with_text.files)?;
        assert_eq!(cleared.files[0].id, file.id);
        assert_eq!(cleared.body, "");
        let detached = edit(&cleared, "Text only", &[])?;
        assert!(detached.files.is_empty());
        let delete = Revision::new(&detached, "", &[]).confirm_delete();
        assert!(matches!(s.revise(&delete)?, RevisionResult::Deleted(_)));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(5, 2)
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|_| FILE_ERROR)?;
        let bytes = out.into_inner();
        let mut post = crate::outgoing(
            channel.to_owned(),
            s.me.clone(),
            String::new(),
            String::new(),
        );
        post.files = s.prepare_selection(Selection::Image(bytes.clone()))?;
        let encrypted = s
            .capture_dir()?
            .join(post.files[0].capture_id().ok_or(FILE_ERROR)?);
        s.send(&mut post)?;
        assert!(post.files[0].capture_id().is_none());
        assert!(post.files[0].image());
        let file = post.files[0].id.clone();
        let Event::Image(_, Ok(rendered)) =
            s.execute(crate::Command::Image(crate::media::Job {
                id: file,
                ticket: 1,
                thumbnail: false,
            }))?
        else {
            return Err("Missing image");
        };
        assert_eq!((rendered.width, rendered.height), (5, 2));
        assert!(!rendered.preview);
        let target = dir.path().join("capture.png");
        s.download(&post.files[0].id, &target, &Control::default())?;
        assert_eq!(std::fs::read(target).map_err(|_| FILE_ERROR)?, bytes);
        std::fs::remove_file(encrypted).map_err(|_| FILE_ERROR)?;
        voice_round_trip(s, channel)
    }

    fn voice_round_trip(s: &Session, channel: &str) -> Result<()> {
        use std::io::Write;
        let mut file = tempfile::tempfile().map_err(|_| FILE_ERROR)?;
        let bytes = vec![42u8; 144_044];
        file.write_all(&bytes).map_err(|_| FILE_ERROR)?;
        let clip = crate::voice::Recording {
            file,
            duration: Duration::from_secs(2),
        };
        let id = transfer::Id::new_v4();
        let Event::Voice(ticket, Ok(attachment)) =
            s.execute(crate::Command::PrepareVoice(id, clip))?
        else {
            return Err("Missing recording");
        };
        assert_eq!(id, ticket);
        let encrypted = s
            .capture_dir()?
            .join(attachment.capture_id().ok_or(FILE_ERROR)?);
        let mut p = crate::outgoing(channel.into(), s.me.clone(), String::new(), String::new());
        p.files.push(attachment);
        s.send(&mut p)?;
        assert_eq!(p.files[0].playable(), Some(crate::media::Kind::Audio));
        let mut copy = s.playback(&p.files[0].id, &Control::default())?;
        let mut result = Vec::new();
        copy.read_to_end(&mut result).map_err(|_| FILE_ERROR)?;
        assert_eq!(bytes, result);
        std::fs::remove_file(encrypted).map_err(|_| FILE_ERROR)?;
        Ok(())
    }
}
