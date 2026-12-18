use super::{Filter, Murmur, Picker, Setting};
use gpui_kit::{Context, KeystrokeEvent, ScrollStrategy, Window};

impl Picker {
    fn step(&mut self, by: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(by)
            .min(self.rows.len().saturating_sub(1));
        self.scroll
            .scroll_to_item(self.cursor, ScrollStrategy::Nearest);
    }
}
impl Murmur {
    pub fn discover_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.discovery.as_mut().filter(|p| p.pending.is_none()) else {
            return;
        };
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if p.editor.is_some() {
            match key {
                "escape" => self.close_creation(w, cx),
                "enter" | "return" if m.control => self.create_channel(cx),
                "p" if m.alt => self.channel_privacy(cx),
                _ => return,
            }
        } else {
            match key {
                "escape" => self.close_discovery(w, cx),
                "n" if m.control => self.edit_creation(w, cx),
                "f" if m.control => p.focus(w, cx),
                "f5" => self.discover_reload(cx),
                "r" if m.control && p.failure().is_some() => self.discover_retry(cx),
                "j" if m.alt => self.discover_setting(Setting::Joined, cx),
                "a" if m.alt => self.discover_setting(Setting::Archived, cx),
                "1" if m.alt => self.discover_filter(Filter::All, w, cx),
                "2" if m.alt => self.discover_filter(Filter::Public, w, cx),
                "3" if m.alt => self.discover_filter(Filter::Private, w, cx),
                "4" if m.alt => self.discover_filter(Filter::Archived, w, cx),
                "up" => p.step(-1),
                "down" => p.step(1),
                "pageup" => p.step(-8),
                "pagedown" => p.step(8),
                "enter" | "return" if p.timer.is_some() => self.discover_start(cx),
                "enter" | "return" => {
                    if let Some(id) = p.rows.get(p.cursor).map(|c| c.item.id.clone()) {
                        self.discover_open(&id, w, cx);
                    }
                }
                _ => return,
            }
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
