//! Server themes are a separate, explicit transaction. Editing a local color
//! or following a server preference never writes to the remote account.
use super::{Murmur, Panel, picker};
use gpui_kit::{ClipboardItem, Context, FocusHandle, KeystrokeEvent, Window};
use murmur_core::{
    Command,
    appearance::server::{Policy, Scope, Snapshot, Theme, Themes},
    transfer::Id,
};

mod custom;
mod preview;
mod view;
use custom::Group;

pub(super) const FOLLOWING: &str = "Following Mattermost theme";

pub(super) struct Editor {
    policy: Policy,
    team: String,
    team_name: String,
    original: Themes,
    selected: Theme,
    scope: Scope,
    group: Option<Group>,
    controls: Vec<picker::Field>,
    first_code: FocusHandle,
    confirm: bool,
    loading: Option<Id>,
    pending: Option<Id>,
    clipboard: Option<Id>,
    message: String,
    stale: bool,
}

impl Editor {
    fn open(m: &Murmur, cx: &Context<Murmur>) -> Self {
        let team = m.team.clone();
        let policy = m.config.themes.clone();
        let original = m.server_themes.clone();
        let selected = original.resolve(&team, &policy).clone();
        let team_name = m
            .teams
            .iter()
            .find(|row| row.id == team)
            .map_or_else(|| "This team".to_owned(), |t| t.name.clone());
        let scope = if team.is_empty() {
            Scope::Everywhere
        } else {
            Scope::Team(team.clone())
        };
        Self {
            policy,
            original,
            team,
            team_name,
            selected,
            scope,
            group: None,
            controls: Vec::new(),
            first_code: cx.focus_handle(),
            confirm: false,
            loading: None,
            pending: None,
            clipboard: None,
            message: String::new(),
            stale: false,
        }
    }
    const fn editable(&self) -> bool {
        self.pending.is_none() && self.loading.is_none() && !self.confirm
    }
    const fn can_follow(&self) -> bool {
        self.original.complete() && !self.stale && self.loading.is_none() && self.pending.is_none()
    }
    fn can_save(&self) -> bool {
        self.can_follow()
            && self.policy.enabled
            && match &self.scope {
                Scope::Inherit(t) => self.original.has_override(t),
                _ => self.policy.allows(&self.selected),
            }
    }
    fn select(&mut self, theme: Theme) {
        if !self.editable() || !self.policy.allows(&theme) {
            return;
        }
        self.controls.clear();
        self.group = None;
        self.clipboard = None;
        self.message.clear();
        self.selected = theme;
        if matches!(self.scope, Scope::Inherit(_)) {
            self.scope = Scope::Team(self.team.clone());
        }
    }
    fn preview(&self) -> &Theme {
        if matches!(self.scope, Scope::Inherit(_)) {
            self.original.resolve("", &self.policy)
        } else {
            &self.selected
        }
    }
    fn switch(&mut self, scope: Scope) {
        if self.editable() {
            self.scope = scope;
            self.message.clear();
            self.clipboard = None;
            self.controls.clear();
            self.group = None;
        }
    }
}

impl Murmur {
    pub fn server_theme(&self) -> Option<&Theme> {
        if let Some(editor) = self.remote_editor() {
            return Some(editor.preview());
        }
        (self.display_settings().follow_server && self.server_themes.complete())
            .then(|| self.server_themes.resolve(&self.team, &self.config.themes))
    }
    fn remote_editor(&self) -> Option<&Editor> {
        self.appearance.as_ref()?.remote.as_deref()
    }
    fn edit_remote(&mut self) -> Option<&mut Editor> {
        self.appearance.as_mut()?.remote.as_deref_mut()
    }

    pub fn team_theme_changed(&mut self, team: &str) {
        if let Some(editor) = self.edit_remote()
            && editor.team != team
            && editor.pending.is_none()
        {
            editor.stale = true;
            editor.confirm = false;
            editor.loading = None;
            editor.clipboard = None;
            "Team changed. Reload to edit the active team (Ctrl+R)."
                .clone_into(&mut editor.message);
        }
    }

    pub fn theme_preferences(&mut self, themes: Themes, cx: &mut Context<Self>) {
        if self.server_themes == themes {
            return;
        }
        self.server_themes = themes;
        if let Some(f) = self.appearance.as_mut()
            && let Some(editor) = f.remote.as_deref_mut()
            && editor.pending.is_none()
            && editor.original != self.server_themes
        {
            editor.message.clear();
            editor.stale = true;
            editor.confirm = false;
        }
        if self.display_settings().follow_server || self.remote_editor().is_some() {
            Self::update_appearance(cx);
        }
    }
    pub(super) fn open_server_theme(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut editor = Editor::open(self, cx);
        let id = Id::new_v4();
        editor.loading = Some(id);
        if let Some(f) = self.appearance.as_mut() {
            f.message.clear();
            f.pending = None;
            f.remote = Some(Box::new(editor));
            f.focus.focus(w, cx);
            Self::update_appearance(cx);
            self.request(Command::RefreshTheme(Some(id)));
        }
    }

    pub fn refresh_theme_policy(&self) {
        if self.display_settings().follow_server || self.remote_editor().is_some() {
            self.request(Command::RefreshTheme(None));
        }
    }

    pub fn theme_snapshot(
        &mut self,
        id: Option<Id>,
        reply: Result<Snapshot, &'static str>,
        cx: &mut Context<Self>,
    ) {
        if let Some(ticket) = id
            && self.remote_editor().and_then(|e| e.loading) != Some(ticket)
        {
            return;
        }
        let Ok(current) = reply else {
            if let Some(editor) = self.edit_remote()
                && editor.loading == id
                && editor.pending.is_none()
            {
                editor.loading = None;
                editor.stale = true;
                editor.confirm = false;
                "Could not refresh themes. Check your connection and reload (Ctrl+R)."
                    .clone_into(&mut editor.message);
                cx.notify();
            }
            return;
        };
        let changed = self.config.themes != current.policy;
        self.config.themes = current.policy;
        self.theme_preferences(current.themes, cx);
        if id.is_some() {
            let fresh = Editor::open(self, cx);
            if let Some(editor) = self.edit_remote() {
                *editor = fresh;
            }
        } else if changed {
            let policy = self.config.themes.clone();
            if let Some(e) = self.edit_remote() {
                e.policy = policy;
                e.stale = true;
                e.confirm = false;
                e.controls.clear();
                e.group = None;
                e.clipboard = None;
                "Theme permissions changed. Reload before saving (Ctrl+R)."
                    .clone_into(&mut e.message);
            }
        }
        Self::update_appearance(cx);
    }

    fn close_remote(&mut self, follow: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.appearance.as_mut()
            && let Some(e) = f.remote.as_mut()
            && e.pending.is_none()
        {
            if follow && !e.can_follow() {
                return;
            }
            if e.confirm {
                e.confirm = false;
            } else {
                if follow && self.server_themes.complete() {
                    f.draft.follow_server = true;
                    "Save Appearance to follow Mattermost. Local colors are kept."
                        .clone_into(&mut f.message);
                }
                f.remote = None;
            }
            f.focus.focus(w, cx);
            Self::update_appearance(cx);
        }
    }
    fn save_remote(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self
            .appearance
            .as_mut()
            .and_then(|f| f.remote.as_deref_mut())
            .filter(|e| e.can_save())
        else {
            return;
        };
        let different_team = editor.team != self.team;
        if different_team || editor.original != self.server_themes {
            editor.stale = true;
            editor.confirm = false;
        } else if editor.confirm {
            match editor
                .original
                .change(&self.me, editor.scope.clone(), editor.selected.clone())
            {
                Ok(change) => {
                    editor.pending = Some(change.id);
                    self.request(Command::SaveTheme(Box::new(change)));
                }
                Err(error) => {
                    error.clone_into(&mut editor.message);
                    editor.confirm = false;
                }
            }
        } else {
            editor.confirm = true;
            editor.clipboard = None;
            editor.message.clear();
            // The focused picker or preset leaves the tree during review.
            // Start the confirmation at its named dialog, before either action.
            if let Some(panel) = &self.appearance {
                panel.focus.focus(w, cx);
            }
        }
        cx.notify();
    }

    pub fn theme_saved(
        &mut self,
        id: Id,
        reply: Result<Themes, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self.appearance.as_mut() else {
            return;
        };
        let Some(editor) = f.remote.as_mut().filter(|e| e.pending == Some(id)) else {
            return;
        };
        match reply {
            Ok(themes) => {
                self.server_themes = themes;
                f.draft.follow_server = true;
                self.appearance_done(true, w, cx);
                self.notice = FOLLOWING;
            }
            Err(error) => {
                editor.pending = None;
                editor.confirm = false;
                error.clone_into(&mut editor.message);
                self.request(Command::RefreshTheme(None));
                cx.notify();
            }
        }
    }

    fn import_local_theme(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.appearance.as_mut()
            && let Some(e) = f.remote.as_mut()
        {
            e.select(Theme::from_local(f.draft.selected(f.dark).1));
            Self::update_appearance(cx);
        }
    }

    fn copy_remote(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.edit_remote() {
            let text = if e.policy.custom {
                e.preview().share_json()
            } else {
                // On preset-only servers, a typed copy can be pasted back
                // without asking for the blocked custom theme permission.
                e.preview().json()
            };
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            "Mattermost theme copied.".clone_into(&mut e.message);
            cx.notify();
        }
    }

    fn paste_remote(&mut self, cx: &Context<Self>) {
        let Some(editor) = self.edit_remote().filter(|e| e.editable()) else {
            return;
        };
        let ticket = Id::new_v4();
        editor.clipboard = Some(ticket);
        let clipboard = cx.read_from_clipboard_async();
        cx.spawn(async move |this, cx| {
            let text = clipboard
                .await
                .ok()
                .flatten()
                .and_then(|item| item.text())
                .unwrap_or_default();
            let result = Theme::parse(&text);
            let _ = this.update(cx, |v, cx| {
                let Some(e) = v.edit_remote().filter(|e| e.clipboard == Some(ticket)) else {
                    return;
                };
                e.clipboard = None;
                match result {
                    Ok(t) if e.policy.allows(&t) => e.select(t),
                    Ok(_) => "Your server does not allow this theme.".clone_into(&mut e.message),
                    Err(msg) => msg.clone_into(&mut e.message),
                }
                Self::update_appearance(cx);
            });
        })
        .detach();
    }

    pub(super) fn choose_remote(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if let Some(editor) = self.edit_remote() {
            editor.select(theme);
            Self::update_appearance(cx);
        }
    }
    fn remote_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        if let Some(e) = self.edit_remote() {
            e.switch(scope);
            Self::update_appearance(cx);
        }
    }
    pub(super) fn server_theme_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.remote_editor() else {
            return;
        };
        if picker::handle_key(&editor.controls, e, w, cx) {
            return;
        }
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.close_remote(false, w, cx),
            "enter" | "return" if m.control => self.save_remote(w, cx),
            _ if !editor.editable() => return,
            "r" if m.control => self.open_server_theme(w, cx),
            "f" if m.alt => self.close_remote(true, w, cx),
            "t" if m.alt && editor.policy.enabled && !editor.team.is_empty() => {
                self.remote_scope(Scope::Team(self.team.clone()), cx);
            }
            "a" if m.alt && editor.policy.enabled => self.remote_scope(Scope::Everywhere, cx),
            "i" if m.alt && editor.policy.enabled && editor.original.has_override(&editor.team) => {
                self.remote_scope(Scope::Inherit(self.team.clone()), cx);
            }
            "l" if m.alt => self.import_local_theme(cx),
            "e" if m.control => self.custom_colors(w, cx),
            "1" if m.alt => self.jump_to_group(Group::Sidebar, w, cx),
            "2" if m.alt => self.jump_to_group(Group::Messages, w, cx),
            "3" if m.alt => self.jump_to_group(Group::Indicators, w, cx),
            "4" if m.alt => self.jump_to_group(Group::Code, w, cx),
            "c" if m.control => self.copy_remote(cx),
            "v" if m.control && editor.policy.enabled => self.paste_remote(cx),
            "left" | "right" if editor.policy.enabled => {
                let choices: Vec<_> = editor.policy.choices().collect();
                if choices.is_empty() {
                    return;
                }
                let pos = choices.iter().position(|t| *t == editor.preview());
                let next = if e.keystroke.key == "right" {
                    pos.map_or(0, |i| i + 1)
                } else {
                    pos.unwrap_or_default() + choices.len() - 1
                };
                self.choose_remote(choices[next % choices.len()].clone(), cx);
            }
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
