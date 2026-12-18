use super::{Intent, Murmur, Picker, Target};
use gpui_kit::{Context, Focusable, KeystrokeEvent, ScrollStrategy, Window};

impl Picker {
    fn step(&mut self, by: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(by)
            .min(self.rows.len().saturating_sub(1));
        self.moved = true;
        self.scroll
            .scroll_to_item(self.cursor, ScrollStrategy::Nearest);
    }
}
impl Murmur {
    pub(super) fn chat_mode(&mut self, everyone: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.chat_picker {
            p.catalog.list_people(everyone);
            p.reset();
            p.focus(w, cx);
            self.chat_demand(false, cx);
        }
    }
    pub(super) fn chat_retry(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.chat_picker {
            p.catalog.retry();
            self.chat_demand(true, cx);
        }
    }
    pub(super) fn chat_remove(&mut self, id: Option<&str>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.chat_picker {
            if let Some(id) = id {
                p.catalog.remove(id);
            } else {
                p.catalog.clear();
            }
            p.focus(w, cx);
            p.reset();
            self.chat_demand(false, cx);
        }
    }
    pub(super) fn chat_select(
        &mut self,
        target: &Target,
        add: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.chat_picker.as_mut().filter(|p| p.pending.is_none()) else {
            return;
        };
        let Some(i) = p.rows.iter().position(|row| &row.target == target) else {
            return;
        };
        p.focus(w, cx);
        p.cursor = i;
        p.moved = true;
        p.issue = None;
        if add {
            let job = p.catalog.select(&p.rows[i]);
            if let Some(cmd) = job {
                self.request(cmd);
            }
            self.chat_demand(false, cx);
        } else {
            cx.notify();
        }
    }
    pub(super) fn inspect_chat_person(
        &mut self,
        id: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = self.chat_picker.as_mut().filter(|p| p.pending.is_none()) {
            p.inspected = Some(id.clone());
            self.load_profiles([id], true);
            w.blur(cx);
            cx.notify();
        }
    }
    pub(super) fn chat_submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.chat_picker.as_mut().filter(|p| p.team == self.team) else {
            return;
        };
        match p.intent() {
            Intent::Open(room) => {
                if let Some(item) = self.channels.iter().find(|r| r.id == room).cloned()
                    && self
                        .browser
                        .members
                        .get(&room)
                        .is_some_and(murmur_core::Membership::direct)
                {
                    self.chat_picker = None;
                    self.navigate(&item, false, w, cx);
                    self.composer.read(cx).focus_handle(cx).focus(w, cx);
                } else {
                    p.issue = Some("This chat is no longer available.");
                }
            }
            Intent::Create(_) => {
                if let Some(req) = p.catalog.start(p.rows.get(p.cursor)) {
                    p.issue = None;
                    p.pending = Some(req.id());
                    self.request(req.command());
                }
            }
            Intent::Empty | Intent::Checking | Intent::TooMany => {}
        }
        cx.notify();
    }
    pub fn chat_picker_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.chat_picker.as_mut().filter(|p| p.pending.is_none()) else {
            return;
        };
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.close_chats(w, cx),
            _ if p.inspected.is_some() => return,
            "1" if m.alt => self.chat_mode(false, w, cx),
            "2" if m.alt => self.chat_mode(true, w, cx),
            "r" if m.control && p.catalog.failure().is_some() => self.chat_retry(cx),
            "f" if m.control => p.focus(w, cx),
            "up" => p.step(-1),
            "down" => p.step(1),
            "pageup" => p.step(-7),
            "pagedown" => p.step(7),
            "backspace"
                if !p.catalog.participants().is_empty() && p.search.read(cx).value().is_empty() =>
            {
                let id = p.catalog.participants().last().cloned();
                self.chat_remove(id.as_deref(), w, cx);
            }
            "p" if m.control => {
                if let Some(Target::Person(id)) = p.rows.get(p.cursor).map(|r| r.target.clone()) {
                    self.inspect_chat_person(id, w, cx);
                }
            }
            "enter" | "return" if p.timer.is_some() => self.chat_demand(false, cx),
            "enter" | "return" if m.control => self.chat_submit(w, cx),
            "enter" | "return" if p.search.read(cx).focus_handle(cx).is_focused(w) => {
                if let Some(target) = p.rows.get(p.cursor).map(|r| r.target.clone()) {
                    self.chat_select(&target, true, w, cx);
                }
            }
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
