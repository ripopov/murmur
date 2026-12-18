use crate::{
    AccountEvent, Murmur,
    status::status_label,
    theme::{
        Navigation::{Header, Sidebar},
        icon,
    },
};
use gpui_kit::{
    App, FontWeight, Pixels, SharedString, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use gpui_kit::{Focusable, component::Disableable};
use murmur_core::mentions::Filters;
use murmur_core::{
    Category, Collection, Command, Directory, Item, Membership, Organize, Section, Sort,
};

// Reserve enough room for both quick actions at larger UI font sizes.
// Use the same breakpoint in the read tracker and the actual sidebar.
pub fn width(rem: Pixels) -> Pixels {
    (rem * (270. / 16.)).max(px(270.))
}

pub fn compact(w: &Window) -> bool {
    crate::chrome::viewport(w).width < width(w.rem_size()) + (w.rem_size() * 24.).max(px(410.))
}

#[derive(Default, PartialEq, Eq)]
pub enum Popup {
    #[default]
    None,
    Teams,
    Account,
    NewCategory,
    Settings(String),
    Delete(String),
}
impl Murmur {
    pub fn organize(&self, action: Organize) {
        self.request(Command::Organize(self.team.clone(), action));
    }
    fn sections<'a>(&'a self, cx: &App) -> Vec<Section<'a>> {
        let mut sections = Category::with_people(
            &self.browser.groups,
            &self.channels,
            &self.browser.members,
            &self.filter.read(cx).value(),
            self.browser.unread,
            &self.channel,
            Some(&self.contacts.people),
        );
        for section in &mut sections {
            section.rows.retain(|row| {
                self.browser
                    .members
                    .get(&row.id)
                    .is_none_or(|m| m.peer != self.me)
            });
        }
        sections
    }
    fn local_match(&self, cx: &App) -> Option<&'static str> {
        let term = self.filter.read(cx).value().trim().to_lowercase();
        ["personal", "saved", "drafts", "recent mentions", "mentions"]
            .into_iter()
            .find(|name| *name == term)
    }
    pub fn saved_queries<'a>(&'a self, cx: &App) -> Vec<&'a murmur_core::SavedSearch> {
        let term = self.filter.read(cx).value().trim().to_lowercase();
        self.state
            .searches
            .entries()
            .iter()
            .filter(|r| {
                (r.team.is_empty() || r.team == self.team)
                    && (r.files.is_none() || self.file_search_enabled())
                    && (term.is_empty() || r.name.to_lowercase().contains(&term))
            })
            .collect()
    }
    pub fn saved_row(
        &self,
        i: usize,
        r: &murmur_core::SavedSearch,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = match &self.tools.feed.query {
            Some(Collection::Search(team, terms)) => {
                r.files.is_none() && team == &r.team && terms == &r.terms
            }
            Some(Collection::Files(team, terms, kind)) => {
                r.files == Some(*kind) && team == &r.team && terms == &r.terms
            }
            _ => false,
        };
        let row = r.clone();
        h_flex()
            .id(("sidebar-search", i))
            .w_full()
            .h(px(32.))
            .gap_2()
            .px_3()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .text_color(cx.theme().sidebar_foreground)
            .hover(|b| Sidebar.hover(b, cx))
            .when(selected, |b| crate::theme::Navigation::selected(b, cx))
            .child(
                Icon::new(if r.files.is_some() {
                    I::FolderOpen
                } else {
                    I::Search
                })
                .small(),
            )
            .child(div().truncate().child(r.name.clone()))
            .on_click(cx.listener(move |v, e, w, cx| {
                v.tab_click(e);
                v.run_query(&row, w, cx);
            }))
    }
    pub fn jump_first(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.browser.panel
            && self.local_match(cx).is_none()
            && (self.filter.read(cx).value().trim().is_empty() || self.saved_queries(cx).is_empty())
            && self.jump_combined(cx)
        {
            return;
        }
        if self.tab_view.picking
            && (self.local_match(cx).is_some()
                || !self.saved_queries(cx).is_empty()
                || self.sections(cx).iter().any(|s| !s.rows.is_empty()))
        {
            self.append_tab();
        }
        if self.browser.panel {
            self.directory(Directory::Browse(self.filter.read(cx).value().to_string()));
        } else if let Some(target) = self.local_match(cx) {
            self.filter.update(cx, |s, cx| s.set_value("", w, cx));
            match target {
                "personal" => self.personal(w, cx),
                "saved" => self.open_results(Collection::Saved, w, cx),
                "drafts" => self.show_drafts(w, cx),
                _ => self.open_results(Collection::Mentions(Filters::default()), w, cx),
            }
        } else if !self.filter.read(cx).value().trim().is_empty()
            && let Some(query) = self.saved_queries(cx).first().copied().cloned()
        {
            self.run_query(&query, w, cx);
        } else if let Some(item) = self
            .sections(cx)
            .into_iter()
            .flat_map(|s| s.rows)
            .next()
            .cloned()
        {
            self.navigate(&item, false, w, cx);
            if !cfg!(target_os = "android") {
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
        }
    }
    fn switcher(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let picture = self.team_image(&self.team, self.team_icons.version(&self.team), cx);
        let title = self
            .teams
            .iter()
            .find(|r| r.id == self.team)
            .map_or_else(|| "Murmur".to_owned(), |r| r.name.clone());
        h_flex()
            .h(px(if self.frame.standard { 54. } else { 48. }))
            .when_some(crate::theme::navigation_colors(cx), |d, _| {
                d.rounded_lg()
                    .bg(Header.background(cx))
                    .text_color(Header.foreground(cx, cx.theme().foreground))
            })
            .gap_1()
            .when(self.frame.standard, |d| d.px_4().rounded_none())
            .child(
                h_flex()
                    .id("switch-team")
                    .role(gpui_kit::Role::Button)
                    .aria_label(format!("Switch teams, {title}"))
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .rounded_md()
                    .py_1()
                    .px_1()
                    .cursor_pointer()
                    .hover(|d| Header.hover(d, cx))
                    .when(!self.frame.standard || picture.is_some(), |d| {
                        d.child(
                            h_flex()
                                .justify_center()
                                .rounded_lg()
                                .size(px(34.))
                                .flex_shrink_0()
                                .bg(cx.theme().primary)
                                .text_color(cx.theme().primary_foreground)
                                .overflow_hidden()
                                .when(picture.is_none(), |d| {
                                    d.child(Icon::new(I::AudioLines).with_size(px(23.)))
                                })
                                .when_some(picture, |d, image| {
                                    d.child(gpui_kit::img(image).size_full())
                                }),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_lg()
                            .when(self.frame.standard, Styled::text_base)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(Icon::new(I::ChevronDown).small())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.browser.popup = if v.browser.popup == Popup::Teams {
                            Popup::None
                        } else {
                            Popup::Teams
                        };
                        cx.notify();
                    })),
            )
            .when(!self.frame.standard, |d| {
                d.child(
                    Header
                        .icon(cx, "activity", I::Activity, "Activity (Ctrl+Shift+A)")
                        .small()
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(AccountEvent::Activity))),
                )
            })
            .child(
                Header
                    .icon(
                        cx,
                        "discover",
                        if self.browser.panel { I::X } else { I::Plus },
                        "Browse, create or join",
                    )
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.browser.popup = Popup::None;
                        v.browser.panel = !v.browser.panel;
                        if v.browser.panel {
                            v.directory(Directory::Browse(v.filter.read(cx).value().to_string()));
                        }
                        cx.notify();
                    })),
            )
    }
    fn team_names(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .gap_1()
            .rounded_lg()
            .bg(cx.theme().muted)
            .text_color(cx.theme().foreground)
            .p_2()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Switch team"),
            )
            .child(
                Button::new("choose-team")
                    .small()
                    .icon(I::Plus)
                    .label("Find or create a team")
                    .tooltip("Team directory (Ctrl+Shift+J)")
                    .on_click(cx.listener(|v, _, w, cx| v.choose_team(w, cx))),
            )
            .when(!self.team.is_empty(), |d| {
                d.child(
                    Button::new("manage-team")
                        .small()
                        .icon(I::Settings)
                        .label("Team settings")
                        .on_click(cx.listener(|v, _, w, cx| {
                            v.manage_team(crate::manage::Tab::Details, w, cx);
                        })),
                )
            })
            .when(
                self.config.enabled(murmur_core::Feature::GroupMentions),
                |d| {
                    d.child(
                        Button::new("user-groups")
                            .small()
                            .icon(I::Users)
                            .label("User groups")
                            .tooltip("User groups (Ctrl+Shift+G)")
                            .on_click(cx.listener(|v, _, w, cx| v.open_groups(w, cx))),
                    )
                },
            )
            .children(self.teams.iter().enumerate().map(|(i, row)| {
                let target = row.clone();
                Button::new(("team", i))
                    .when_some(
                        self.team_image(&row.id, self.team_icons.version(&row.id), cx),
                        |d, pic| d.child(gpui_kit::img(pic).size(px(20.)).rounded_md()),
                    )
                    .label(row.name.clone())
                    .ghost()
                    .when(self.team == row.id, ButtonVariants::primary)
                    .on_click(cx.listener(move |v, _, w, cx| v.navigate(&target, true, w, cx)))
            }))
    }
    pub fn room_title(&self, row: &Item) -> String {
        let Some(m) = self.browser.members.get(&row.id) else {
            return row.name.clone();
        };
        if m.peer == self.me {
            return "Personal".into();
        }
        self.contacts
            .people
            .get(&m.peer)
            .map_or_else(|| row.name.clone(), murmur_core::Profile::display)
    }
    fn personal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let item = self
            .channels
            .iter()
            .find(|row| {
                self.browser
                    .members
                    .get(&row.id)
                    .is_some_and(|m| m.peer == self.me)
            })
            .cloned();
        if let Some(item) = item {
            self.navigate(&item, false, w, cx);
        } else {
            self.notice = "Opening Personal…";
            self.directory(Directory::Direct(vec![self.me.clone()]));
        }
    }
    fn unread_label(&self, cx: &Context<Self>) -> String {
        let count = self.visible_unread(cx);
        if count == 0 {
            "Unread".into()
        } else if count > 99 {
            "Unread 99+".into()
        } else {
            format!("Unread {count}")
        }
    }
    fn filters(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let personal = self
            .browser
            .members
            .get(&self.channel)
            .is_some_and(|m| m.peer == self.me)
            && self.tools.feed.query.is_none()
            && !self.drafts.open
            && !self.inbox.open;
        let term = self.filter.read(cx).value().trim().to_lowercase();
        let matches = |label: &str| label.contains(&term);
        let saved = Sidebar
            .icon(
                cx,
                "saved-nav",
                I::Bookmark,
                "Saved messages (Ctrl+Shift+S)",
            )
            .small()
            .label("Saved")
            .when(
                matches!(self.tools.feed.query, Some(Collection::Saved)),
                ButtonVariants::primary,
            )
            .on_click(cx.listener(|v, e, w, cx| {
                v.tab_click(e);
                v.open_results(Collection::Saved, w, cx);
            }));
        let notes = Sidebar
            .icon(
                cx,
                "personal",
                I::NotebookPen,
                "Personal notes (Ctrl+Shift+Y)",
            )
            .small()
            .when(!self.frame.standard || !term.is_empty(), |d| {
                d.label("Personal")
            })
            .when(personal, ButtonVariants::primary)
            .on_click(cx.listener(|v, e, w, cx| {
                v.tab_click(e);
                v.personal(w, cx);
            }));
        let mentions = Sidebar
            .icon(cx, "mentions", I::AtSign, "Recent mentions (Ctrl+Shift+M)")
            .small()
            .label("Mentions")
            .when(
                matches!(self.tools.feed.query, Some(Collection::Mentions(_))),
                ButtonVariants::primary,
            )
            .on_click(cx.listener(|v, e, w, cx| {
                v.tab_click(e);
                v.open_results(Collection::Mentions(Filters::default()), w, cx);
            }));
        if self.frame.standard && term.is_empty() {
            return h_flex()
                .px_3()
                .gap_1()
                .when(self.inbox.collapsed, |d| d.child(self.threads_button(cx)))
                .child(self.drafts_button(cx))
                .child(div().flex_1())
                .child(notes)
                .child(Self::add_category_button(cx))
                .into_any_element();
        }
        v_flex()
            .gap_1()
            .text_sm()
            .when(matches("personal") || matches("saved"), |d| {
                d.child(
                    h_flex()
                        .gap_1()
                        .when(matches("personal"), |d| d.child(notes.flex_1()))
                        .when(matches("saved"), |d| d.child(saved.flex_1())),
                )
            })
            .when(matches("drafts") || matches("recent mentions"), |d| {
                d.child(
                    h_flex()
                        .gap_1()
                        .when(matches("drafts"), |d| {
                            d.child(self.drafts_button(cx).flex_1())
                        })
                        .when(matches("recent mentions"), |d| d.child(mentions.flex_1())),
                )
            })
            .child(self.filter_tools(cx))
            .into_any_element()
    }
    fn filter_tools(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .child(self.unread_button(cx))
            .child(div().flex_1())
            .when(self.inbox.collapsed, |d| d.child(self.threads_button(cx)))
            .child(Self::add_category_button(cx))
    }
    fn unread_button(&self, cx: &Context<Self>) -> Button {
        let unread = self.unread_label(cx);
        Sidebar
            .icon(
                cx,
                "unread",
                if self.frame.standard {
                    I::ListFilter
                } else {
                    I::Inbox
                },
                "Unread only (Ctrl+Shift+U)",
            )
            .small()
            .map(|d| {
                if self.frame.standard {
                    if let Some(count) = unread.strip_prefix("Unread ") {
                        d.label(count.to_string())
                    } else {
                        d
                    }
                } else {
                    d.label(unread)
                }
            })
            .when(self.browser.unread, ButtonVariants::primary)
            .on_click(cx.listener(|v, _, _, cx| {
                v.browser.unread = !v.browser.unread;
                cx.notify();
            }))
    }
    fn add_category_button(cx: &Context<Self>) -> Button {
        Sidebar
            .icon(cx, "make-category", I::FolderPlus, "Create a category")
            .small()
            .on_click(cx.listener(|v, _, w, cx| {
                v.browser.popup = if v.browser.popup == Popup::NewCategory {
                    Popup::None
                } else {
                    Popup::NewCategory
                };
                v.category
                    .update(cx, |field, cx| field.set_value("", w, cx));
                cx.notify();
            }))
    }
    fn notification_actions(cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .child(
                Button::new("notification-settings")
                    .flex_1()
                    .ghost()
                    .icon(I::Bell)
                    .label("Notifications")
                    .tooltip("Notification settings (Ctrl+,)")
                    .on_click(cx.listener(|v, _, w, cx| v.notification_form(false, w, cx))),
            )
            .child(
                icon(
                    "network-settings",
                    I::Globe,
                    "Connection settings (Ctrl+Alt+W)",
                )
                .on_click(cx.listener(|v, _, w, cx| v.connection_settings(w, cx))),
            )
    }
    pub(crate) fn account_actions(cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .gap_1()
            .rounded_lg()
            .p_2()
            .bg(cx.theme().muted)
            .text_color(cx.theme().foreground)
            .child(
                Button::new("account-security")
                    .ghost()
                    .icon(I::ShieldCheck)
                    .label("Account security")
                    .tooltip("Account security (Ctrl+Alt+S)")
                    .on_click(cx.listener(|v, _, w, cx| v.open_security(w, cx))),
            )
            .child(Self::notification_actions(cx))
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("appearance")
                            .flex_1()
                            .ghost()
                            .icon(I::Palette)
                            .label("Appearance")
                            .tooltip("Appearance (Ctrl+Alt+A)")
                            .on_click(cx.listener(|v, _, w, cx| v.open_appearance(w, cx))),
                    )
                    .child(
                        icon(
                            "theme",
                            if cx.theme().is_dark() {
                                I::Sun
                            } else {
                                I::Moon
                            },
                            if cx.theme().is_dark() {
                                "Use light theme"
                            } else {
                                "Use dark theme"
                            },
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.toggle_appearance(cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("add")
                            .flex_1()
                            .ghost()
                            .icon(I::UserPlus)
                            .label("Add account")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.browser.popup = Popup::None;
                                cx.emit(AccountEvent::Add);
                                cx.notify();
                            })),
                    )
                    .child(
                        icon(
                            "workspaces",
                            I::PanelsTopLeft,
                            "Manage workspaces (Ctrl+Shift+L)",
                        )
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.browser.popup = Popup::None;
                            cx.emit(AccountEvent::Workspaces);
                        })),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("logout")
                            .flex_1()
                            .ghost()
                            .icon(I::LogOut)
                            .label("Sign out")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.save(cx);
                                v.request(Command::Logout);
                                v.notice = "Signing out…";
                                cx.notify();
                            })),
                    )
                    .child(
                        icon("quit", I::Power, "Quit Murmur (Ctrl+Shift+Q)")
                            .on_click(|_, _, cx| cx.quit()),
                    ),
            )
    }
    fn navigation_rows(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        if self.browser.popup == Popup::None
            && !self.browser.panel
            && let Some(view) = self.combined_list(compact, cx)
        {
            return view;
        }
        let sections = self.sections(cx);
        let queries = self.saved_queries(cx);
        let empty = queries.is_empty() && sections.iter().all(|s| s.rows.is_empty());
        v_flex()
            .id("navigation")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .when(self.browser.popup == Popup::Teams, |d| {
                d.child(self.team_names(cx))
            })
            .when(self.browser.popup == Popup::NewCategory, |d| {
                d.child(self.new_category(cx))
            })
            .when(self.browser.panel, |d| d.child(self.directory_panel(cx)))
            .when(!self.browser.panel, |d| {
                d.when(!queries.is_empty(), |d| {
                    d.child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .px_2()
                                    .text_xs()
                                    .text_color(Sidebar.foreground(cx, cx.theme().muted_foreground))
                                    .child("Saved queries"),
                            )
                            .children(
                                queries
                                    .iter()
                                    .enumerate()
                                    .map(|(i, row)| self.saved_row(i, row, cx)),
                            ),
                    )
                })
                .when(empty, |d| {
                    d.child(
                        div()
                            .text_sm()
                            .text_color(Sidebar.foreground(cx, cx.theme().muted_foreground))
                            .p_2()
                            .child(if self.browser.unread {
                                "You’re all caught up"
                            } else if self.channels.is_empty() {
                                "No conversations"
                            } else {
                                "No visible matches"
                            }),
                    )
                })
                .children(
                    sections
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| {
                            s.group.kind != "favorites" || !s.rows.is_empty() || s.group.collapsed
                        })
                        .map(|(i, s)| self.section(s, i, compact, cx)),
                )
            })
            .into_any_element()
    }
    pub fn sidebar(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .w(width(cx.theme().font_size))
            .when(compact, Styled::w_full)
            .h_full()
            .flex_shrink_0()
            .bg(cx.theme().sidebar)
            .text_color(Sidebar.foreground(cx, cx.theme().foreground))
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .px_3()
            .py_2()
            .gap_2()
            .when(self.frame.standard, Styled::p_0)
            .child(self.switcher(cx))
            .when(self.tab_view.picking, |d| d.child(Self::tab_picker(cx)))
            .child(
                h_flex()
                    .when(self.frame.standard, |d| {
                        d.px_4().gap_1().child(self.unread_button(cx))
                    })
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.filter)
                                .when(crate::theme::navigation_colors(cx).is_some(), |i| {
                                    i.bg(cx.theme().background)
                                })
                                .prefix(Icon::new(I::Search).small())
                                .cleanable(true)
                                .aria_label("Find channels")
                                .when(self.frame.standard, Sizable::small),
                        ),
                    ),
            )
            .when(!self.browser.panel, |d| d.child(self.filters(cx)))
            .child(self.navigation_rows(compact, cx))
            .when(self.network.waiting(), |d| {
                d.child(self.connection_status(cx))
            })
            .when(
                !self.frame.standard && self.browser.popup == Popup::Account,
                |d| d.child(Self::account_actions(cx)),
            )
            .when(
                compact && !self.notice.is_empty() && !self.browser.panel,
                |d| d.child(div().text_sm().child(self.notice)),
            )
            .when(!self.frame.standard, |d| {
                d.child(
                    h_flex()
                        .gap_1()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .pt_2()
                        .child(div().min_w_0().flex_1().child(self.identity(cx)))
                        .child(
                            Sidebar
                                .icon(cx, "account-menu", I::Settings, "Account and appearance")
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.browser.popup = if v.browser.popup == Popup::Account {
                                        Popup::None
                                    } else {
                                        Popup::Account
                                    };
                                    cx.notify();
                                })),
                        ),
                )
            })
    }
    fn category_title(g: &Category) -> &str {
        if g.name.is_empty() {
            match g.kind.as_str() {
                "favorites" => "Favorites",
                "channels" => "Channels",
                "direct_messages" => "Direct messages",
                _ => "Other",
            }
        } else {
            &g.name
        }
    }
    fn browse_category(g: &Category, index: usize, cx: &Context<Self>) -> Button {
        let chat = g.kind == "direct_messages";
        let tip = if chat {
            "Direct or group messages (Ctrl+N)"
        } else {
            "Browse all channels (Ctrl+Shift+B)"
        };

        Sidebar
            .icon(cx, ("section-browse", index), I::Plus, tip)
            .small()
            .on_click(cx.listener(move |v, _, w, cx| {
                if chat {
                    v.browse_chats(w, cx);
                } else {
                    v.browse_channels(w, cx);
                }
            }))
    }
    fn section(
        &self,
        s: &Section<'_>,
        index: usize,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let g = s.group;
        let id = g.id.clone();
        let collapsed = g.collapsed;
        let menu = matches!(&self.browser.popup,Popup::Settings(v)|Popup::Delete(v) if *v==id);
        let title = Self::category_title(g);
        let title = if self.frame.standard {
            title.to_uppercase()
        } else {
            title.into()
        };
        v_flex()
            .gap_0p5()
            .when(self.frame.standard, Styled::gap_0)
            .child(
                h_flex()
                    .when(self.frame.standard, Styled::px_2)
                    .gap_1()
                    .text_color(Sidebar.foreground(cx, cx.theme().muted_foreground))
                    .child(
                        h_flex()
                            .id(("section", index))
                            .cursor_pointer()
                            .flex_1()
                            .min_w_0()
                            .h(px(if compact { 40. } else { 30. })
                                .max(cx.theme().font_size * 1.875))
                            .px_1()
                            .gap_1()
                            .rounded_md()
                            .hover(|d| Sidebar.hover(d, cx))
                            .child(
                                Icon::new(if collapsed {
                                    I::ChevronRight
                                } else {
                                    I::ChevronDown
                                })
                                .with_size(px(14.)),
                            )
                            .when(g.kind == "favorites", |d| {
                                d.child(Icon::new(I::Star).with_size(px(14.)))
                            })
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .when(self.frame.standard, Styled::text_xs)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .when(g.muted, |d| d.child(Icon::new(I::BellOff).small()))
                            .on_click(cx.listener(move |v, _, _, _| {
                                if !id.is_empty() {
                                    v.organize(Organize::Collapse(id.clone(), !collapsed));
                                }
                            })),
                    )
                    .when(
                        matches!(g.kind.as_str(), "channels" | "direct_messages"),
                        |d| d.child(Self::browse_category(g, index, cx)),
                    )
                    .when(!g.id.is_empty(), |d| {
                        let cat = g.clone();
                        d.child(
                            Sidebar
                                .icon(
                                    cx,
                                    ("section-options", index),
                                    I::Ellipsis,
                                    "Category options",
                                )
                                .small()
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    v.browser.popup = if menu {
                                        Popup::None
                                    } else {
                                        Popup::Settings(cat.id.clone())
                                    };
                                    v.category
                                        .update(cx, |f, cx| f.set_value(cat.name.clone(), w, cx));
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .when(menu, |d| d.child(self.category_controls(g, cx)))
            .children(s.rows.iter().map(|row| self.choice(row, compact, cx)))
    }
    fn choice(&self, row: &Item, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let m = &self.browser.members[&row.id];
        let room = row.clone();
        let middle = room.clone();
        let target = room.clone();
        let owner = cx.weak_entity();
        self.room_tile(row, compact, true, "", cx)
            .on_click(cx.listener(move |v, e, w, cx| {
                v.tab_click(e);
                v.navigate(&room, false, w, cx);
            }))
            .on_mouse_down(
                gpui_kit::MouseButton::Middle,
                cx.listener(move |v, _, w, cx| v.open_tab(&middle, w, cx)),
            )
            .context_menu(Self::channel_menu(row, m, move |visit, w, cx| {
                let _ = owner.update(cx, |v, cx| {
                    if v.browser.members.contains_key(&target.id) {
                        match visit {
                            crate::accounts::Visit::Open(_) => v.open_tab(&target, w, cx),
                            crate::accounts::Visit::Close => v.hide_direct(&target.id),
                            crate::accounts::Visit::Edit(op) => v.directory(op),
                        }
                    }
                });
            }))
    }
    fn room_color(m: &Membership, cx: &App) -> gpui_kit::Hsla {
        let remote = crate::theme::navigation_colors(cx);
        if m.attention() {
            remote.map_or(cx.theme().foreground, |p| {
                crate::theme::color(p.sidebar_unread_text.readable_on(p.sidebar_bg))
            })
        } else if m.muted {
            remote.map_or(cx.theme().muted_foreground, |p| {
                crate::theme::color(
                    p.sidebar_text
                        .mix(p.sidebar_bg, 0.25)
                        .readable_on(p.sidebar_bg),
                )
            })
        } else {
            cx.theme().sidebar_foreground
        }
    }
    pub fn room_tile(
        &self,
        row: &Item,
        compact: bool,
        active: bool,
        source: &str,
        cx: &App,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let m = &self.browser.members[&row.id];
        let selected = active
            && self.tools.feed.query.is_none()
            && row.id == self.channel
            && !self.drafts.open
            && !self.inbox.open;
        let pending = self.state.has_draft(&row.id);
        let remote = crate::theme::navigation_colors(cx);
        let normal = Self::room_color(m, cx);
        let profile = self.contacts.people.get(&m.peer);
        let title = self.room_title(row);
        let status = profile
            .filter(|p| p.status.active())
            .map(|p| status_label(&p.status));
        h_flex()
            .id(SharedString::from(format!(
                "room-{}-{}",
                self.account_key, row.id
            )))
            .h(px(if compact { 48. } else { 36. }).max(cx.theme().font_size * 2.25))
            .gap_2()
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .text_color(normal)
            .when(self.frame.standard && source.is_empty(), |d| {
                d.rounded_none()
                    .px_6()
                    .h(px(32.).max(cx.theme().font_size * 2.))
                    .when(selected, |d| {
                        d.border_l_2().border_color(cx.theme().primary)
                    })
            })
            .when(selected, |d| {
                crate::theme::Navigation::selected(d, cx).when_some(remote, |d, p| {
                    d.border_l_2()
                        .border_color(crate::theme::color(p.sidebar_text_active_border))
                })
            })
            .hover(|d| {
                d.bg(remote.map_or(cx.theme().accent, |p| {
                    crate::theme::color(p.sidebar_text_hover_bg)
                }))
                .text_color(remote.map_or(cx.theme().accent_foreground, |p| {
                    crate::theme::color(p.sidebar_text.readable_on(p.sidebar_text_hover_bg))
                }))
            })
            .when(!m.peer.is_empty(), |d| {
                d.child(self.avatar(&m.peer, 24., cx))
            })
            .when(m.peer.is_empty(), |d| {
                d.child(
                    Icon::new(match m.kind.as_str() {
                        "G" => I::Users,
                        "P" => I::Lock,
                        _ if self.frame.standard => I::Globe,
                        _ => I::Hash,
                    })
                    .with_size(px(17.)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(m.attention() || selected, |d| {
                        d.font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(title),
            )
            .when_some(profile.and_then(|p| p.role.label()), |d, label| {
                d.child(crate::profiles::role_badge(label, cx))
            })
            .when(!source.is_empty(), |d| {
                d.child(
                    div()
                        .text_xs()
                        .when(crate::theme::navigation_colors(cx).is_none(), |d| {
                            d.text_color(cx.theme().muted_foreground)
                        })
                        .max_w(px(86.))
                        .truncate()
                        .child(source.to_owned()),
                )
            })
            .when_some(status, |d, value| {
                d.tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(value.clone()).build(w, cx)
                })
            })
            .when(pending, |d| {
                d.child(Icon::new(I::Pencil).with_size(px(14.)))
            })
            .when(m.muted, |d| {
                d.child(Icon::new(I::BellOff).with_size(px(15.)))
            })
            .when(m.attention(), |d| d.child(Self::unread_badge(m, cx)))
    }
    pub fn channel_menu<F: Fn(crate::accounts::Visit, &mut Window, &mut App) + Clone + 'static>(
        room: &Item,
        m: &Membership,
        run: F,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + use<F> {
        let id = room.id.clone();
        let (favorite, muted, direct) = (m.favorite, m.muted, m.direct());
        move |menu, _, _| {
            let open = run.clone();
            let item = |title: &'static str, icon: I, action: Directory| {
                let edit = run.clone();
                PopupMenuItem::new(title)
                    .icon(icon)
                    .on_click(move |_, w, cx| {
                        edit(crate::accounts::Visit::Edit(action.clone()), w, cx);
                    })
            };
            menu.item(
                PopupMenuItem::new("Open in new tab")
                    .icon(I::SquarePlus)
                    .on_click(move |_, w, cx| open(crate::accounts::Visit::Open(true), w, cx)),
            )
            .separator()
            .item(item(
                if favorite {
                    "Remove favorite"
                } else {
                    "Add favorite"
                },
                I::Star,
                Directory::Favorite(id.clone(), !favorite, direct),
            ))
            .item(item(
                if muted { "Unmute" } else { "Mute" },
                if muted { I::Bell } else { I::BellOff },
                Directory::Mute(id.clone(), !muted),
            ))
            .when(direct, |menu| {
                let close = run.clone();
                menu.separator().item(
                    PopupMenuItem::new("Close conversation")
                        .icon(I::X)
                        .on_click(move |_, w, cx| close(crate::accounts::Visit::Close, w, cx)),
                )
            })
        }
    }
    fn unread_badge(m: &Membership, cx: &App) -> impl IntoElement + use<> {
        let label = if m.mentions > 0 {
            format!("@{}", m.mentions)
        } else {
            m.unread.to_string()
        };
        div()
            .rounded_full()
            .px_1p5()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .bg(if m.mentions > 0 {
                crate::theme::navigation_colors(cx)
                    .map_or(cx.theme().primary, |p| crate::theme::color(p.mention_bg))
            } else {
                cx.theme().accent
            })
            .text_color(if m.mentions > 0 {
                crate::theme::navigation_colors(cx).map_or(cx.theme().primary_foreground, |p| {
                    crate::theme::color(p.mention_color.readable_on(p.mention_bg))
                })
            } else {
                cx.theme().accent_foreground
            })
            .child(label)
    }
    fn category_field(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let amount = self.category.read(cx).value().encode_utf16().count();
        v_flex()
            .gap_1()
            .child(Input::new(&self.category))
            .when(amount > 22, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(format!("-{}   ·   Maximum 22 characters", amount - 22)),
                )
            })
    }
    fn valid_category(&self, cx: &App) -> bool {
        let text = self.category.read(cx).value();
        !text.trim().is_empty() && text.encode_utf16().count() <= 22
    }
    fn new_category(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .p_2()
            .rounded_md()
            .bg(cx.theme().muted)
            .text_color(cx.theme().foreground)
            .gap_2()
            .child(self.category_field(cx))
            .child(
                Button::new("category-create")
                    .disabled(!self.valid_category(cx))
                    .primary()
                    .label("Create category")
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.organize(Organize::Create(v.category.read(cx).value().to_string()));
                        v.browser.popup = Popup::None;
                        cx.notify();
                    })),
            )
    }
    fn group_action(label: &'static str, action: Organize, cx: &Context<Self>) -> Button {
        Button::new(label)
            .small()
            .label(label)
            .on_click(cx.listener(move |v, _, _, _| v.organize(action.clone())))
    }
    fn direct_limit(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex().gap_1().child("Recent direct messages").child(
            h_flex()
                .gap_1()
                .flex_wrap()
                .children(murmur_core::direct::LIMITS.into_iter().map(|limit| {
                    Button::new(("direct-limit", limit))
                        .small()
                        .label(limit.to_string())
                        .when(self.directs.limit() == limit, ButtonVariants::primary)
                        .on_click(
                            cx.listener(move |v, _, _, _| v.request(Command::DirectLimit(limit))),
                        )
                })),
        )
    }
    fn category_controls(&self, g: &Category, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = g.id.clone();

        let current = self.browser.members.get(&self.channel);
        let contains = g.channels.contains(&self.channel);
        let allowed = current.is_some_and(|m| match g.kind.as_str() {
            "direct_messages" => m.direct(),
            "channels" => !m.direct(),
            "managed" => false,
            _ => true,
        });
        v_flex()
            .bg(cx.theme().muted)
            .text_color(cx.theme().foreground)
            .p_2()
            .gap_2()
            .rounded_md()
            .text_sm()
            .when(g.kind == "direct_messages", |d| {
                d.child(self.direct_limit(cx))
            })
            .child("Sort by")
            .child(
                h_flex().flex_wrap().gap_1().children(
                    [
                        ("Name", Sort::Alphabetical),
                        ("Recent", Sort::Recent),
                        ("Manual", Sort::Manual),
                    ]
                    .into_iter()
                    .map(|(label, sort)| {
                        Self::group_action(label, Organize::Sort(id.clone(), sort), cx).when(
                            g.sorting == sort
                                || (g.sorting == Sort::Default
                                    && sort
                                        == if g.kind == "direct_messages" {
                                            Sort::Recent
                                        } else {
                                            Sort::Manual
                                        }),
                            ButtonVariants::primary,
                        )
                    }),
                ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(Self::group_action(
                        "Move up",
                        Organize::Shift(id.clone(), true),
                        cx,
                    ))
                    .child(Self::group_action(
                        "Move down",
                        Organize::Shift(id.clone(), false),
                        cx,
                    )),
            )
            .when(allowed && !contains, |d| {
                d.child(Self::group_action(
                    "Move current chat here",
                    Organize::Move(self.channel.clone(), id.clone()),
                    cx,
                ))
            })
            .when(allowed && contains, |d| {
                d.child("Move current chat").child(
                    h_flex()
                        .gap_1()
                        .child(Self::group_action(
                            "Up",
                            Organize::ShiftChannel(id.clone(), self.channel.clone(), true),
                            cx,
                        ))
                        .child(Self::group_action(
                            "Down",
                            Organize::ShiftChannel(id.clone(), self.channel.clone(), false),
                            cx,
                        )),
                )
            })
            .when(g.kind == "custom", |d| d.child(self.custom_controls(g, cx)))
    }
    fn custom_controls(&self, g: &Category, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = g.id.clone();
        let confirm = id.clone();
        v_flex()
            .gap_1()
            .child(Self::group_action(
                if g.muted {
                    "Unmute category"
                } else {
                    "Mute category"
                },
                Organize::Mute(id.clone(), !g.muted),
                cx,
            ))
            .child(self.category_field(cx))
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .child(
                        Button::new("rename")
                            .disabled(
                                !self.valid_category(cx)
                                    || self.category.read(cx).value().as_str() == g.name,
                            )
                            .small()
                            .label("Rename")
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.organize(Organize::Rename(
                                    id.clone(),
                                    v.category.read(cx).value().to_string(),
                                ));
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("delete-category")
                            .small()
                            .label(if matches!(self.browser.popup, Popup::Delete(_)) {
                                "Confirm delete"
                            } else {
                                "Delete"
                            })
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if matches!(v.browser.popup, Popup::Delete(_)) {
                                    v.organize(Organize::Delete(confirm.clone()));
                                    v.browser.popup = Popup::None;
                                } else {
                                    v.browser.popup = Popup::Delete(confirm.clone());
                                }
                                cx.notify();
                            })),
                    ),
            )
    }
}
impl Murmur {
    fn step_channel(&mut self, back: bool, unread: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.step_combined(back, unread, cx) {
            return;
        }
        let rows: Vec<_> = Category::sections(
            &self.browser.groups,
            &self.channels,
            &self.browser.members,
            "",
            false,
            &self.channel,
        )
        .into_iter()
        .flat_map(|s| s.rows)
        .collect();
        if rows.is_empty() {
            return;
        }
        let current = rows
            .iter()
            .position(|r| r.id == self.channel)
            .unwrap_or_default();
        let next = (1..=rows.len())
            .map(|offset| {
                let delta = if back { rows.len() - offset } else { offset };
                rows[(current + delta) % rows.len()]
            })
            .find(|r| !unread || self.browser.members[&r.id].attention())
            .cloned();
        if let Some(row) = next {
            self.navigate(&row, false, w, cx);
        }
    }
    fn handled_by_panel(
        &mut self,
        e: &gpui_kit::KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.me.is_empty() {
            self.auth_key(e, w, cx);
            return true;
        }
        if self.dialog_open() {
            self.dialog_key(e, w, cx);
            return true;
        }
        if self.burn_key(e, w, cx) {
            return true;
        }
        if self.notifications.is_some() {
            self.notification_key(e, w, cx);
            return true;
        }
        if self.gallery.visible(w) {
            self.gallery_key(e, w, cx);
            return true;
        }
        if self.bookmarks.open {
            self.bookmark_key(e, w, cx);
            return true;
        }
        if self.network.panel.is_some() {
            self.connection_key(e, w, cx);
            return true;
        }
        if self.appearance.is_some() {
            self.appearance_key(e, w, cx);
            return true;
        }
        if self.security.is_some() {
            self.security_key(e, w, cx);
            return true;
        }
        if self.groups.is_some() {
            self.group_key(e, w, cx);
            return true;
        }
        if self.archive.is_some() {
            self.archive_key(e, w, cx);
            return true;
        }
        if self.chat_picker.is_some() {
            self.chat_picker_key(e, w, cx);
            return true;
        }
        if self.discovery.is_some() {
            self.discover_key(e, w, cx);
            return true;
        }
        if self.team_picker.is_some() {
            self.team_key(e, w, cx);
            return true;
        }
        if self.manage.is_some() {
            self.manage_key(e, w, cx);
            return true;
        }
        if self.schedule.form.is_some() {
            self.schedule_key(e, w, cx);
            return true;
        }
        if self.tools.forward.is_some() {
            self.forward_key(e, w, cx);
            return true;
        }
        if self.transfer_key(e, w, cx) || self.voice_key(e, w, cx) {
            return true;
        }
        if self.search_key(e, w, cx)
            || self.pane_shortcut(e, w, cx)
            || self.composer_shortcut(e, w, cx)
            || self.tab_key(e, w, cx)
        {
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return true;
        }
        false
    }
    fn workspace_shortcut(
        &mut self,
        e: &gpui_kit::KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "g" if m.control && m.shift && self.groups_enabled() => self.open_groups(w, cx),
            "b" if m.control && m.shift => self.browse_channels(w, cx),
            "k" if m.control && m.shift => self.browse_chats(w, cx),
            "n" if m.control && !m.alt => self.browse_chats(w, cx),
            "j" if m.control && m.shift => self.choose_team(w, cx),
            "j" if m.control => self.toggle_transfers(w, cx),
            "i" if m.control && m.shift => self.manage_channel(crate::manage::Tab::Details, w, cx),
            "i" if m.control && m.alt => self.manage_team(crate::manage::Tab::Details, w, cx),
            "a" if m.control && m.shift => cx.emit(AccountEvent::Activity),
            "d" if m.control && m.shift => self.show_drafts(w, cx),
            "y" if m.control && m.shift => self.personal(w, cx),
            "m" if m.control && m.shift => {
                self.open_results(Collection::Mentions(Filters::default()), w, cx);
            }
            "s" if m.control && m.shift => self.open_results(Collection::Saved, w, cx),
            "f5" => self.reload_conversation(),
            _ => return false,
        }
        true
    }
    pub fn shortcut(
        &mut self,
        e: &gpui_kit::KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handled_by_panel(e, w, cx) {
            return;
        }
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        match key {
            "a" if m.control && m.alt => self.open_appearance(w, cx),
            "w" if m.control && m.alt => self.connection_settings(w, cx),
            "l" if m.control && m.alt => self.toggle_workspace(cx),
            "," | "comma" if m.control => self.notification_form(false, w, cx),
            "r" if m.control && m.alt && self.can_burn() && self.chat_visible(w) => {
                self.compose_burn(w, cx);
            }
            "b" if m.control && m.alt && self.bookmarks_available() => {
                self.show_bookmarks(0, w, cx);
            }
            "h" if m.control && m.alt => self.hide_direct(&self.channel.clone()),
            "s" if m.control && m.alt => self.open_security(w, cx),
            "n" if m.control && m.alt => self.notification_form(true, w, cx),
            "f5" if self.drafts.open && self.schedule.open => self.refresh_scheduled(),
            "enter" | "return"
                if m.control
                    && m.shift
                    && self.config.enabled(murmur_core::Feature::Scheduled)
                    && self.composer.read(cx).focus_handle(cx).is_focused(w) =>
            {
                self.schedule_new(&self.slot(), w, cx);
            }
            "f5" if self.drafts.open => self.sync_drafts(),
            _ if self.workspace_shortcut(e, w, cx) => {}
            "k" if m.control => {
                self.tab_view.picking = false;
                self.navigation = true;
                self.browser.panel = false;
                self.browser.unread = false;
                self.browser.popup = Popup::None;
                self.filter.read(cx).focus_handle(cx).focus(w, cx);
            }
            "f" if m.control && m.shift && self.file_search_enabled() => self.channel_files(w, cx),
            "f" if m.control => {
                self.navigation = false;
                self.contacts.close();
                self.inbox.open = false;
                self.open_search(w, cx);
            }
            "t" if m.control && m.shift && self.inbox.collapsed => self.show_threads(),
            "up" | "down" if m.alt => self.step_channel(key == "up", m.shift, w, cx),
            "u" if m.control && m.shift => {
                self.navigation = true;
                self.browser.unread = !self.browser.unread;
            }
            "escape" => {
                if self.browser.popup != Popup::None {
                    self.browser.popup = Popup::None;
                } else if self.browser.panel {
                    self.browser.panel = false;
                } else if self.contacts.open() {
                    self.contacts.close();
                } else if self.drafts.open {
                    self.close_drafts(w, cx);
                } else if !self.tools.menu.is_empty() {
                    self.tools.menu.clear();
                    self.scroll.invalidate();
                } else if self.tools.reminder.take().is_some() || self.tools.priority {
                    self.tools.priority = false;
                    self.composer.read(cx).focus_handle(cx).focus(w, cx);
                } else if self.tools.selection.take().is_some() {
                    gpui_kit::base::TextSelection::clear(w, cx);
                    self.scroll.invalidate();
                } else if self.tools.edit.is_some() {
                    self.cancel_edit(w, cx);
                } else if self.tools.feed.query.is_some() && self.mentions.editing() {
                    self.mentions.close();
                } else if self.tools.feed.query.is_some() || self.shelf != crate::chat::Shelf::None
                {
                    self.hide_shelf(w, cx);
                } else if self.inbox.open {
                    self.inbox.open = false;
                } else if !self.reply.is_empty() {
                    self.leave_thread(w, cx);
                } else {
                    self.filter.update(cx, |v, cx| v.set_value("", w, cx));
                    self.navigation = false;
                    self.composer.read(cx).focus_handle(cx).focus(w, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }
}
