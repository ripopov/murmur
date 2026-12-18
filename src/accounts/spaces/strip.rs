use super::{Accounts, App, Context, Murmur, Window};
use crate::theme::Navigation::Accounts as AccountBar;
use gpui_kit::{
    KeystrokeEvent,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        menu::{DropdownMenu, PopupMenuItem},
    },
    div,
    prelude::*,
    px,
};
use murmur_core::workspaces::ALL;

impl Accounts {
    pub(in crate::accounts) fn visible(&self, cx: &App) -> Vec<usize> {
        let view = self.spaces.layout.current();
        let indices = self.tabs.iter().enumerate();
        let mut visible = indices
            .filter_map(|(i, tab)| {
                let key = tab.read(cx).account_key();
                if key.is_empty() {
                    Some((usize::MAX, i))
                } else {
                    view.accounts
                        .iter()
                        .position(|k| k == key)
                        .map(|pos| (pos, i))
                }
            })
            .collect::<Vec<_>>();
        visible.sort_unstable();
        visible.into_iter().map(|(_, i)| i).collect()
    }

    pub(in crate::accounts) fn workspace_shortcut(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if self.spaces.editing() {
            match key {
                "escape" if !self.spaces.busy => self.dismiss_editor(w, cx),
                "enter" | "return" if m.control => self.save_editor(w, cx),
                _ => return true,
            }
        } else if key == "l"
            && m.control
            && m.alt
            && self.spaces.layout.current().accounts.len() > 1
        {
            self.toggle_tree(cx);
        } else if key == "l" && m.control && m.shift {
            self.open_editor(w, cx);
        } else if m.control
            && !m.alt
            && !m.shift
            && let Ok(n) = key.parse::<usize>()
            && n > 0
            && let Some(&i) = self.visible(cx).get(n - 1)
        {
            self.select(i, w, cx);
        } else if m.control && m.alt && matches!(key, "pageup" | "pagedown") {
            let visible = self.visible(cx);
            if let Some(i) = visible.iter().position(|n| *n == self.active) {
                let step = if key == "pageup" {
                    visible.len() - 1
                } else {
                    1
                };
                self.select(visible[(i + step) % visible.len()], w, cx);
            }
        } else {
            return false;
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
        true
    }

    fn switch_workspace(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let mut next = self.spaces.layout.clone();
        if next.current().id != id && next.select(id).is_ok() {
            self.change_layout(next, w, cx);
        }
    }

    fn workspace_button(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let layout = self.spaces.layout.clone();
        let owner = cx.weak_entity();
        let hidden = self
            .tabs
            .iter()
            .map(|t| t.read(cx))
            .filter(|v| !layout.current().contains(v.account_key()))
            .map(Murmur::badge_count)
            .sum::<u64>();
        AccountBar
            .icon(cx, "switch-workspace", I::PanelsTopLeft, "Switch workspace")
            .small()
            .when(layout.current().id != ALL, |b| {
                b.child(
                    div()
                        .max_w(px(if compact { 92. } else { 160. }))
                        .truncate()
                        .child(layout.current().name.clone()),
                )
            })
            .when(hidden > 0, |b| {
                b.child(
                    div()
                        .text_xs()
                        .text_color(AccountBar.foreground(cx, cx.theme().link))
                        .child(format!("+{hidden}")),
                )
                .tooltip(format!("{hidden} unread outside this view"))
            })
            .dropdown_menu(move |mut menu, _, _| {
                for profile in layout.profiles() {
                    for group in profile.groups() {
                        let account = owner.clone();
                        let group_id = group.id.clone();
                        let glyph = if group.id == profile.group.id {
                            I::Layers
                        } else {
                            I::PanelTop
                        };
                        let name = if group.id == profile.group.id {
                            group.name.clone()
                        } else {
                            format!("    {}", group.name)
                        };
                        menu = menu.item(
                            PopupMenuItem::new(name)
                                .icon(glyph)
                                .checked(layout.current().id == group.id)
                                .on_click(move |_, w, cx| {
                                    let _ = account
                                        .update(cx, |v, cx| v.switch_workspace(&group_id, w, cx));
                                }),
                        );
                    }
                    menu = menu.separator();
                }
                let account = owner.clone();
                menu.item(
                    PopupMenuItem::new("Manage workspaces…")
                        .icon(I::Settings)
                        .on_click(move |_, w, cx| {
                            let _ = account.update(cx, |v, cx| v.open_editor(w, cx));
                        }),
                )
            })
    }

    fn account_label(&self, view: &Murmur) -> String {
        let title = if view.me.is_empty() {
            view.auth.bound.as_ref().map_or_else(
                || "Sign in".to_owned(),
                |user| format!("{} · {}", view.connection_label(), user.username),
            )
        } else if let Some(alias) = self.spaces.alias(view.account_key()) {
            alias.to_owned()
        } else {
            format!(
                "@{}  ·  {}",
                view.contacts.people.username(&view.me),
                view.host
            )
        };
        let count = view.badge_count();
        if count == 0 {
            title
        } else {
            format!("{title}  ·  {count}")
        }
    }

    pub(in crate::accounts) fn account_strip(
        &self,
        width: gpui_kit::Pixels,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let visible = self.visible(cx);
        if visible.len() < 2
            && self.spaces.layout.current().id == ALL
            && self.spaces.layout.profiles().len() == 1
            && self.spaces.layout.profile().views.is_empty()
        {
            return None;
        }
        let compact = width < px(680.);
        let max_label = (width - px(if compact { 210. } else { 310. })).clamp(px(68.), px(334.));
        Some(
            h_flex()
                .id("accounts")
                .w_full()
                .gap_1()
                .p_1()
                .bg(AccountBar.background(cx))
                .when(cfg!(target_os = "android"), Styled::pt_8)
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .id("account-list")
                        .overflow_x_scroll()
                        .gap_1()
                        .children(visible.iter().enumerate().map(|(index, &i)| {
                            let tab = &self.tabs[i];
                            let view = tab.read(cx);
                            let id = tab.entity_id();
                            Button::new(("account", id.as_u64()))
                                .max_w(px(360.))
                                .child(
                                    div()
                                        .max_w(max_label)
                                        .truncate()
                                        .child(self.account_label(view)),
                                )
                                .when(index < 9, |b| {
                                    b.tooltip(format!("{} · Ctrl+{}", view.host, index + 1))
                                })
                                .when(i == self.active, ButtonVariants::primary)
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    if let Some(i) = v.tabs.iter().position(|a| a.entity_id() == id)
                                    {
                                        v.select(i, w, cx);
                                        cx.notify();
                                    }
                                }))
                        })),
                )
                .when(self.spaces.layout.current().accounts.len() > 1, |d| {
                    d.child(self.tree_button(cx))
                })
                .child(self.workspace_button(compact, cx))
                .into_any_element(),
        )
    }
}
