//! Fetch images through the account connection. The renderer never receives
//! an authenticated URL. Validate dimensions before allocating any pixel buffers.
pub mod giphy;
pub mod inline;
mod playback;
use crate::{Attachment, Result, Session, quote::safe_id};
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, metadata::Orientation,
};
pub use playback::{Kind, elapsed};
use std::io::{Cursor, Read};

const MAX: u64 = 16 * 1024 * 1024;
const INVALID: &str = "Unsupported or damaged image";
const LARGE: &str = "Image too large for full resolution";
const DENIED: &str = "This image is unavailable";

pub struct Job {
    pub id: String,
    /// Maximum physical pixels for a chat tile. Only an explicit viewer
    /// request (None) can fetch the original attachment.
    pub preview_bounds: Option<(u16, u16)>,
    pub ticket: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Jpeg,
    Png,
    Gif,
    Webp,
}
pub struct Raster {
    pub width: u16,
    pub height: u16,
    pub format: Format,
    pub bytes: Vec<u8>,
    pub preview: bool,
}

impl Attachment {
    #[must_use]
    pub fn image(&self) -> bool {
        safe_id(&self.id)
            && self.name.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "jfif"
                )
            })
    }
}

fn bounded(mut input: impl Read, max: u64) -> Result<Vec<u8>> {
    let mut buffer = Vec::new();
    input
        .by_ref()
        .take(max + 1)
        .read_to_end(&mut buffer)
        .map_err(|_| DENIED)?;
    if buffer.len() as u64 > max {
        return Err(LARGE);
    }
    Ok(buffer)
}

fn animated<'a>(decoder: impl AnimationDecoder<'a>) -> Result<bool> {
    frames(decoder, 16_777_216)
}

fn frames<'a>(decoder: impl AnimationDecoder<'a>, mut budget: usize) -> Result<bool> {
    let mut multiple = false;
    for (i, frame) in decoder.into_frames().enumerate() {
        let frame = frame.map_err(|_| INVALID)?;
        let pixels = frame.buffer().len() / 4;
        if i >= 180 || pixels > budget {
            return Err(LARGE);
        }
        budget -= pixels;
        multiple = i != 0;
    }
    Ok(multiple)
}

fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>> {
    if bytes.len() as u64 > MAX {
        return Err(LARGE);
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| INVALID)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_288);
    limits.max_image_height = Some(12_288);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader)
}

fn inspect(bytes: &[u8]) -> Result<(u16, u16, ImageFormat)> {
    let r = reader(bytes)?;
    let format = r.format().ok_or(INVALID)?;
    if !matches!(
        format,
        ImageFormat::Jpeg
            | ImageFormat::Png
            | ImageFormat::Gif
            | ImageFormat::WebP
            | ImageFormat::Bmp
            | ImageFormat::Tiff
    ) {
        return Err(INVALID);
    }
    let mut decoder = r.into_decoder().map_err(|_| INVALID)?;
    let (mut width, mut height) = decoder.dimensions();
    if width.min(height) == 0
        || width.saturating_mul(height) > 16_777_216
        || decoder.total_bytes() > 96 * 1024 * 1024
    {
        return Err(LARGE);
    }
    if matches!(
        decoder.orientation().map_err(|_| INVALID)?,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    ) {
        std::mem::swap(&mut width, &mut height);
    }
    Ok((
        u16::try_from(width).map_err(|_| LARGE)?,
        u16::try_from(height).map_err(|_| LARGE)?,
        format,
    ))
}

fn pixels(bytes: &[u8]) -> Result<DynamicImage> {
    let mut decoder = reader(bytes)?.into_decoder().map_err(|_| INVALID)?;
    let orientation = decoder.orientation().map_err(|_| INVALID)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| INVALID)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn png(image: &DynamicImage) -> Result<Raster> {
    let mut bytes = vec![];
    image
        .write_with_encoder(image::codecs::png::PngEncoder::new_with_quality(
            &mut bytes,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        ))
        .map_err(|_| INVALID)?;
    Ok(Raster {
        width: u16::try_from(image.width()).map_err(|_| LARGE)?,
        height: u16::try_from(image.height()).map_err(|_| LARGE)?,
        format: Format::Png,
        bytes,
        preview: false,
    })
}

/// Produce a portable static image for the system clipboard or a rotated view.
/// The original attachment and downloads always keep their source orientation.
///
/// # Errors
/// Returns an error when the image is unsupported, damaged or exceeds the decode limits.
pub fn transformed(bytes: &[u8], turns: u8) -> Result<Raster> {
    png(&rotated(bytes, turns)?)
}
/// Return the current view at its original resolution as straight RGBA pixels.
///
/// # Errors
/// Invalid or oversized images are rejected before conversion.
pub fn rgba(bytes: &[u8], turns: u8) -> Result<(u16, u16, Vec<u8>)> {
    let image = rotated(bytes, turns)?;
    Ok((
        u16::try_from(image.width()).map_err(|_| LARGE)?,
        u16::try_from(image.height()).map_err(|_| LARGE)?,
        image.into_rgba8().into_raw(),
    ))
}

fn rotated(bytes: &[u8], turns: u8) -> Result<DynamicImage> {
    inspect(bytes)?;
    let mut image = pixels(bytes)?;
    image.apply_orientation(match turns % 4 {
        1 => Orientation::Rotate90,
        2 => Orientation::Rotate180,
        3 => Orientation::Rotate270,
        _ => Orientation::NoTransforms,
    });
    Ok(image)
}

/// Crop first so extreme aspect ratios cannot amplify intermediate buffers.
pub(crate) fn team_icon(input: impl Read, limit: u64) -> Result<Raster> {
    let bytes = bounded(input, limit)?;
    let (w, h, kind) = inspect(&bytes)?;
    if !matches!(
        kind,
        ImageFormat::Bmp | ImageFormat::Png | ImageFormat::Jpeg
    ) {
        return Err("Choose a PNG, JPG or BMP image.");
    }
    let side = u32::from(w.min(h));
    let image = pixels(&bytes)?.crop_imm(
        (u32::from(w) - side) / 2,
        (u32::from(h) - side) / 2,
        side,
        side,
    );
    png(&image.resize_exact(128, 128, image::imageops::FilterType::Lanczos3))
}

/// Only small square PNGs are valid for authenticator enrollment. Re-encode
/// them to avoid passing arbitrary metadata or extra frames into the UI.
pub(crate) fn enrollment_qr(bytes: &[u8]) -> Result<Raster> {
    let (width, height, format) = inspect(bytes)?;
    if format != ImageFormat::Png || width != height || !(64..=1024).contains(&width) {
        return Err(INVALID);
    }
    png(&pixels(bytes)?)
}

// Full GIFs are retained only within the smaller inline animation budget.
// Larger or single-frame files keep a bounded still thumbnail.
fn inline_raster(bytes: Vec<u8>, budget: usize) -> Result<Raster> {
    if matches!(image::guess_format(&bytes), Ok(ImageFormat::Gif)) {
        let (width, height, _) = inspect(&bytes)?;
        if usize::from(width) * usize::from(height) <= budget
            && frames(
                image::codecs::gif::GifDecoder::new(Cursor::new(&bytes)).map_err(|_| INVALID)?,
                budget,
            )
            .unwrap_or_default()
        {
            return Ok(Raster {
                format: Format::Gif,
                width,
                height,
                bytes,
                preview: false,
            });
        }
    }
    // Markdown and card images are displayed at up to 448 × 288 logical
    // pixels. Preserve enough detail for a 2× display.
    decode(bytes, Some((896, 576)))
}

fn decode(bytes: Vec<u8>, preview_bounds: Option<(u16, u16)>) -> Result<Raster> {
    let (width, height, format) = inspect(&bytes)?;
    if let Some((w, h)) = preview_bounds {
        let mut image = pixels(&bytes)?;
        // Filter once on the image worker. The box filter used by thumbnail()
        // loses thin strokes, particularly in screenshots and diagrams.
        let w = w.clamp(1, 1584);
        let h = h.clamp(1, 660);
        if width > w || height > h {
            image = image.resize(
                u32::from(w),
                u32::from(h),
                image::imageops::FilterType::Lanczos3,
            );
        }
        return png(&image);
    }
    let kind = match format {
        ImageFormat::Jpeg => Format::Jpeg,
        ImageFormat::Png => Format::Png,
        ImageFormat::WebP => {
            let decoder =
                image::codecs::webp::WebPDecoder::new(Cursor::new(&bytes)).map_err(|_| INVALID)?;
            if decoder.has_animation() {
                animated(decoder)?;
            }
            Format::Webp
        }
        ImageFormat::Gif => {
            animated(
                image::codecs::gif::GifDecoder::new(Cursor::new(&bytes)).map_err(|_| INVALID)?,
            )?;
            Format::Gif
        }
        _ => return png(&pixels(&bytes)?),
    };
    Ok(Raster {
        width,
        height,
        format: kind,
        bytes,
        preview: false,
    })
}

impl Session {
    pub(super) fn image_event(&self, job: Job) -> crate::Event {
        let result = self.image(&job);
        crate::Event::Image(job, result)
    }
    pub(super) fn inline_event(&self, job: inline::Load) -> crate::Event {
        let result = self.inline(&job);
        crate::Event::Inline(job, result)
    }
    fn raster(&self, path: &str, bounds: Option<(u16, u16)>) -> Result<Raster> {
        let reply = self.get(path).asset().map_err(|_| "Cannot load image")?;
        if !reply.status().is_success() {
            return Err(if reply.status() == reqwest::StatusCode::NOT_FOUND {
                INVALID
            } else {
                DENIED
            });
        }
        let max = if bounds.is_some() { MAX / 4 } else { MAX };
        if reply.content_length().is_some_and(|n| n > max) {
            return Err(LARGE);
        }
        decode(bounded(reply, max)?, bounds)
    }
    pub(super) fn image(&self, job: &Job) -> Result<Raster> {
        if !safe_id(&job.id) {
            return Err(DENIED);
        }
        let original = format!("files/{}", job.id);
        let preview = format!("{original}/preview");
        // A Mattermost thumbnail is usually just 120 px wide. Prefer the
        // server preview for chat, with a small fallback for older servers.
        // Do not request another representation after an access denial.
        let (source, fallback) = if job.preview_bounds.is_some() {
            (preview, format!("{original}/thumbnail"))
        } else {
            (original, preview)
        };
        match self.raster(&source, job.preview_bounds) {
            Err(error @ (LARGE | INVALID)) => {
                let mut view = self
                    .raster(&fallback, job.preview_bounds)
                    .map_err(|reason| if reason == DENIED { DENIED } else { error })?;
                view.preview = true;
                Ok(view)
            }
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{self, Exchange};
    use serde_json::json;

    #[test]
    fn protected_and_deleted_files_never_become_thumbnails() {
        let mut post = json!({"file_ids":["a","b","c","d","e","f","g"],
        "metadata":{"files":[
            {"id":"a","name":"wave.WeBp","width":3,"height":2},
            {"id":"b","name":"b.jpg","restricted":true},
            {"id":"c","name":"c.png","redacted":true},
            {"id":"d","name":"d.jpg","delete_at":1},
            {"id":"e","name":"report.pdf","width":0,"height":2},
            {"id":"f","name":"file.tiff","width":98243,"height":2}
        ]}});
        let items = Attachment::parse(&post);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].image_size, Some((3, 2)));
        assert_eq!(items[2].image_size, None);
        assert_eq!(
            items.iter().map(Attachment::image).collect::<Vec<_>>(),
            [true, false, true, false]
        );
        post["restricted"] = json!(true);
        assert!(Attachment::parse(&post).is_empty());
    }
    #[test]
    fn thumbnails_normalization_and_clockwise_rotation() -> fixture::Test {
        let source = DynamicImage::new_rgb8(600, 180);
        for (format, expected) in [
            (ImageFormat::Png, Format::Png),
            (ImageFormat::Jpeg, Format::Jpeg),
            (ImageFormat::WebP, Format::Webp),
            (ImageFormat::Gif, Format::Gif),
            (ImageFormat::Bmp, Format::Png),
            (ImageFormat::Tiff, Format::Png),
        ] {
            let mut out = Cursor::new(vec![]);
            source.write_to(&mut out, format)?;
            let bytes = out.into_inner();
            let preview = decode(bytes.clone(), Some((448, 288)))?;
            assert_eq!(preview.width, 448);
            assert!(preview.height <= 135);
            let image = decode(bytes, None)?;
            assert_eq!(image.format, expected);
            assert_eq!((image.width, image.height), (600, 180));
            let (w, h, colors) = rgba(&image.bytes, 1)?;
            assert_eq!((w, h, colors.len()), (180, 600, 432_000));
            for turn in 0..4 {
                let rotated = transformed(&image.bytes, turn)?;
                assert_eq!(rotated.format, Format::Png);
                assert_eq!(
                    (rotated.width, rotated.height),
                    if turn % 2 == 0 {
                        (600, 180)
                    } else {
                        (180, 600)
                    }
                );
            }
        }
        Ok(())
    }
    #[test]
    fn chat_preserves_display_pixels_and_does_not_enlarge_small_uploads() -> fixture::Test {
        let bytes = png(&DynamicImage::new_rgb8(960, 540))?.bytes;
        for (bounds, expected) in [
            ((528, 220), (391, 220)),
            ((1056, 440), (782, 440)),
            ((1584, 660), (960, 540)),
        ] {
            let tile = decode(bytes.clone(), Some(bounds))?;
            assert_eq!((tile.width, tile.height), expected);
            assert_eq!(
                inspect(&tile.bytes)?,
                (tile.width, tile.height, ImageFormat::Png)
            );
        }
        let icon = png(&DynamicImage::new_rgb8(48, 36))?.bytes;
        let tiny = decode(icon, Some((528, 220)))?;
        assert_eq!((tiny.width, tiny.height), (48, 36));
        let card = inline_raster(bytes, 2_097_152)?;
        assert_eq!((card.width, card.height), (896, 504));
        Ok(())
    }

    #[test]
    fn cap_oversized_downloads_frames_and_animations() -> fixture::Test {
        assert!(bounded(&b"bad"[..], 2).is_err());
        assert_eq!(bounded(&b"abc"[..], 3)?, b"abc");
        assert!(transformed(&[], 0).is_err());
        assert!(decode(vec![0; 16_777_217], None).is_err());
        assert!(decode(b"GIF89a".to_vec(), None).is_err());
        let mut bytes = vec![];
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for _ in 0..181 {
                encoder.encode_frame(image::Frame::new(image::RgbaImage::new(1, 1)))?;
            }
        }
        assert!(matches!(decode(bytes, None), Err(LARGE)));
        Ok(())
    }
    #[test]
    fn no_original_after_denial_or_missing_preview() -> fixture::Test {
        fixture::run(
            vec![
                Exchange::new("GET", "files/denied/preview", json!({})).status(403),
                Exchange::new("GET", "files/gone/preview", json!({})).status(404),
                Exchange::new("GET", "files/gone/thumbnail", json!({})).status(404),
                Exchange::new("GET", "files/blocked/preview", json!({})).status(404),
                Exchange::new("GET", "files/blocked/thumbnail", json!({})).status(403),
            ],
            |s| {
                let load = |id: &str| {
                    s.image(&Job {
                        id: id.into(),
                        ticket: 1,
                        preview_bounds: Some((528, 220)),
                    })
                };
                assert!(matches!(load("../other"), Err(DENIED)));
                assert!(matches!(load("denied"), Err(DENIED)));
                assert!(matches!(load("gone"), Err(INVALID)));
                assert!(matches!(load("blocked"), Err(DENIED)));
                Ok(())
            },
        )
    }
}
