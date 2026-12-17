//! Validate an entire native selection before attaching anything. Opening files,
//! decoding clipboard images and encrypting captures run on the account worker.
use super::{Attachment, staged};
use crate::{Feature, Result, Session, storage};
use image::{ImageFormat, ImageReader};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

pub enum Selection {
    Paths(Vec<PathBuf>),
    Image(Vec<u8>),
    Text(String),
}
impl Selection {
    pub const LIMIT: usize = 10;
    pub const TOO_MANY: &str = "A message can have up to 10 attachments";
    pub const DISABLED: &str = "File attachments disabled by this server";
    pub const LARGE: &str = "File exceeds this server’s size limit";
    #[must_use]
    pub const fn count(&self) -> usize {
        match self {
            Self::Paths(paths) => paths.len(),
            Self::Image(_) | Self::Text(_) => 1,
        }
    }
}

const INVALID: &str = "The clipboard does not contain a supported image";
const UNAVAILABLE: &str = "The selected file is missing or unreadable";

pub(super) fn open(path: &Path) -> Result<(fs::File, u64)> {
    if !path.symlink_metadata().map_err(|_| UNAVAILABLE)?.is_file() {
        return Err("Choose regular files only. Folders and links cannot be attached.");
    }
    let file = fs::File::open(path).map_err(|_| UNAVAILABLE)?;
    let info = file.metadata().map_err(|_| UNAVAILABLE)?;
    if !info.is_file() {
        return Err(UNAVAILABLE);
    }
    if info.len() == 0 {
        return Err("Empty files cannot be attached");
    }
    Ok((file, info.len()))
}

fn normalized(bytes: Vec<u8>) -> Result<(&'static str, Vec<u8>)> {
    if bytes.len() > staged::MAX_BYTES {
        return Err("Clipboard image must be at most 32 MiB");
    }
    let format = image::guess_format(&bytes).map_err(|_| INVALID)?;
    let ext = match format {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Png | ImageFormat::Bmp => "png",
        ImageFormat::WebP => "webp",
        ImageFormat::Gif => "gif",
        _ => return Err(INVALID),
    };
    let (width, height) = ImageReader::with_format(Cursor::new(&bytes), format)
        .into_dimensions()
        .map_err(|_| INVALID)?;
    if width.min(height) == 0
        || width.max(height) > 16384
        || width.saturating_mul(height) > 32_000_000
    {
        return Err("Clipboard image dimensions are too large");
    }
    // GPUI supplies Windows DIB data with a BMP header. Store a portable PNG.
    if format == ImageFormat::Bmp {
        let mut output = Cursor::new(Vec::new());
        image::load_from_memory_with_format(&bytes, format)
            .map_err(|_| INVALID)?
            .write_to(&mut output, ImageFormat::Png)
            .map_err(|_| INVALID)?;
        return Ok((ext, output.into_inner()));
    }
    Ok((ext, bytes))
}

impl Attachment {
    pub(crate) fn capture(dir: &Path, bytes: Vec<u8>, max: u64) -> Result<Self> {
        let (ext, encoded) = normalized(bytes)?;
        Self::captured(dir, &encoded, max, Some(ext))
    }
    fn captured(dir: &Path, encoded: &[u8], max: u64, extension: Option<&str>) -> Result<Self> {
        if encoded.len() as u64 > max {
            return Err(Selection::LARGE);
        }
        let capture = staged::Blob::write(dir, encoded)?;
        Ok(Self {
            id: String::new(),
            name: extension.map_or_else(
                || "pasted-text.txt".to_owned(),
                |ext| format!("clipboard-{}.{ext}", &capture.id[..8]),
            ),
            image_size: None,
            local: None,
            capture: Some(capture),
        })
    }
}

impl Session {
    pub(super) fn capture_dir(&self) -> Result<PathBuf> {
        let account = storage::account(&self.base, &self.me);
        Ok(storage::account_path(&account)?.with_extension("files"))
    }
    pub(crate) fn voice_attachment(
        &self,
        recording: crate::voice::Recording,
    ) -> Result<Attachment> {
        let size = recording
            .file
            .metadata()
            .map_err(|_| crate::voice::FAILED)?
            .len();
        crate::voice::validate(size, recording.duration, self.config.max_file_size)?;
        let capture = staged::Blob::recording(&self.capture_dir()?, recording.file, size)?;
        Ok(Attachment {
            id: String::new(),
            name: format!(
                "voice-{}-{}ms.wav",
                &capture.id[..12],
                recording.duration.as_millis()
            ),
            image_size: None,
            local: None,
            capture: Some(capture),
        })
    }
    pub(crate) fn prepare_selection(&self, choice: Selection) -> Result<Vec<Attachment>> {
        if !self.config.enabled(Feature::Uploads) {
            return Err(Selection::DISABLED);
        }
        if choice.count() > Selection::LIMIT {
            return Err(Selection::TOO_MANY);
        }
        let max = self.config.max_file_size;
        match choice {
            Selection::Paths(paths) => paths
                .into_iter()
                .map(|path| {
                    let (_, size) = open(&path)?;
                    if size > max {
                        return Err(Selection::LARGE);
                    }
                    Ok(Attachment::local(path))
                })
                .collect(),
            Selection::Text(text) => Ok(vec![Attachment::captured(
                &self.capture_dir()?,
                text.as_bytes(),
                max,
                None,
            )?]),
            Selection::Image(bytes) => {
                Ok(vec![Attachment::capture(&self.capture_dir()?, bytes, max)?])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Capabilities, Command, Event,
        fixture::{self, Test},
    };
    use serde_json::json;

    #[test]
    fn preflight_checks_the_entire_selection_without_network_activity() -> Test {
        fixture::run(vec![], |s| {
            let dir = tempfile::tempdir()?;
            let a = dir.path().join("alpha.txt");
            let b = dir.path().join("beta.txt");
            fs::write(&a, "small")?;
            let select = || Selection::Paths(vec![a.clone(), b.clone()]);
            assert!(s.prepare_selection(select()).is_err());
            assert!(open(dir.path()).is_err());
            fs::write(&b, "")?;
            assert!(s.prepare_selection(select()).is_err());
            fs::write(&b, "larger")?;
            assert!(
                s.prepare_selection(Selection::Paths(vec![a.clone(); 11]))
                    .is_err()
            );
            s.config = Capabilities::parse(&json!({"MaxFileSize":"5"}), "");
            assert!(matches!(
                s.prepare_selection(select()),
                Err(Selection::LARGE)
            ));
            s.config = Capabilities::parse(&json!({"EnableFileAttachments":"false"}), "");
            assert!(matches!(
                s.prepare_selection(select()),
                Err(Selection::DISABLED)
            ));
            s.config = Capabilities::parse(&json!({"MaxFileSize":6}), "");
            let Event::Prepared(slot, 2, Ok(items)) =
                s.execute(Command::PrepareAttachments("room:thread".into(), select()))?
            else {
                return Err("Selection failed".into());
            };
            assert_eq!(slot, "room:thread");
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].name, "alpha.txt");
            assert_eq!(items[1].id, "");
            #[cfg(unix)]
            {
                let link = dir.path().join("link");
                std::os::unix::fs::symlink(&a, &link)?;
                assert!(open(&link).is_err());
            }
            Ok(())
        })
    }
    #[test]
    fn clipboard_formats_and_limits() -> Test {
        let dir = tempfile::tempdir()?;
        assert!(Attachment::captured(dir.path(), "é".repeat(33).as_bytes(), 64, None).is_err());
        let file = Attachment::captured(dir.path(), "é".repeat(32).as_bytes(), 64, None)?;
        assert_eq!(file.name, "pasted-text.txt");
        assert_eq!(
            file.capture.ok_or(INVALID)?.read(dir.path())?,
            "é".repeat(32).as_bytes()
        );
        assert!(normalized(vec![1, 2, 3]).is_err());
        assert!(normalized(vec![0; staged::MAX_BYTES + 1]).is_err());
        for format in [
            ImageFormat::Bmp,
            ImageFormat::Jpeg,
            ImageFormat::Png,
            ImageFormat::Gif,
            ImageFormat::WebP,
        ] {
            let mut out = Cursor::new(Vec::new());
            image::DynamicImage::new_rgb8(7, 3).write_to(&mut out, format)?;
            let bytes = out.into_inner();
            assert!(Attachment::capture(dir.path(), bytes.clone(), 4).is_err());
            let file = Attachment::capture(dir.path(), bytes.clone(), u64::MAX)?;
            assert!(file.name.starts_with("clipboard-"));
            let encoded = file.capture.ok_or(INVALID)?.read(dir.path())?;
            if format == ImageFormat::Bmp {
                assert_eq!(
                    Path::new(&file.name).extension().and_then(|v| v.to_str()),
                    Some("png")
                );
                assert_eq!(image::guess_format(&encoded)?, ImageFormat::Png);
            } else {
                assert_eq!(encoded, bytes);
            }
        }
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(16385, 1).write_to(&mut out, ImageFormat::Png)?;
        assert!(normalized(out.into_inner()).is_err());
        Ok(())
    }
}
