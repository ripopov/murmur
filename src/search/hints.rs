//! The search editor, suggestions and calendar belong to one account. A
//! completion never reuses a composer result or a superseded team lookup.
use super::{Murmur, SearchPanel};
use crate::chat::Shelf;
use gpui_kit::{
    Entity, Focusable, KeystrokeEvent, Task, Window,
    component::calendar::{CalendarEvent, CalendarState},
    prelude::*,
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use murmur_core::{
    Command,
    search::{Choice, Filter, Token},
    transfer::Id,
};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Hints {
    pub help: bool,
    pub token: Option<Token>,
    pub calendar: Option<Entity<CalendarState>>,
    pub rows: Vec<Choice>,
    pub selected: usize,
    pub pending: Option<Id>,
    pub issue: Option<&'static str>,
    debounce: Option<Task<()>>,
}
impl Hints {
    pub const fn open(&self) -> bool {
        self.help || self.token.is_some()
    }
    pub fn step(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.rows.len().saturating_sub(1));
    }
}
impl SearchPanel {
    pub(super) fn dismiss_hints(&mut self) {
        self.hints = Hints::default();
    }
}

impl Murmur {
    pub(super) fn search_today(&self) -> Date {
        let zone = self
            .contacts
            .people
            .get(&self.me)
            .and_then(|p| TimeZone::get(&p.timezone).ok())
            .unwrap_or_else(TimeZone::system);
        Timestamp::now().to_zoned(zone).date()
    }
    fn calendar(day: Date, w: &mut Window, cx: &mut Context<Self>) -> Entity<CalendarState> {
        let calendar = cx.new(|cx| {
            let mut field = CalendarState::new(w, cx);
            // Kit and GPUI depend on different major versions of Jiff.
            field.set_date(
                gpui_kit::component::calendar::Date::Single(day.to_string().parse().ok()),
                w,
                cx,
            );
            field
        });
        cx.subscribe_in(&calendar, w, |v, source, event: &CalendarEvent, w, cx| {
            let CalendarEvent::Selected(date) = event;
            if v.panel.hints.calendar.as_ref() == Some(source)
                && let Some(day) = date.start()
            {
                v.fill_search(&day.to_string(), w, cx);
            }
        })
        .detach();
        calendar
    }
    fn search_token(&self, cx: &Context<Self>) -> Option<Token> {
        let field = self.search.read(cx);
        if field.is_composing() || !field.selected_range().is_empty() {
            return None;
        }
        Token::at(&field.value(), field.cursor())
    }
    pub fn search_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.panel.dismiss_hints();
        if self.shelf != Shelf::Search || self.search.read(cx).is_composing() {
            return;
        }
        self.panel.open = false;
        self.panel.hints = self.build_hints(w, cx);
        cx.notify();
    }
    fn build_hints(&self, w: &mut Window, cx: &mut Context<Self>) -> Hints {
        let mut hints = Hints::default();
        let Some(token) = self.search_token(cx) else {
            let value = self.search.read(cx).value();
            hints.help = value.is_empty() || value.ends_with(char::is_whitespace);
            return hints;
        };
        if token.field.date() {
            let day = token.day().unwrap_or_else(|| self.search_today());
            hints.calendar = Some(Self::calendar(day, w, cx));
        } else if token.field == Filter::Extension {
            if self.panel.files.is_none() {
                return hints;
            }
            hints.rows = token.extensions();
        } else if let Some(lookup) = token.lookup(self.scope()) {
            let id = Id::new_v4();
            hints.pending = Some(id);
            hints.debounce = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(170))
                    .await;
                let _ = this.update(cx, |v, _| {
                    if v.shelf == Shelf::Search && v.panel.hints.pending == Some(id) {
                        v.request(Command::SearchHints(id, lookup));
                    }
                });
            }));
        } else {
            return hints;
        }
        hints.rows.truncate(10);
        hints.token = Some(token);
        hints
    }

    pub fn found_hints(
        &mut self,
        id: Id,
        reply: Result<Vec<Choice>, &'static str>,
        cx: &mut Context<Self>,
    ) {
        if self.panel.hints.pending != Some(id) {
            return;
        }
        if self.shelf != Shelf::Search || self.panel.hints.token != self.search_token(cx) {
            self.panel.dismiss_hints();
            return;
        }
        let hints = &mut self.panel.hints;
        hints.pending = None;
        hints.debounce = None;
        match reply {
            Ok(mut rows) => {
                rows.truncate(10);
                hints.rows = rows;
            }
            Err(issue) => hints.issue = Some(issue),
        }
        cx.notify();
    }
    fn update_search(&mut self, edit: (String, usize), w: &mut Window, cx: &mut Context<Self>) {
        let (text, caret) = edit;
        self.search.update(cx, |field, cx| {
            field.focus_handle(cx).focus(w, cx);
            field.set_selected_range(0..field.value().len(), cx);
            field.replace(text, w, cx);
            field.set_selected_range(caret..caret, cx);
        });
        self.search_changed(w, cx);
    }

    pub(super) fn insert_filter(&mut self, filter: Filter, w: &mut Window, cx: &mut Context<Self>) {
        let input = self.search.read(cx);
        if let Some(edit) = filter.insert(&input.value(), input.selected_range()) {
            self.update_search(edit, w, cx);
        }
    }

    pub(super) fn fill_search(&mut self, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(token) = self.search_token(cx)
            && self.panel.hints.token.as_ref() == Some(&token)
            && let Some(edit) = token.replace(&self.search.read(cx).value(), value)
        {
            self.update_search(edit, w, cx);
        } else {
            self.panel.dismiss_hints();
        }
        cx.notify();
    }
    pub(super) fn toggle_filters(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let show = !self.panel.hints.help;
        self.panel.dismiss_hints();
        self.panel.open = false;
        self.panel.hints.help = show;
        self.search.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub fn search_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.shelf != Shelf::Search {
            return false;
        }
        let field = self.search.read(cx);
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        let hints = &self.panel.hints;
        if key == "escape" && hints.open() {
            self.panel.dismiss_hints();
            self.search.read(cx).focus_handle(cx).focus(w, cx);
            return true;
        }
        if !field.focus_handle(cx).is_focused(w) || field.is_composing() {
            return false;
        }
        match key {
            "space" if m.control => self.toggle_filters(w, cx),
            "enter" | "return" if m.control => self.search(cx),
            "left" | "right" | "home" | "end" if hints.open() => {
                self.panel.dismiss_hints();
                cx.notify();
                return false;
            }
            _ if m.alt || m.control || m.shift => return false,
            "down" if hints.calendar.is_some() => {
                if let Some(calendar) = &hints.calendar {
                    calendar.read(cx).focus_handle.clone().focus(w, cx);
                }
            }
            _ if hints.rows.is_empty() => return false,
            "up" => self.panel.hints.step(-1),
            "down" => self.panel.hints.step(1),
            "pageup" => self.panel.hints.step(-5),
            "pagedown" => self.panel.hints.step(5),
            "tab" | "enter" | "return" => {
                let value = hints.rows[hints.selected].value.clone();
                self.fill_search(&value, w, cx);
            }
            _ => return false,
        }
        true
    }
}
