use crate::{Event, Post, Result, Session, field, response};
use reqwest::{Method, blocking::multipart};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    local: Option<PathBuf>,
}

fn safe_name(raw: &str) -> String {
    let name = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim_matches([' ', '.']);
    if name.is_empty() || name.contains([':', '\0']) || name.chars().any(char::is_control) {
        "attachment".into()
    } else {
        name.into()
    }
}
impl Attachment {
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
            local: Some(path),
        }
    }
    pub(super) fn from_result(info: &Value) -> Option<Self> {
        let id = info["id"].as_str()?;
        if id.is_empty() || id.len() > 128 || !id.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        Some(Self {
            id: id.into(),
            name: safe_name(info["name"].as_str()?),
            local: None,
        })
    }
    pub(super) fn parse(post: &Value) -> Vec<Self> {
        post["file_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric()))
            .map(|id| {
                let name = post["metadata"]["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|f| f["id"] == id)
                    .map_or_else(|| "attachment".into(), |f| safe_name(&field(f, "name")));
                Self {
                    id: id.into(),
                    name,
                    local: None,
                }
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
fn validate_upload(config: &Value, size: u64) -> Result<()> {
    let enabled = &config["EnableFileAttachments"];
    if enabled == false || enabled == "false" {
        return Err("File attachments disabled by this server");
    }
    let limit = &config["MaxFileSize"];
    if let Some(max) = limit.as_u64().or_else(|| limit.as_str()?.parse().ok())
        && max > 0
        && size > max
    {
        return Err("File exceeds this server’s size limit");
    }
    Ok(())
}
impl Session {
    fn upload(&self, channel: &str, file: &mut Attachment) -> Result<()> {
        let Some(path) = &file.local else {
            return Ok(());
        };

        let form = multipart::Form::new()
            .text("channel_id", channel.to_owned())
            .file("files", path)
            .map_err(|_| FILE_ERROR)?;
        let data = response(
            self.request(Method::POST, "files")
                .timeout(Duration::from_secs(300))
                .multipart(form),
        )?;
        let id = field(&data["file_infos"][0], "id");
        if id.is_empty() {
            return Err(FILE_ERROR);
        }
        file.id = id;
        file.local = None;
        Ok(())
    }
    pub(super) fn prepare_files(&self, channel: &str, files: &mut [Attachment]) -> Result<()> {
        if files.len() > 10 {
            return Err("A message can have up to 10 attachments");
        }
        if files.iter().any(|f| f.local.is_some()) {
            let config = response(self.get("config/client?format=old"))?;
            for path in files.iter().filter_map(|f| f.local.as_ref()) {
                let info = path.metadata().map_err(|_| FILE_ERROR)?;
                if !info.is_file() {
                    return Err(FILE_ERROR);
                }
                validate_upload(&config, info.len())?;
            }
        }
        for file in files {
            self.upload(channel, file)?;
        }
        Ok(())
    }
    pub(super) fn send(&self, p: &mut Post) -> Result<()> {
        if let Some(msg) = p.priority.problem(&self.config, &p.root, &p.body) {
            return Err(msg);
        }
        let wire = p.wire(&p.body);
        if !self.config.fits(&wire) {
            return Err("Message exceeds the server limit");
        }
        self.prepare_files(&p.channel, &mut p.files)?;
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
        let v = response(self.request(Method::POST, "posts").json(&body))?;
        let mut confirmed = Post::parse(&v);
        if confirmed.id.is_empty() {
            return Err("Missing server confirmation");
        }
        confirmed.pending.clone_from(&p.pending);
        if confirmed.files.len() == p.files.len() {
            confirmed.files = std::mem::take(&mut p.files);
        }
        *p = confirmed;
        Ok(())
    }
    pub(super) fn download(&self, id: &str, path: &Path) -> Result<Event> {
        let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or(FILE_ERROR)?)
            .map_err(|_| FILE_ERROR)?;
        let mut data = self
            .get(&format!("files/{id}"))
            .timeout(Duration::from_secs(300))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|_| FILE_ERROR)?;
        data.copy_to(temp.as_file_mut()).map_err(|_| FILE_ERROR)?;
        temp.as_file().sync_all().map_err(|_| FILE_ERROR)?;
        temp.persist_noclobber(path)
            .map_err(|_| "Cannot save here. Choose a new filename.")?;
        Ok(Event::Notice("File saved"))
    }
    pub(super) fn preview(&self, id: String) -> Result<Event> {
        let path = format!("files/{id}");
        let data = self
            .get(&format!("{path}/preview"))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .or_else(|_| {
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
        for invalid in ["..", "hidden:stream", "a\0b"] {
            assert_eq!(safe_name(invalid), "attachment");
        }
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
        assert!(s.download(&file.id, &path).is_err());
        let dest = dir.path().join("copy.txt");
        s.download(&file.id, &dest)?;
        assert_eq!(std::fs::read(&dest).map_err(|_| FILE_ERROR)?, b"Test text");
        assert!(
            matches!(s.preview(file.id.clone())?,Event::Preview(_,Preview::Text(t)) if t=="Test text")
        );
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
        Ok(())
    }
}
