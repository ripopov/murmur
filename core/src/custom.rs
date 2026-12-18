//! Authenticated custom emoji. Catalog metadata and decoded pictures travel
//! separately. The client never passes a session token to a Markdown renderer.
use crate::{Feature, Result, Session, emoji, field, response};
use image::{AnimationDecoder, ImageFormat, ImageReader};
use reqwest::{Method, multipart};
use serde_json::{Value, json};
use std::{
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 512 * 1024;
const INVALID: &str = "Expected a PNG, JPEG, GIF or WebP under 512 KiB";
pub const PAGE: usize = 100;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Custom {
    pub id: String,
    pub name: String,
    pub creator: String,
}
pub enum Picture {
    Png(Vec<u8>),
    Gif(Vec<u8>),
    Webp(Vec<u8>),
}
pub enum Request {
    Page(u32),
    Find(String),
    Load(String),
    Create(String, PathBuf),
    Remove(Custom),
}
pub enum Reply {
    Page(u32, Result<Vec<Custom>>),
    Found(String, Result<Vec<Custom>>),
    Loaded(String, Result<(Custom, Picture)>),
    Created(Result<Custom>),
    Removed(Custom, Result<()>),
    Added,
}
fn valid_id(id: &str) -> bool {
    id.len() == 26 && id.bytes().all(|c| c.is_ascii_alphanumeric())
}
#[must_use]
pub fn allowed(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'_'))
        && emoji::lookup(&name.to_ascii_lowercase()).is_none()
}
impl Custom {
    fn parse(v: &Value) -> Result<Self> {
        let id = field(v, "id");
        let name = field(v, "name");
        if !valid_id(&id) || !allowed(&name) {
            return Err("Invalid emoji");
        }
        Ok(Self {
            id,
            name,
            creator: field(v, "creator_id"),
        })
    }
}
fn list(v: &Value) -> Vec<Custom> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| Custom::parse(row).ok())
        .collect()
}
fn limited(input: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(INVALID);
    }
    Ok(bytes)
}
fn animated<'a>(decoder: impl AnimationDecoder<'a>) -> Result<bool> {
    let mut count = 0;
    let mut budget = 2_097_152_usize;
    for frame in decoder.into_frames() {
        count += 1;
        let f = frame.map_err(|_| INVALID)?;
        let pixels = f.buffer().len() / 4;
        budget = budget.checked_sub(pixels).ok_or("Animation too large")?;
        if count > 120 {
            return Err("Animation too long");
        }
    }
    Ok(count > 1)
}
fn decode(bytes: Vec<u8>) -> Result<Picture> {
    let read = || {
        ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|_| INVALID)
    };
    let r = read()?;
    let format = r.format();
    let (w, h) = r.into_dimensions().map_err(|_| INVALID)?;
    if w.max(h) > 2048 || w.saturating_mul(h) > 2_097_152 {
        return Err("Emoji too large");
    }
    match format {
        Some(ImageFormat::Gif)
            if animated(
                image::codecs::gif::GifDecoder::new(Cursor::new(&bytes)).map_err(|_| INVALID)?,
            )? =>
        {
            return Ok(Picture::Gif(bytes));
        }
        Some(ImageFormat::WebP)
            if animated(
                image::codecs::webp::WebPDecoder::new(Cursor::new(&bytes)).map_err(|_| INVALID)?,
            )? =>
        {
            return Ok(Picture::Webp(bytes));
        }
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP) => {}
        _ => return Err(INVALID),
    }
    let raw = read()?.decode().map_err(|_| INVALID)?;
    let small = if w.max(h) > 80 {
        raw.resize(80, 80, image::imageops::FilterType::Lanczos3)
    } else {
        raw
    };
    let mut buf = Cursor::new(Vec::new());
    small
        .write_to(&mut buf, ImageFormat::Png)
        .map_err(|_| INVALID)?;
    Ok(Picture::Png(buf.into_inner()))
}
impl Session {
    fn catalog(&self, page: u32) -> Result<Vec<Custom>> {
        let rows = response(self.get(&format!("emoji?page={page}&per_page={PAGE}&sort=name")))?;
        Ok(list(&rows))
    }
    fn find_custom(&self, term: &str) -> Result<Vec<Custom>> {
        let rows = response(
            self.request(Method::POST, "emoji/search")
                .json(&json!({"term":emoji::custom_term(term)})),
        )?;
        Ok(list(&rows))
    }
    fn fetch_custom(&self, name: &str) -> Result<(Custom, Picture)> {
        if !self.config.enabled(Feature::CustomEmoji) || !allowed(name) {
            return Err("Custom emoji unavailable");
        }
        let row = Custom::parse(&response(self.get(&format!("emoji/name/{name}")))?)?;
        if row.name != name {
            return Err("Custom emoji changed");
        }
        let data = self
            .get(&format!("emoji/{}/image", row.id))
            .asset()
            .and_then(|reply| reply.error_for_status().map_err(|_| "Request failed"))
            .map_err(|_| "Emoji image unavailable")?;
        Ok((row, decode(limited(data)?)?))
    }
    fn add_custom(&self, name: &str, path: &Path) -> Result<Custom> {
        let name = emoji::custom_term(name);
        if !allowed(&name) {
            return Err("Use a unique name of 1–64 letters, numbers, +, - or _");
        }
        let file = std::fs::File::open(path).map_err(|_| "Cannot read the selected file")?;
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err(INVALID);
        }
        let (extension, bytes) = match decode(limited(file)?)? {
            Picture::Gif(bytes) => ("gif", bytes),
            Picture::Webp(bytes) => ("webp", bytes),
            Picture::Png(bytes) => ("png", bytes),
        };
        let form = multipart::Form::new()
            .text(
                "emoji",
                json!({"name":name,"creator_id":self.me}).to_string(),
            )
            .part(
                "image",
                multipart::Part::bytes(bytes).file_name(format!("{name}.{extension}")),
            );
        Custom::parse(&response(
            self.request(Method::POST, "emoji").multipart(form),
        )?)
    }
    fn remove_custom(&self, id: &str) -> Result<()> {
        if !valid_id(id) {
            return Err("Invalid emoji");
        }
        response(self.request(Method::DELETE, &format!("emoji/{id}")))?;
        Ok(())
    }
    pub(super) fn custom(&self, job: Request) -> Reply {
        match job {
            Request::Page(page) => Reply::Page(page, self.catalog(page)),
            Request::Find(term) => {
                let r = self.find_custom(&term);
                Reply::Found(term, r)
            }
            Request::Load(name) => {
                let r = self.fetch_custom(&name);
                Reply::Loaded(name, r)
            }
            Request::Create(name, path) => Reply::Created(self.add_custom(&name, &path)),
            Request::Remove(row) => {
                let r = self.remove_custom(&row.id);
                Reply::Removed(row, r)
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{Command, Event};
    use image::{Frame, RgbaImage, codecs::gif::GifEncoder};

    fn gif(frames: usize) -> Vec<u8> {
        let mut bytes = vec![];
        {
            let mut gif = GifEncoder::new(&mut bytes);
            for _ in 0..frames {
                assert!(gif.encode_frame(Frame::new(RgbaImage::new(1, 1))).is_ok());
            }
        }
        bytes
    }
    #[test]
    fn only_animate_real_multi_frame_images() -> Result<()> {
        assert!(matches!(decode(gif(1))?, Picture::Png(_)));
        assert!(matches!(decode(gif(2))?, Picture::Gif(_)));
        assert!(decode(gif(121)).is_err());
        assert!(decode(vec![0; 30]).is_err());
        assert!(limited(std::io::repeat(0)).is_err());
        Ok(())
    }
    #[test]
    fn webp_and_decoder_error_paths() -> Result<()> {
        use image::codecs::webp::WebPEncoder;
        let mut bytes = Vec::new();
        WebPEncoder::new_lossless(&mut bytes)
            .encode(&[10, 20, 30, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .map_err(|_| INVALID)?;
        assert!(matches!(decode(bytes)?, Picture::Png(_)));
        let frames = include_bytes!("../tests/assets/blink.webp");
        assert!(matches!(decode(frames.to_vec())?, Picture::Webp(_)));
        assert!(decode(frames[..24].to_vec()).is_err());
        let mut corrupt = png(24, 16)?;
        corrupt.truncate(45);
        assert!(decode(corrupt).is_err());
        Ok(())
    }
    #[test]
    fn unreadable_and_over_budget() {
        struct Broken;
        impl std::io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::PermissionDenied.into())
            }
        }
        assert!(limited(Broken).is_err());
        assert!(limited(&vec![0; 524_288][..]).is_ok());
        let mut buf = vec![];
        {
            let mut gif = GifEncoder::new(&mut buf);
            for _ in 0..3 {
                assert!(
                    gif.encode_frame(Frame::new(RgbaImage::new(1024, 720)))
                        .is_ok()
                );
            }
        }
        assert!(matches!(decode(buf), Err("Animation too large")));
    }
    fn png(w: u32, h: u32) -> Result<Vec<u8>> {
        let mut data = Cursor::new(Vec::new());
        RgbaImage::new(w, h)
            .write_to(&mut data, ImageFormat::Png)
            .map_err(|_| INVALID)?;
        Ok(data.into_inner())
    }
    #[test]
    fn aspect_ratio_and_local_names_only() -> Result<()> {
        for bad in [
            "+1",
            "WAVE",
            "../file",
            "https://example.com",
            "bad name",
            "",
            "file.gif",
            &"a".repeat(65),
        ] {
            assert!(!allowed(bad));
        }
        assert!(allowed("hello_there-qa"));
        assert!(Custom::parse(&json!({"id":"../x","name":"wrong"})).is_err());
        assert!(decode(png(2049, 10)?).is_err());
        let Picture::Png(bytes) = decode(png(200, 100)?)? else {
            return Err(INVALID);
        };
        let out = image::load_from_memory(&bytes).map_err(|_| INVALID)?;
        assert_eq!((out.width(), out.height()), (80, 40));
        Ok(())
    }
    pub fn exercise(s: &Session) -> Result<()> {
        let name = format!("iris-{}", uuid::Uuid::new_v4().simple());
        let path = tempfile::NamedTempFile::new().map_err(|_| INVALID)?;
        std::fs::write(path.path(), png(32, 32)?).map_err(|_| INVALID)?;
        let run = |cmd| match s.execute(Command::Custom(cmd))? {
            Event::Custom(reply) => Ok(reply),
            _ => Err("Wrong result"),
        };
        let request = || Request::Create(name.clone(), path.path().to_owned());
        let Reply::Created(saved) = run(request())? else {
            return Err(INVALID);
        };
        let saved = saved?;
        assert_eq!(saved.name, name);
        assert!(matches!(run(request())?, Reply::Created(Err(_))));
        let Reply::Found(term, rows) = run(Request::Find(name.clone()))? else {
            return Err(INVALID);
        };
        assert_eq!(term, name);
        assert_eq!(rows?, vec![saved.clone()]);
        let Reply::Page(0, rows) = run(Request::Page(0))? else {
            return Err(INVALID);
        };
        assert!(rows?.iter().all(|row| valid_id(&row.id)));
        let Reply::Loaded(_, result) = run(Request::Load(name.clone()))? else {
            return Err(INVALID);
        };
        let (entry, photo) = result?;
        assert_eq!(entry, saved);
        assert!(matches!(photo, Picture::Png(_)));
        assert!(matches!(
            run(Request::Remove(saved))?,
            Reply::Removed(_, Ok(()))
        ));
        assert!(s.fetch_custom(&name).is_err());
        assert!(s.remove_custom("../").is_err());
        assert!(s.fetch_custom("../").is_err());
        assert!(s.add_custom("+1", path.path()).is_err());
        let folder = tempfile::tempdir().map_err(|_| INVALID)?;
        assert!(s.add_custom(&name, folder.path()).is_err());
        let name = format!("blink-{}", uuid::Uuid::new_v4().simple());
        std::fs::write(path.path(), gif(2)).map_err(|_| INVALID)?;
        let animated = s.add_custom(&name, path.path())?;
        assert_eq!(animated.name, name);
        assert_eq!(s.fetch_custom(&name)?.0.id, animated.id);
        s.remove_custom(&animated.id)?;
        let fresh = format!("check-{}", uuid::Uuid::new_v4().simple());
        std::fs::write(path.path(), include_bytes!("../tests/assets/blink.webp"))
            .map_err(|_| INVALID)?;
        // Some installations disable animated WebP. Rejection must leave no object.
        match s.add_custom(&fresh, path.path()) {
            Ok(item) => s.remove_custom(&item.id)?,
            Err(_) => assert!(s.fetch_custom(&fresh).is_err()),
        }
        Ok(())
    }
}
