//! A gallery belongs to one account. Thumbnails are lazy and bounded. The full
//! image is held only while selected, with one active load per account.
mod clipboard;
mod document;
mod grid;
mod origin;
mod view;

use crate::Murmur;
use gpui_kit::{Context, Image, ImageFormat, KeystrokeEvent, Window, prelude::*};
use murmur_core::{
    Attachment, Command, Post,
    media::{self, Format, Job, Raster},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};
use view::Camera;

enum Prepared {
    Rotate(Raster),
    Copy(clipboard::Pixels),
}
struct Entry {
    post: String,
    file: Attachment,
}

struct Picture {
    size: (u16, u16),
    source: Arc<Image>,
    shown: Arc<Image>,
    preview: bool,
}
pub fn native(data: Raster) -> Arc<Image> {
    let kind = match data.format {
        Format::Jpeg => ImageFormat::Jpeg,
        Format::Png => ImageFormat::Png,
        Format::Gif => ImageFormat::Gif,
        Format::Webp => ImageFormat::Webp,
    };
    Arc::new(Image::from_bytes(kind, data.bytes))
}
/// Drop the decoded asset with the owning view, even on a server switch.
pub fn temporary(data: Raster, cx: &mut Context<Murmur>) -> gpui_kit::Entity<Arc<Image>> {
    cx.new(|cx| {
        cx.on_release(|image: &mut Arc<Image>, cx| {
            gpui_kit::ImageSource::Image(image.clone()).remove_asset(cx);
        })
        .detach();
        native(data)
    })
}
impl From<Raster> for Picture {
    fn from(data: Raster) -> Self {
        let size = (data.width, data.height);
        let preview = data.preview;
        let source = native(data);
        Self {
            size,
            source: source.clone(),
            shown: source,
            preview,
        }
    }
}
#[derive(Default)]
struct Slide {
    image: Option<Picture>,
    camera: Camera,
    status: &'static str,
    busy: bool,
    rotation: u8,
}

struct Viewer {
    items: Vec<Entry>,
    index: usize,
    slide: Slide,
    document: Option<document::Document>,
}
impl Viewer {
    fn current(&self) -> &Attachment {
        &self.items[self.index].file
    }
    fn contains(&self, post: &str) -> bool {
        self.items.iter().any(|entry| entry.post == post)
    }
}

struct Tile {
    image: Arc<Image>,
    pixels: usize,
}

// Cap decoded textures as well as entry count. Large HiDPI previews should
// not retain a full gallery's worth of 3× textures on the GPU.
const TILE_PIXELS: usize = 12 * 1024 * 1024;

#[derive(Default)]
pub struct Gallery {
    ticket: u64,
    loading: bool,
    viewer: Option<Viewer>,
    pub origin: Option<origin::Origin>,
    epoch: u64,
    pending: RefCell<HashSet<String>>,
    small: HashMap<String, Option<Tile>>,
    bounds: Option<(u16, u16)>,
    order: VecDeque<String>,
    retired: Vec<Arc<Image>>,
    pub available: f32,
}

impl Gallery {
    pub const fn open(&self) -> bool {
        self.viewer.is_some()
    }
    // GPUI tracks decoded assets separately. Releasing Arc<Image> alone
    // would retain every frame viewed for the lifetime of the process.
    pub fn release(&mut self, cx: &mut gpui_kit::App) {
        for data in self.retired.drain(..) {
            gpui_kit::ImageSource::Image(data).remove_asset(cx);
        }
    }
    pub fn close(&mut self) {
        self.origin = None;
        if let Some(viewer) = self.viewer.take()
            && let Some(pic) = viewer.slide.image
        {
            self.retired.push(pic.shown);
        }
        self.ticket = self.ticket.wrapping_add(1);
    }
    pub fn clear(&mut self) {
        self.close();
        self.clear_tiles();
    }

    pub fn display_scale(&mut self, scale: f32) {
        let scale = scale.clamp(1., 3.);
        let physical = |logical| {
            u16::try_from(u32::from(gpui_kit::px(f32::round(logical * scale)))).unwrap_or(1)
        };
        // Keep the largest single tile sharp, even after resizing the pane.
        // Changes to the monitor scale invalidate old requests, not the viewer.
        let bounds = (
            physical(grid::MAX_HEIGHT * grid::MAX_ASPECT),
            physical(grid::MAX_HEIGHT),
        );
        if self.bounds != Some(bounds) {
            self.clear_tiles();
            self.bounds = Some(bounds);
        }
    }

    fn clear_tiles(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.retired.extend(
            self.small
                .drain()
                .filter_map(|(_, pic)| pic.map(|tile| tile.image)),
        );
        self.pending.get_mut().clear();
        self.order.clear();
    }
    pub fn changed(&mut self, post: &Post) {
        if let Some(viewer) = &self.viewer
            && viewer.items.iter().any(|entry| {
                entry.post == post.id && !post.files.iter().any(|f| f.id == entry.file.id)
            })
        {
            self.clear();
        }
    }
    pub fn deleted(&mut self, post: &Post) {
        if self
            .viewer
            .as_ref()
            .is_some_and(|viewer| viewer.contains(&post.id))
        {
            self.clear();
        }
        for f in &post.files {
            self.retired
                .extend(self.small.remove(&f.id).flatten().map(|tile| tile.image));
            self.order.retain(|id| id != &f.id);
            self.pending.get_mut().remove(&f.id);
        }
    }
    fn thumbnail(&mut self, job: Job, result: Result<Raster, &'static str>) {
        if job.ticket != self.epoch || !self.pending.get_mut().remove(&job.id) {
            return;
        }
        self.order.retain(|id| id != &job.id);
        self.order.push_back(job.id.clone());
        self.small.insert(
            job.id,
            result.ok().map(|data| Tile {
                pixels: usize::from(data.width) * usize::from(data.height),
                image: native(data),
            }),
        );
        let mut pixels = self
            .small
            .values()
            .flatten()
            .map(|tile| tile.pixels)
            .sum::<usize>();
        while self.order.len() > 64 || pixels > TILE_PIXELS {
            let Some(id) = self.order.pop_front() else {
                break;
            };
            if let Some(tile) = self.small.remove(&id).flatten() {
                pixels = pixels.saturating_sub(tile.pixels);
                self.retired.push(tile.image);
            }
        }
    }
    fn request(&mut self) -> Option<Command> {
        let viewer = self.viewer.as_ref()?;
        if viewer.document.is_some()
            || self.loading
            || viewer.slide.image.is_some()
            || !viewer.slide.status.is_empty()
        {
            return None;
        }
        self.loading = true;
        Some(Command::Image(Job {
            id: viewer.current().id.clone(),
            preview_bounds: None,
            ticket: self.ticket,
        }))
    }
}

fn images<'a>(posts: impl Iterator<Item = &'a Post>) -> Vec<Entry> {
    let mut list = vec![];
    for post in posts {
        list.extend(post.files.iter().filter(|f| f.image()).map(|file| Entry {
            post: post.id.clone(),
            file: file.clone(),
        }));
    }
    list
}

impl Murmur {
    fn thumb(&self, id: &str) -> Option<Arc<Image>> {
        if let Some(view) = self.gallery.small.get(id) {
            return view.as_ref().map(|tile| tile.image.clone());
        }
        if let Some(bounds) = self.gallery.bounds
            && self.commands.is_some()
            && self.gallery.pending.borrow().len() < 12
            && self.gallery.pending.borrow_mut().insert(id.to_owned())
        {
            self.request(Command::Image(Job {
                id: id.to_owned(),
                preview_bounds: Some(bounds),
                ticket: self.gallery.epoch,
            }));
        }
        None
    }
    pub fn open_image(&mut self, file: &Attachment, w: &mut Window, cx: &mut Context<Self>) {
        if !file.image() {
            return;
        }
        let mut items = if let Some(p) = &self.archive {
            images(p.rows().iter())
        } else if self.tools.feed.query.is_some() {
            if self.tools.feed.files.is_empty() {
                images(self.tools.feed.rows.iter())
            } else {
                self.tools
                    .feed
                    .files
                    .iter()
                    .filter(|hit| hit.file.image())
                    .map(|hit| Entry {
                        post: hit.post.clone(),
                        file: hit.file.clone(),
                    })
                    .collect()
            }
        } else {
            images(self.timeline.parent.iter().chain(&self.timeline.rows))
        };
        let mut seen = HashSet::new();
        items.retain(|row| seen.insert(row.file.id.clone()));
        let index = items
            .iter()
            .position(|row| row.file.id == file.id)
            .unwrap_or_else(|| {
                items.push(Entry {
                    file: file.clone(),
                    post: String::new(),
                });
                items.len() - 1
            });
        self.begin_gallery(w, cx);
        self.gallery.viewer = Some(Viewer {
            items,
            index,
            slide: Slide::default(),
            document: None,
        });
        self.select_image(index);
        w.blur(cx);
        cx.notify();
    }
    fn select_image(&mut self, index: usize) {
        if let Some(viewer) = &mut self.gallery.viewer
            && index < viewer.items.len()
        {
            self.gallery.ticket = self.gallery.ticket.wrapping_add(1);
            if let Some(picture) = viewer.slide.image.take() {
                self.gallery.retired.push(picture.shown);
            }
            viewer.index = index;
            viewer.slide = Slide::default();
            self.load_image();
        }
    }
    fn load_image(&mut self) {
        if let Some(cmd) = self.gallery.request() {
            self.request(cmd);
        }
    }
    pub fn received_image(&mut self, job: Job, result: Result<Raster, &'static str>) {
        if job.preview_bounds.is_some() {
            self.gallery.thumbnail(job, result);
            return;
        }
        self.gallery.loading = false;
        if let Some(viewer) = &mut self.gallery.viewer
            && self.gallery.ticket == job.ticket
            && viewer.current().id == job.id
        {
            match result {
                Ok(data) => viewer.slide.image = Some(data.into()),
                Err(error) => viewer.slide.status = error,
            }
        }
        self.load_image();
    }
    fn step_image(&mut self, next: bool, w: &Window, cx: &mut Context<Self>) {
        if let Some(viewer) = &self.gallery.viewer {
            let (index, total) = viewer.position();
            if next && index + 1 < total {
                self.select_page(index + 1, w, cx);
            } else if !next && index > 0 {
                self.select_page(index - 1, w, cx);
            }
        }
    }
    fn transform_image(&mut self, copy: bool, cx: &Context<Self>) {
        let Some(viewer) = &mut self.gallery.viewer else {
            return;
        };
        let slide = &mut viewer.slide;
        let Some(image) = &slide.image else {
            return;
        };
        if slide.busy {
            return;
        }
        let source = image.source.clone();
        let turns = if copy {
            slide.rotation
        } else {
            (slide.rotation + 1) % 4
        };
        let ticket = self.gallery.ticket;
        slide.busy = true;
        slide.status = if copy { "Copying…" } else { "Rotating…" };
        let task = cx.background_spawn(async move {
            if copy {
                clipboard::prepare(&source.bytes, turns).map(Prepared::Copy)
            } else {
                media::transformed(&source.bytes, turns).map(Prepared::Rotate)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                if ticket != v.gallery.ticket {
                    return;
                }
                let allowed = v.foreground.get() || v.gallery.detached();
                let Some(viewer) = &mut v.gallery.viewer else {
                    return;
                };
                let slide = &mut viewer.slide;
                slide.busy = false;
                slide.status = "";
                match result {
                    Ok(Prepared::Copy(data)) => {
                        if allowed {
                            slide.status = clipboard::write(data, cx);
                        }
                    }
                    Ok(Prepared::Rotate(raster)) => {
                        if let Some(pic) = &mut slide.image {
                            pic.size = (raster.width, raster.height);
                            gpui_kit::ImageSource::Image(pic.shown.clone()).remove_asset(cx);
                            pic.shown = if turns == 0 {
                                pic.source.clone()
                            } else {
                                native(raster)
                            };
                            slide.rotation = turns;
                            slide.camera = Camera::default();
                        }
                    }
                    Err(reason) => slide.status = reason,
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn close_image(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let origin = self.gallery.origin.take();
        self.gallery.close();
        self.return_from_gallery(origin, w, cx);
    }
    pub fn download_feedback(&mut self, remote: &str, result: Result<(), &'static str>) {
        if let Some(viewer) = &mut self.gallery.viewer
            && viewer.current().id == remote
            && (viewer.slide.image.is_some() || viewer.text())
        {
            viewer.slide.status = result.err().unwrap_or("Saved");
        }
    }
    fn save_image(&mut self, cx: &Context<Self>) {
        if let Some(viewer) = &self.gallery.viewer {
            let file = viewer.current();
            if let Some(saved) = self.transfers.saved(&file.id) {
                self.locate_download(saved.key, murmur_core::downloads::Action::Reveal, cx);
            } else {
                self.choose_destination(file, cx);
            }
        }
    }
    pub fn gallery_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        let Some(viewer) = &self.gallery.viewer else {
            return;
        };
        if let Some(doc) = &viewer.document
            && doc.editor_focused(w, cx)
            && !matches!(key, "escape" | "f11" | "pageup" | "pagedown")
            && !(m.control && matches!(key, "+" | "=" | "-" | "0" | "c" | "s"))
        {
            return;
        }
        match key {
            "escape" => self.close_image(w, cx),
            "left" | "pageup" => self.step_image(false, w, cx),
            "right" | "pagedown" => self.step_image(true, w, cx),
            "home" => self.select_page(0, w, cx),
            "end" => self.select_page(viewer.position().1 - 1, w, cx),
            "f5" if viewer.document.is_some() => self.select_page(viewer.position().0, w, cx),
            "t" => self.toggle_document_text(w, cx),
            "r" if m.control && !viewer.text() => self.transform_image(false, cx),
            "c" if m.control => self.copy_page(cx),
            "s" if m.control => self.save_image(cx),
            "+" | "=" | "add" | "up" => self.zoom_image(1.25),
            "-" | "subtract" | "down" => self.zoom_image(0.8),
            "0" | "f" => self.zoom_image(0.),
            "f11" => w.toggle_fullscreen(),
            _ => {}
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thumbnail_limit_and_access_revision_prevent_stale_repopulation() {
        let mut gallery = Gallery::default();
        for n in 0..70 {
            let id = n.to_string();
            gallery.pending.get_mut().insert(id.clone());
            gallery.thumbnail(
                Job {
                    id,
                    ticket: 0,
                    preview_bounds: Some((528, 220)),
                },
                Ok(Raster {
                    width: 3,
                    height: 2,
                    format: Format::Png,
                    bytes: vec![],
                    preview: false,
                }),
            );
        }
        assert_eq!(gallery.small.len(), 64);
        assert_eq!(gallery.retired.len(), 6);
        assert!(!gallery.small.contains_key("0"));
        gallery.clear();
        assert_eq!(gallery.retired.len(), 70);
        gallery.pending.get_mut().insert("34".into());
        gallery.thumbnail(
            Job {
                id: "34".into(),
                ticket: 0,
                preview_bounds: Some((528, 220)),
            },
            Err("stale"),
        );
        assert!(gallery.small.is_empty());
        assert!(gallery.pending.get_mut().contains("34"));
    }
    #[test]
    fn monitor_changes_discard_old_previews_and_keep_pixel_use_bounded() {
        let mut gallery = Gallery::default();
        gallery.display_scale(1.);
        assert_eq!(gallery.bounds, Some((528, 220)));
        let old = gallery.epoch;
        gallery.display_scale(1.25);
        assert_eq!(gallery.bounds, Some((660, 275)));
        gallery.display_scale(2.);
        assert_eq!(gallery.bounds, Some((1056, 440)));
        for i in 0..40 {
            let id = i.to_string();
            gallery.pending.get_mut().insert(id.clone());
            gallery.thumbnail(
                Job {
                    id,
                    ticket: gallery.epoch,
                    preview_bounds: gallery.bounds,
                },
                Ok(Raster {
                    width: 1056,
                    height: 440,
                    format: Format::Png,
                    bytes: vec![],
                    preview: false,
                }),
            );
        }
        let limit = TILE_PIXELS / (1056 * 440);
        assert_eq!(gallery.small.len(), limit);
        assert_eq!(gallery.retired.len(), 40 - limit);
        gallery.display_scale(2.);
        assert_eq!(gallery.small.len(), limit);
        gallery.display_scale(4.);
        assert_eq!(gallery.bounds, Some((1584, 660)));
        assert!(gallery.small.is_empty());
        assert_eq!(gallery.retired.len(), 40);
        gallery.pending.get_mut().insert("x".into());
        gallery.thumbnail(
            Job {
                id: "x".into(),
                ticket: old,
                preview_bounds: Some((528, 220)),
            },
            Err("stale"),
        );
        assert!(gallery.pending.get_mut().contains("x"));
    }

    #[test]
    fn removed_image_closes_viewer_and_cancels_selection() {
        let mut post =
            murmur_core::outgoing("design".into(), "mila".into(), String::new(), String::new());
        post.id = "post".into();
        let mut file = Attachment::local("design.png".into());
        file.id = "file".into();
        post.files.push(file);
        let mut gallery = Gallery {
            viewer: Some(Viewer {
                items: images([&post].into_iter()),
                index: 0,
                slide: Slide::default(),
                document: None,
            }),
            ..Gallery::default()
        };
        assert!(gallery.request().is_some());
        assert!(gallery.request().is_none());
        gallery.changed(&post);
        assert!(gallery.open());
        post.files.clear();
        gallery.changed(&post);
        assert!(!gallery.open() && gallery.ticket != 0);
    }
}
