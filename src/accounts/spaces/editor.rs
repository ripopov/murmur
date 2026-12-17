//! All fields are staged. Selecting a row here previews the profile or view
//! that will become active after validation and Save.
mod view;
use super::{ALL, Accounts, App, Context, Entity, Layout, Window};
use gpui_kit::{AnyElement, AppContext, Focusable, component::input::InputState, prelude::*};
use std::collections::BTreeMap;

pub(in crate::accounts::spaces) struct Editor {
    pub(super) adding: bool,
    draft: Layout,
    name: Entity<InputState>,
    aliases: BTreeMap<String, Entity<InputState>>,
}

#[derive(Clone)]
enum Edit {
    Choose(String),
    NewProfile,
    NewView,
    Remove,
    Move(bool),
    Member(String),
    Order(String, bool),
}

impl Editor {
    fn new(layout: &Layout, w: &mut Window, cx: &mut Context<Accounts>) -> Self {
        let mut field = |hint: &'static str, value: &str| {
            cx.new(|cx| {
                let mut input = InputState::new(w, cx).placeholder(hint);
                input.set_value(value.to_owned(), w, cx);
                input
            })
        };
        let name = field("Workspace name", &layout.current().name);
        let aliases = layout
            .keys()
            .iter()
            .map(|key| {
                let alias = field("Local alias", layout.alias(key).unwrap_or_default());
                (key.clone(), alias)
            })
            .collect();
        Self {
            adding: false,
            draft: layout.clone(),
            name,
            aliases,
        }
    }

    fn set_name(&mut self, cx: &App) {
        let key = self.draft.current().id.clone();
        self.draft.rename(&key, &self.name.read(cx).value());
    }

    fn snapshot(&mut self, cx: &App) -> Layout {
        self.set_name(cx);
        for (key, field) in &self.aliases {
            self.draft.set_alias(key, &field.read(cx).value());
        }
        self.draft.clone()
    }

    fn edit(&mut self, change: Edit, w: &mut Window, cx: &mut Context<Accounts>) {
        self.adding = false;
        self.set_name(cx);
        let id = self.draft.current().id.clone();
        let create = matches!(change, Edit::NewProfile | Edit::NewView);
        match change {
            Edit::Choose(target) => {
                let _ = self.draft.select(&target);
            }
            Edit::NewProfile => {
                let key = self.draft.add_profile("New profile");
                let _ = self.draft.select(&key);
            }
            Edit::NewView => {
                let profile = self.draft.profile().group.id.clone();
                if let Some(key) = self.draft.add_view(&profile, "New view") {
                    let _ = self.draft.select(&key);
                }
            }
            Edit::Remove => self.draft.remove(&id),
            Edit::Move(up) => self.draft.move_group(&id, up),
            Edit::Member(key) => self.draft.toggle_account(&id, &key),
            Edit::Order(key, up) => self.draft.move_account(&id, &key, up),
        }
        if self.draft.current().id != id {
            let name = self.draft.current().name.clone();
            self.name.update(cx, |field, cx| {
                let n = name.len();
                field.set_value(name, w, cx);
                if create {
                    field.set_selected_range(0..n, cx);
                }
            });
            if create {
                self.name.read(cx).focus_handle(cx).focus(w, cx);
            }
        }
    }
}

impl Accounts {
    pub(in crate::accounts) fn open_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.spaces.busy || self.tabs.is_empty() || self.spaces.editing() {
            return;
        }
        self.close_activity(w, cx);
        for tab in &self.tabs {
            tab.update(cx, |v, cx| {
                v.cover_private();
                v.cancel_recording();
                v.stop_playback();
                v.save(cx);
                v.foreground.set(false);
            });
        }
        self.spaces.editor = Some(Editor::new(&self.spaces.layout, w, cx));
        w.blur(cx);
        cx.notify();
    }

    pub(super) fn stage_add(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.spaces.editor.as_mut() {
            editor.edit(Edit::Choose(ALL.to_owned()), w, cx);
            editor.adding = true;
            cx.notify();
        }
    }

    pub(in crate::accounts) fn dismiss_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.spaces.busy {
            self.spaces.editor = None;
            w.blur(cx);
            if let Some(tab) = self.tabs.get(self.active) {
                tab.update(cx, |v, cx| {
                    if !v.channel.is_empty() {
                        v.composer.read(cx).focus_handle(cx).focus(w, cx);
                    }
                });
            }
            cx.notify();
        }
    }

    fn edit_layout(&mut self, change: Edit, w: &mut Window, cx: &mut Context<Self>) {
        if !self.spaces.busy
            && let Some(editor) = self.spaces.editor.as_mut()
        {
            editor.edit(change, w, cx);
            self.spaces.issue = None;
            cx.notify();
        }
    }

    pub(in crate::accounts::spaces) fn save_editor(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = self.spaces.editor.as_mut() {
            let next = editor.snapshot(cx);
            self.change_layout(next, w, cx);
        }
    }

    pub(in crate::accounts) fn editor_view(
        &self,
        compact: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        self.spaces
            .editor
            .as_ref()
            .map(|editor| editor.render(self, compact, cx).into_any_element())
    }
}
