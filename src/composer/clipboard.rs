//! The desktop clipboard can supply HTML alongside text, images and file
//! URLs. Collect the formats in a worker. Route the result back to its
//! original account, pane, field and selection, even for detached threads.
use crate::{
    Murmur,
    markup::{self, Edit},
};
use gpui_kit::{
    ClipboardEntry, ClipboardItem, EntityId, Focusable, KeystrokeEvent, Window, prelude::*,
};
use murmur_core::{Feature, Selection, transfer::Id};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};

struct Target {
    ticket: Id,
    editor: EntityId,
    slot: String,
    editing: bool,
    literal: bool,
    before: String,
    range: Range<usize>,
}

enum Contents {
    Text(String),
    Attachment(Selection),
    Unavailable(&'static str),
}

fn local_path(path: &Path) -> bool {
    let path_bytes = path.as_os_str().as_encoded_bytes();
    path.is_absolute()
        && !path_bytes.starts_with(b"//")
        && !path_bytes.starts_with(b"\\\\")
        && !path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
}

impl Target {
    fn files(&self, paths: Vec<PathBuf>) -> Contents {
        // Never insert file-manager selections as text, even in plain mode.
        if self.literal || self.editing {
            return Contents::Unavailable("Paste files into a new message or reply");
        }
        if paths.iter().all(|p| local_path(p)) {
            Contents::Attachment(Selection::Paths(paths))
        } else {
            Contents::Unavailable("Only local clipboard files can be attached")
        }
    }

    fn text(&self, plain: String, html: Option<&str>) -> Option<Contents> {
        let cleaned = if plain.contains('\r') {
            plain.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            plain
        };
        let value = if self.literal {
            cleaned
        } else {
            let rich = html.and_then(|html| {
                markup::formatted(&self.before, self.range.clone(), html, &cleaned)
            });
            let source = rich.unwrap_or(cleaned);
            markup::paste(&self.before, self.range.clone(), &source).unwrap_or(source)
        };
        (!value.is_empty()).then_some(Contents::Text(value))
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn native(&self) -> Option<Contents> {
        let mut clipboard = arboard::Clipboard::new().ok()?;
        if let Ok(files) = clipboard.get().file_list()
            && !files.is_empty()
        {
            return Some(self.files(files));
        }
        let plain = clipboard.get_text().unwrap_or_default();
        let html = if self.literal {
            None
        } else {
            clipboard.get().html().ok()
        };
        self.text(plain, html.as_deref())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    const fn native(&self) -> Option<Contents> {
        None
    }

    fn fallback(&self, item: ClipboardItem) -> Option<Contents> {
        let mut files = vec![];
        let mut image = None;
        let mut text = String::new();
        for entry in item.entries {
            match entry {
                ClipboardEntry::ExternalPaths(p) => files.extend_from_slice(p.paths()),
                ClipboardEntry::Image(i) => image = Some(i.bytes),
                ClipboardEntry::String(s) => text.push_str(&s.text),
            }
        }
        if !files.is_empty() {
            return Some(self.files(files));
        }
        if !self.literal
            && !self.editing
            && let Some(data) = image
        {
            return Some(Contents::Attachment(Selection::Image(data)));
        }
        self.text(text, None)
    }
}

impl Murmur {
    pub(super) fn paste_key(&mut self, e: &KeystrokeEvent, w: &Window, cx: &Context<Self>) -> bool {
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if m.alt || !((key == "v" && m.control) || (key == "insert" && m.shift && !m.control)) {
            return false;
        }
        for editing in [true, false] {
            if self
                .message_field(editing)
                .is_some_and(|s| s.read(cx).focus_handle(cx).is_focused(w))
            {
                self.paste_selection(editing, m.control && m.shift, w, cx);
                return true;
            }
        }
        false
    }

    pub(crate) fn paste_selection(
        &mut self,
        editing: bool,
        literal: bool,
        w: &Window,
        cx: &Context<Self>,
    ) {
        let Some(field) = self.message_field(editing) else {
            return;
        };
        let id = self.composer.entity_id();
        let target = Target {
            ticket: Id::new_v4(),
            editor: field.entity_id(),
            slot: self.slot(),
            editing,
            literal,
            before: field.read(cx).value().to_string(),
            range: field.read(cx).selected_range(),
        };
        self.formatting.pasting = Some((target.ticket, editing));
        let work = cx.background_spawn(async move {
            let data = target.native();
            (target, data)
        });
        cx.spawn_in(w, async move |owner, cx| {
            let (target, data) = work.await;
            let _ = owner.update_in(cx, |v, w, cx| {
                v.in_chat(id, |v| {
                    if v.formatting.pasting != Some((target.ticket, target.editing)) {
                        return;
                    }
                    v.formatting.pasting = None;
                    if v.slot() != target.slot
                        || !v.chat_visible(w)
                        || (!v.foreground.get() && !v.in_window())
                    {
                        return;
                    }
                    let Some(field) = v
                        .message_field(target.editing)
                        .filter(|f| f.entity_id() == target.editor)
                    else {
                        return;
                    };
                    let current = field.read(cx);
                    if !current.focus_handle(cx).is_focused(w) {
                        return;
                    }
                    if current.value().as_str() != target.before
                        || current.selected_range() != target.range
                    {
                        v.notice = "Text changed. Paste again.";
                        cx.notify();
                        return;
                    }
                    // Kit retains the original encoded image on X11 and
                    // understands Win32's bitmap representation.
                    let payload = data.or_else(|| target.fallback(cx.read_from_clipboard()?));
                    if let Some(payload) = payload {
                        v.apply_paste(target, payload, w, cx);
                    }
                });
            });
        })
        .detach();
    }

    fn apply_paste(
        &mut self,
        target: Target,
        data: Contents,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match data {
            Contents::Text(text) => {
                let length = if target.editing {
                    target.before.chars().count()
                } else {
                    self.draft_length(&target.before)
                };
                if self
                    .config
                    .fits_paste(length, &target.before[target.range.clone()], &text)
                {
                    self.apply_message_edit(
                        target.editing,
                        Edit::replace(target.range, text),
                        w,
                        cx,
                    );
                } else if !target.editing && self.config.enabled(Feature::Uploads) {
                    self.stage(target.slot, Selection::Text(text), cx);
                } else {
                    self.notice = "Paste would exceed the server limit";
                }
            }
            Contents::Attachment(data) => self.stage(target.slot, data, cx),
            Contents::Unavailable(message) => self.notice = message,
        }
        cx.notify();
    }
}
