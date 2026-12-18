//! The gallery owns exactly one original and the current page. File fetches
//! use account-scoped tickets. Renderer tickets also change on page turns.
mod view;
use super::{Entry, Gallery, Picture, Slide, Viewer};
use crate::Murmur;
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardItem, Context, Entity, Focusable, Window, component::input::EditorState};
use murmur_core::{
    Attachment, Command,
    media::{Format as RasterFormat, Raster},
    transfer::{Control, Id},
};
use murmur_documents::{Failure, Format, Kind, Page};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const _: () = assert!(murmur_documents::INPUT_LIMIT == murmur_core::DOCUMENT_LIMIT);

pub(super) struct Document {
    kind: Kind,
    fetch: Control,
    bytes: Option<Arc<Vec<u8>>>,
    cancel: Arc<AtomicBool>,
    index: usize,
    total: usize,
    page: Option<Arc<Page>>,
    columns: Arc<Vec<u16>>,
    editor: Option<Entity<EditorState>>,
    text_mode: bool,
    has_picture: bool,
    pub(super) scale: f32,
}

impl Document {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            fetch: Control::default(),
            bytes: None,
            cancel: Arc::default(),
            index: 0,
            total: 1,
            page: None,
            columns: Arc::default(),
            editor: None,
            text_mode: false,
            has_picture: false,
            scale: 1.,
        }
    }

    fn select(&mut self, index: usize) {
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::default();
        self.index = index;
        self.page = None;
        self.editor = None;
        self.has_picture = false;
    }

    fn apply(
        &mut self,
        mut page: Page,
        name: &str,
        w: &mut Window,
        cx: &mut Context<Murmur>,
    ) -> Option<Picture> {
        self.total = page.total;
        self.has_picture = !page.png.is_empty();
        let image = self.has_picture.then(|| {
            Picture::from(Raster {
                width: page.width,
                height: page.height,
                preview: true,
                format: RasterFormat::Png,
                bytes: std::mem::take(&mut page.png),
            })
        });
        if !page.text.is_empty() {
            let code = page.format == Format::Text;
            let language = name.rsplit_once('.').map_or("", |(_, ext)| ext);
            self.editor = Some(cx.new(|cx| {
                let editor = EditorState::new(w, cx).line_number(code).soft_wrap(true);
                let editor = if code && page.text.len() < 64 * 1024 {
                    editor.language(language.to_ascii_lowercase())
                } else {
                    editor
                };
                let display = if code {
                    page.text.clone()
                } else {
                    page.text.replace('\t', "   ·   ")
                };
                editor.default_value(display)
            }));
        }
        self.columns = Arc::new(view::widths(&page.rows));
        self.page = Some(Arc::new(page));
        image
    }

    pub(super) const fn toggle_available(&self) -> bool {
        self.has_picture && self.editor.is_some()
    }
    pub(super) const fn text(&self) -> bool {
        self.page.is_some() && (!self.has_picture || self.text_mode && self.editor.is_some())
    }
    pub(super) fn editor_focused(&self, w: &Window, cx: &Context<Murmur>) -> bool {
        self.text()
            && self
                .editor
                .as_ref()
                .is_some_and(|e| e.read(cx).focus_handle(cx).is_focused(w))
    }
    pub(super) fn zoom(&mut self, by: f32) {
        self.scale = if by == 0. {
            1.
        } else {
            (self.scale * by).clamp(0.75, 2.)
        };
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        let _ = self.fetch.cancel();
        self.cancel.store(true, Ordering::Release);
    }
}

impl Viewer {
    pub(super) fn position(&self) -> (usize, usize) {
        self.document
            .as_ref()
            .map_or_else(|| (self.index, self.items.len()), |d| (d.index, d.total))
    }
    pub(super) fn text(&self) -> bool {
        self.document.as_ref().is_some_and(Document::text)
    }
}

impl Gallery {
    pub fn reconcile_bookmarks(&mut self, rows: &[murmur_core::bookmarks::Bookmark]) {
        use murmur_core::bookmarks::Target;
        if let Some(viewer) = &self.viewer
            && let Some(id) = viewer.items[viewer.index].post.strip_prefix("bookmark-")
            && !rows.iter().any(|b| {
                b.id == id && matches!(&b.target,Target::File(file) if file.id==viewer.current().id)
            })
        {
            self.close();
        }
    }
}

impl Murmur {
    pub fn open_document(
        &mut self,
        file: &Attachment,
        post: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(kind) = Kind::from_name(&file.name) else {
            return false;
        };
        self.stop_playback();
        self.preview = None;
        self.preview_id.clear();
        self.begin_gallery(w, cx);
        self.gallery.viewer = Some(Viewer {
            items: vec![Entry {
                file: file.clone(),
                post: post.into(),
            }],
            index: 0,
            slide: Slide::default(),
            document: Some(Document::new(kind)),
        });
        w.blur(cx);
        self.select_page(0, w, cx);
        true
    }

    pub fn received_document(
        &mut self,
        ticket: Id,
        result: Result<Vec<u8>, &'static str>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(viewer) = &mut self.gallery.viewer else {
            return;
        };
        let Some(doc) = &mut viewer.document else {
            return;
        };
        if doc.fetch.id() != ticket || doc.bytes.is_some() {
            return;
        }
        match result {
            Ok(bytes) => {
                doc.bytes = Some(Arc::new(bytes));
                self.select_page(0, w, cx);
            }
            Err(error) => viewer.slide.status = error,
        }
    }

    pub(super) fn select_page(&mut self, index: usize, w: &Window, cx: &mut Context<Self>) {
        let Some(viewer) = &mut self.gallery.viewer else {
            return;
        };
        let Some(doc) = &mut viewer.document else {
            self.select_image(index);
            return;
        };
        if index >= doc.total {
            return;
        }
        self.gallery.ticket = self.gallery.ticket.wrapping_add(1);
        let token = self.gallery.ticket;
        if let Some(previous) = viewer.slide.image.take() {
            self.gallery.retired.push(previous.shown);
        }
        viewer.slide = Slide::default();
        doc.select(index);
        let Some(bytes) = doc.bytes.clone() else {
            let _ = doc.fetch.cancel();
            doc.fetch = Control::default();
            let command = Command::Document(
                viewer.items[viewer.index].file.id.clone(),
                doc.fetch.clone(),
            );
            self.request(command);
            cx.notify();
            return;
        };
        let kind = doc.kind;
        let cancel = doc.cancel.clone();
        let task = cx.background_spawn(async move {
            let exe = std::env::current_exe().map_err(|_| Failure::Unavailable)?;
            murmur_documents::render(&exe, kind, index, &bytes, &cancel)
        });
        cx.spawn_in(w, async move |this, cx| {
            let page = task.await;
            let _ = this.update_in(cx, |v, w, cx| {
                if v.gallery.ticket != token {
                    return;
                }
                let Some(viewer) = &mut v.gallery.viewer else {
                    return;
                };
                let Some(doc) = &mut viewer.document else {
                    return;
                };
                match page {
                    Ok(page) => {
                        let name = &viewer.items[viewer.index].file.name;
                        viewer.slide.image = doc.apply(page, name, w, cx);
                    }
                    Err(error) => viewer.slide.status = error.message(),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn toggle_document_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(viewer) = &mut self.gallery.viewer
            && let Some(doc) = &mut viewer.document
            && doc.toggle_available()
        {
            doc.text_mode = !doc.text_mode;
            viewer.slide.status = "";
            w.blur(cx);
            cx.notify();
        }
    }
    pub(super) fn copy_page(&mut self, cx: &mut Context<Self>) {
        if let Some(viewer) = &mut self.gallery.viewer
            && viewer.text()
            && let Some(doc) = &viewer.document
            && let Some(page) = &doc.page
        {
            let selected = doc.editor.as_ref().and_then(|e| {
                let state = e.read(cx);
                let range = state.selected_range();
                if range.is_empty() {
                    return None;
                }
                state.value().get(range).map(str::to_owned)
            });
            let value = selected.unwrap_or_else(|| page.copy_text());
            if !value.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(value));
                viewer.slide.status = "Copied";
                cx.notify();
            }
        } else {
            self.transform_image(true, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_pages_and_closing_stop_work_without_starting_an_image_request() {
        let mut book = Document::new(Kind::Pdf);
        let old_page = book.cancel.clone();
        let fetch = book.fetch.clone();
        book.total = 10;
        book.select(9);
        let current = book.cancel.clone();
        assert!(old_page.load(Ordering::Acquire));
        assert!(!current.load(Ordering::Acquire));
        assert!(!fetch.cancelled());
        let mut file = Attachment::local("design.pdf".into());
        file.id = "file".to_owned();
        let viewer = Viewer {
            items: vec![Entry {
                file,
                post: "bookmark-draft".into(),
            }],
            index: 0,
            slide: Slide::default(),
            document: Some(book),
        };
        assert_eq!(viewer.position(), (9, 10));
        let mut gallery = Gallery {
            viewer: Some(viewer),
            ..Gallery::default()
        };
        assert!(gallery.request().is_none());
        gallery.reconcile_bookmarks(&[]);
        assert!(!gallery.open() && fetch.cancelled() && current.load(Ordering::Acquire));
    }
}
