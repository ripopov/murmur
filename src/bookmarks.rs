//! The current account and channel own both the bookmark strip and its editor.
mod editor;
mod view;
use crate::{AccountEvent, Murmur, chat::Shelf};
use editor::Editor;
use gpui_kit::{ClipboardItem, Context, Focusable, KeystrokeEvent, ScrollHandle, Window};
use murmur_core::{
    Command, Feature,
    bookmarks::{Action, Bookmark, Reply, Request, Rights, Target},
    transfer::{Control, Id, Progress, Update},
};

#[derive(Default)]
pub struct Bar {
    pub open: bool,
    rows: Vec<Bookmark>,
    width: u32,
    rights: Rights,
    loading: Option<Id>,
    checking: Option<Id>,
    writing: Option<(Control, Progress)>,
    dirty: bool,
    error: &'static str,
    cursor: usize,
    moving: Option<usize>,
    removing: Option<Bookmark>,
    editor: Option<Editor>,
    scroll: ScrollHandle,
}

impl Drop for Bar {
    fn drop(&mut self) {
        if let Some((c, _)) = &self.writing {
            let _ = c.cancel();
        }
    }
}

impl Bar {
    fn can(&self, action: Action) -> bool {
        self.rights.contains(&action) && self.writing.is_none()
    }
    fn select(&mut self, index: usize) {
        self.cursor = index.min(self.rows.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.cursor);
    }
    fn current(&self) -> Option<&Bookmark> {
        self.rows.get(self.cursor)
    }
    fn order(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.id.clone()).collect()
    }
    fn cancel(&self) {
        if let Some((control, _)) = &self.writing {
            let _ = control.cancel();
        }
    }
    pub fn progress(&mut self, update: &Update) {
        if let Update::Progress(id, progress) = update
            && let Some((control, p)) = &mut self.writing
            && *id == control.id()
        {
            *p = *progress;
        }
    }
}
impl Murmur {
    pub fn bookmarks_available(&self) -> bool {
        !self.channel.is_empty() && !self.panes.scoped && self.config.enabled(Feature::Bookmarks)
    }
    pub fn load_bookmarks(&mut self) {
        if !self.bookmarks_available() {
            return;
        }
        if self.bookmarks.loading.is_some() || self.bookmarks.writing.is_some() {
            self.bookmarks.dirty = true;
            return;
        }
        let c = Control::default();
        self.bookmarks.loading = Some(c.id());
        self.bookmarks.dirty = false;
        self.request(Command::Bookmarks(self.channel.clone(), Request::List, c));
    }
    fn check_bookmarks(&mut self) {
        let c = Control::default();
        self.bookmarks.checking = Some(c.id());
        self.bookmarks.rights.clear();
        self.request(Command::Bookmarks(
            self.channel.clone(),
            Request::Permissions,
            c,
        ));
    }
    fn write_bookmark(&mut self, request: Request) {
        if self.bookmarks.writing.is_some() || !self.bookmarks_available() {
            return;
        }
        let c = Control::default();
        self.bookmarks.writing = Some((c.clone(), Progress::Queued));
        self.bookmarks.error = "";
        self.request(Command::Bookmarks(self.channel.clone(), request, c));
    }
    pub fn received_bookmarks(
        &mut self,
        channel: &str,
        ticket: Id,
        result: Result<Reply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if channel != self.channel {
            return;
        }
        let bar = &mut self.bookmarks;
        if bar.loading == Some(ticket) {
            bar.loading = None;
            match result {
                Ok(Reply::Listed(rows)) => {
                    let old = bar.current().map(|r| r.id.clone());
                    let index = rows
                        .iter()
                        .position(|r| Some(&r.id) == old.as_ref())
                        .unwrap_or(bar.cursor);
                    if bar.rows != rows {
                        self.gallery.reconcile_bookmarks(&rows);
                        bar.moving = None;
                        bar.rows = rows;
                        bar.select(index);
                    }
                }
                Err(msg) => {
                    self.gallery.reconcile_bookmarks(&[]);
                    bar.rows.clear();
                    bar.error = msg;
                    bar.moving = None;
                }
                _ => {}
            }
        } else if bar.checking == Some(ticket) {
            bar.checking = None;
            match result {
                Ok(Reply::Permissions(rights)) => bar.rights = rights,
                Err(msg) => bar.error = msg,
                _ => {}
            }
        } else if bar.writing.as_ref().is_some_and(|(c, _)| c.id() == ticket) {
            bar.writing = None;
            bar.dirty = true;
            match result {
                Ok(Reply::Changed) => {
                    bar.error = "";
                    bar.editor = None;
                    bar.removing = None;
                    if bar.open {
                        w.blur(cx);
                    }
                }
                Err(msg) => bar.error = msg,
                _ => {}
            }
        }
        if bar.dirty && bar.loading.is_none() && bar.writing.is_none() {
            self.load_bookmarks();
        }
    }
    pub fn show_bookmarks(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.bookmarks_available() {
            return;
        }
        self.save(cx);
        w.blur(cx);
        self.shelf = Shelf::None;
        self.bookmarks.open = true;
        self.bookmarks.error = "";
        self.bookmarks.select(index);
        self.check_bookmarks();
        self.load_bookmarks();
        cx.notify();
    }
    fn close_bookmarks(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.bookmarks.writing.is_some() {
            self.bookmarks.cancel();
        } else {
            self.stop_playback();
            let b = &mut self.bookmarks;
            if let Some(from) = b.moving.take() {
                b.select(from);
            } else if b.removing.take().is_none() && b.editor.take().is_none() {
                b.open = false;
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            } else {
                w.blur(cx);
            }
            b.error = "";
        }
        cx.notify();
    }
    fn activate_bookmark(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.bookmarks.rows.get(index).cloned() else {
            return;
        };
        match row.target {
            Target::Link(url) | Target::Board(url) => {
                self.bookmarks.open = false;
                cx.emit(AccountEvent::Link(url));
            }
            Target::File(file) if file.image() => self.open_image(&file, w, cx),
            Target::File(file) => {
                if !self.bookmarks.open {
                    self.show_bookmarks(index, w, cx);
                }
                self.bookmarks.select(index);
                if file.playable().is_none()
                    && !self.open_document(&file, &format!("bookmark-{}", row.id), w, cx)
                {
                    self.stop_playback();
                    self.preview = None;
                    self.preview_id.clone_from(&file.id);
                    self.request(Command::Preview(file.id));
                }
            }
            Target::Unavailable => return,
        }
        cx.notify();
    }
    fn copy_bookmark(&mut self, cx: &mut Context<Self>) {
        let url = match self.bookmarks.current().map(|b| &b.target) {
            Some(Target::Link(link) | Target::Board(link)) => link.clone(),
            Some(Target::File(file)) => format!(
                "{}/api/v4/files/{}?download=1",
                self.host.trim_end_matches('/'),
                file.id
            ),
            _ => return,
        };
        cx.write_to_clipboard(ClipboardItem::new_string(url));
        self.bookmarks.error = "Link copied";
        cx.notify();
    }
    fn delete_bookmark(&mut self) {
        if let Some(old) = &self.bookmarks.removing
            && self.bookmarks.can(Action::Delete)
        {
            self.write_bookmark(Request::Delete(Box::new(old.clone())));
        }
    }
    fn move_bookmark(&mut self, from: usize, to: usize) {
        let bar = &mut self.bookmarks;
        bar.moving = None;
        if from != to
            && to < bar.rows.len()
            && bar.can(Action::Order)
            && let Some(item) = bar.rows.get(from)
        {
            let cmd = Request::Move(Box::new(item.clone()), to, bar.order());
            bar.select(from);
            self.write_bookmark(cmd);
        }
    }
    fn toggle_move(&mut self) {
        let b = &mut self.bookmarks;
        if let Some(from) = b.moving {
            let to = b.cursor;
            self.move_bookmark(from, to);
        } else if b.can(Action::Order) && b.rows.len() > 1 {
            b.moving = Some(b.cursor);
        }
    }
    pub fn bookmark_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let bar = &mut self.bookmarks;
        match key {
            "escape" => self.close_bookmarks(w, cx),
            _ if bar.writing.is_some() => return,
            "enter" | "return" if bar.removing.is_some() => self.delete_bookmark(),
            _ if bar.removing.is_some() => return,
            "s" if m.control && bar.editor.is_some() => self.save_bookmark(cx),
            _ if bar.editor.is_some() => return,
            "f5" => {
                bar.error = "";
                self.load_bookmarks();
                self.check_bookmarks();
            }
            "up" | "left" => bar.select(bar.cursor.saturating_sub(1)),
            "down" | "right" => bar.select(bar.cursor + 1),
            "home" => bar.select(0),
            "end" => bar.select(usize::MAX),
            "space" | " " => self.toggle_move(),
            "enter" | "return" if bar.moving.is_some() => self.toggle_move(),
            _ if bar.moving.is_some() => return,
            "enter" | "return" => {
                let i = bar.cursor;
                self.activate_bookmark(i, w, cx);
            }
            "n" => self.edit_bookmark(false, false, w, cx),
            "u" => self.edit_bookmark(false, true, w, cx),
            "e" => self.edit_bookmark(true, false, w, cx),
            "c" if m.control => self.copy_bookmark(cx),
            "delete" if bar.can(Action::Delete) => {
                bar.removing = bar.current().filter(|r| !r.managed()).cloned();
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }
}
