use crate::Murmur;
use gpui_kit::{
    FontWeight, SharedString, Window,
    component::{ActiveTheme, Sizable, button::Button, h_flex, v_flex},
    div,
    prelude::*,
};
use murmur_core::{Category, Command, Directory, Event, Item, Memberships, Organize};

#[derive(Default)]
pub struct Browser {
    pub members: Memberships,
    pub groups: Vec<Category>,
    pub popup: crate::sidebar::Popup,
    pub panel: bool,
    pub unread: bool,
    query: Option<Directory>,
    results: Vec<Item>,
    pub selected: Vec<Item>,
    pub loaded: bool,
    pub opening: Option<String>,
}

impl Browser {
    fn updated(&mut self, action: Directory) {
        match action {
            Directory::Favorite(id, on, _) => {
                if let Some(row) = self.members.get_mut(&id) {
                    row.favorite = on;
                }
            }
            Directory::Mute(id, on) => {
                if let Some(row) = self.members.get_mut(&id) {
                    row.muted = on;
                }
            }
            Directory::Read(ids) => {
                for id in ids {
                    if let Some(row) = self.members.get_mut(&id) {
                        row.unread = 0;
                        row.mentions = 0;
                    }
                }
            }
            _ => {}
        }
    }
}
impl Murmur {
    fn membership_event(&mut self, event: Event) {
        match event {
            Event::Activity(post) if !self.team.is_empty() => {
                let channel = post.channel;
                if self.browser.members.contains_key(&channel) {
                    self.request(Command::Unread(channel));
                } else {
                    self.request(Command::Channels(self.access_revision, self.team.clone()));
                }
            }
            Event::Member(id, muted, at, alerts) => {
                if let Some(m) = self.browser.members.get_mut(&id) {
                    m.alerts = alerts;
                    m.muted = muted;
                    if let Some(at) = at
                        && at > m.last_viewed
                    {
                        m.last_viewed = at;
                        self.request(Command::Unread(id));
                    }
                }
            }
            Event::UnreadFrom(id, at) => {
                if let Some(m) = self.browser.members.get_mut(&id) {
                    if id == self.channel && self.reply.is_empty() && at < m.last_viewed {
                        let visible = self.scroll.edges();
                        self.scroll
                            .reading
                            .remote(at, &self.timeline.rows, &visible);
                        self.scroll.invalidate();
                    }
                    m.last_viewed = at;
                    self.request(Command::Unread(id));
                }
            }
            Event::Counts(id, count, mentions) => {
                if count == 0 && mentions == 0 && self.state.rewound.remove(&id) {
                    self.persist();
                }
                if let Some(row) = self.browser.members.get_mut(&id) {
                    row.unread = count;
                    row.mentions = mentions;
                    if row.direct() {
                        self.sort_directs();
                    }
                }
            }
            _ => {}
        }
    }
    fn install_channels(
        &mut self,
        team: &str,
        rows: Vec<Item>,
        members: Memberships,
        groups: Vec<Category>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.browser.members.contains_key(&self.channel) && !members.contains_key(&self.channel)
        {
            self.drop_access(
                &murmur_core::manage::Scope::Channel(self.channel.clone()),
                w,
                cx,
            );
        }
        self.state.retain_rooms(team, &members);
        self.browser.groups = groups;
        self.load_profiles(
            members
                .values()
                .filter(|m| !m.peer.is_empty())
                .map(|m| m.peer.clone()),
            false,
        );
        self.state.rewound.retain(|id| {
            members
                .get(id)
                .is_none_or(|m| m.unread > 0 || m.mentions > 0)
        });
        self.browser.members = members;
        self.discovery_refresh(&rows);
        self.refresh_chats(&rows);
        self.sort_directs();
        self.browser.loaded = true;
        if self.pending_link.is_some() {
            self.tab_view.restoring = None;
            self.channels = rows;
            self.continue_link(w, cx);
            self.sync_drafts();
            return;
        }

        if let Some(place) = self.restored_tab() {
            self.channels = rows;
            self.resume_place(place, w, cx);
            self.sync_drafts();
            return;
        }
        self.channels = rows;
        let opening = self.browser.opening.is_some();
        let target = self
            .browser
            .opening
            .take()
            .unwrap_or_else(|| self.state.channel.clone());
        if let Some(row) = self
            .channels
            .iter()
            .find(|r| {
                r.id == target
                    && (self.channel == target
                        || opening
                        || self
                            .browser
                            .members
                            .get(&target)
                            .is_none_or(|m| !m.suppressed))
            })
            .or_else(|| {
                Category::sections(
                    &self.browser.groups,
                    &self.channels,
                    &self.browser.members,
                    "",
                    false,
                    "",
                )
                .into_iter()
                .flat_map(|s| s.rows)
                .next()
            })
            .or_else(|| self.channels.first())
            && row.id != self.channel
        {
            if self.channel.is_empty() && row.id == self.state.channel && team == self.state.team {
                self.open_conversation(row.id.clone(), self.state.thread.clone(), w, cx);
            } else {
                self.channel(row.id.clone(), w, cx);
            }
        }
        self.sync_drafts();
    }
    pub fn directory_event(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            e @ (Event::Activity(_)
            | Event::Counts(..)
            | Event::Member(..)
            | Event::UnreadFrom(..)) => self.membership_event(e),
            Event::Categories(team, groups) if team == self.team => {
                Category::refresh(&self.browser.groups, &groups, &mut self.browser.members);
                self.browser.groups = groups;
                self.sort_directs();
            }
            Event::CategoriesChanged(team)
                if (team.is_empty() || team == self.team) && !self.team.is_empty() =>
            {
                self.organize(Organize::Refresh);
            }
            Event::Channels(rev, team, rows, members, groups)
                if rev == self.access_revision && team == self.team =>
            {
                self.install_channels(&team, rows, members, groups, w, cx);
                if self.display_settings().follow_server {
                    cx.emit(crate::AccountEvent::Label);
                }
            }
            Event::Channels(rev, team, _, members, _) if rev == self.access_revision => {
                self.pane_directory(&team, &members, w, cx);
            }
            Event::Updated(team, action) if team == self.team => {
                if matches!(action, Directory::Favorite(..)) {
                    self.organize(Organize::Refresh);
                }
                self.browser.updated(action);
                self.sort_directs();

                self.notice = "Updated";
            }
            Event::Found(team, action, rows)
                if team == self.team && self.browser.query.as_ref() == Some(&action) =>
            {
                if matches!(action, Directory::People(_)) {
                    self.load_profiles(rows.iter().map(|r| r.id.clone()), false);
                }
                self.browser.results = rows;
                self.notice = "";
            }
            Event::Opened(team, id) if team == self.team => {
                self.save(cx);
                self.browser.opening = Some(id);
                self.browser.panel = false;
                self.navigation = false;
                self.filter.update(cx, |v, cx| v.set_value("", w, cx));
                self.browser.selected.clear();
                self.request(Command::Channels(self.access_revision, team));
            }
            _ => {}
        }
    }
    pub fn directory(&mut self, action: Directory) {
        if matches!(action, Directory::Browse(_) | Directory::People(_)) {
            self.browser.results.clear();
            self.browser.query = Some(action.clone());
        }
        self.request(Command::Directory(self.team.clone(), action));
    }
    fn option(
        id: &'static str,
        label: &'static str,
        action: Directory,
        cx: &Context<Self>,
    ) -> Button {
        Button::new(id)
            .small()
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.directory(action.clone());
                cx.notify();
            }))
    }
    fn room_options(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut panel = v_flex().gap_1();
        if let Some(m) = self.browser.members.get(&self.channel) {
            let id = self.channel.clone();
            panel = panel
                .child(
                    div()
                        .text_xs()
                        .text_color(
                            crate::theme::Navigation::Sidebar
                                .foreground(cx, cx.theme().muted_foreground),
                        )
                        .child("Current channel"),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(Self::option(
                            "fav",
                            if m.favorite { "Unfavorite" } else { "Favorite" },
                            Directory::Favorite(
                                id.clone(),
                                !m.favorite,
                                matches!(m.kind.as_str(), "G" | "D"),
                            ),
                            cx,
                        ))
                        .child(Self::option(
                            "mute",
                            if m.muted { "Unmute" } else { "Mute" },
                            Directory::Mute(id.clone(), !m.muted),
                            cx,
                        ))
                        .child(Self::option(
                            "read",
                            "Mark read",
                            Directory::Read(vec![id]),
                            cx,
                        )),
                );
        }
        let unread: Vec<_> = self
            .browser
            .members
            .iter()
            .filter(|(_, r)| r.mentions > 0 || r.unread > 0)
            .map(|(id, _)| id.clone())
            .collect();
        if !unread.is_empty() {
            panel = panel.child(Self::option(
                "read-all",
                "Mark team read",
                Directory::Read(unread),
                cx,
            ));
        }
        panel
    }
    pub fn directory_panel(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let text = self.filter.read(cx).value().trim().to_owned();
        let mut panel = v_flex().gap_2().child(
            h_flex()
                .gap_1()
                .child(Self::option(
                    "browse",
                    "Channels",
                    Directory::Browse(text.clone()),
                    cx,
                ))
                .child(Self::option(
                    "people",
                    "People",
                    Directory::People(text.clone()),
                    cx,
                )),
        );
        if !text.is_empty() {
            panel = panel
                .child(div().text_xs().child("Create with this name"))
                .child(
                    h_flex()
                        .gap_1()
                        .child(Self::option(
                            "public",
                            "Public",
                            Directory::Create(text.clone(), false),
                            cx,
                        ))
                        .child(Self::option(
                            "private",
                            "Private",
                            Directory::Create(text, true),
                            cx,
                        )),
                );
        }
        panel = panel.child(self.room_options(cx)).child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .child(
                    Button::new("all-channels")
                        .small()
                        .label("All channels")
                        .tooltip("Open the channel browser (Ctrl+Shift+B)")
                        .on_click(cx.listener(|v, _, w, cx| v.browse_channels(w, cx))),
                )
                .child(
                    Button::new("new-chat")
                        .small()
                        .label("New chat")
                        .tooltip("Direct or group messages (Ctrl+N)")
                        .on_click(cx.listener(|v, _, w, cx| v.browse_chats(w, cx))),
                ),
        );
        let people = matches!(self.browser.query, Some(Directory::People(_)));
        if people && !self.browser.selected.is_empty() {
            panel = panel.child(Self::option(
                "open-dm",
                "Start conversation",
                Directory::Direct(self.browser.selected.iter().map(|u| u.id.clone()).collect()),
                cx,
            ));
        }
        panel
            .child(div().text_xs().child(self.notice))
            .child(format!("{} results", self.browser.results.len()))
            .children(
                self.browser
                    .results
                    .iter()
                    .map(|r| self.directory_row(r, people, cx)),
            )
    }
    fn directory_row(
        &self,
        r: &Item,
        people: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = r.clone();
        let selected = self.browser.selected.contains(r);
        let joined = self.browser.members.contains_key(&r.id);
        let prefix = if people {
            if selected { "✓ " } else { "@ " }
        } else if joined {
            "Open · "
        } else {
            "Join · "
        };
        div()
            .id(SharedString::from(format!("found-{}", r.id)))
            .rounded_md()
            .p_2()
            .cursor_pointer()
            .hover(|d| crate::theme::Navigation::Sidebar.hover(d, cx))
            .when(selected, |d| d.font_weight(FontWeight::BOLD))
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .child(format!("{prefix}{}", r.name)),
                    )
                    .when_some(
                        self.contacts
                            .people
                            .get(&r.id)
                            .filter(|_| people)
                            .and_then(|p| p.role.label()),
                        |d, label| d.child(crate::profiles::role_badge(label, cx)),
                    ),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                if people {
                    let items = &mut this.browser.selected;
                    if items.contains(&row) {
                        items.retain(|u| u != &row);
                    } else {
                        items.push(row.clone());
                    }
                } else if joined {
                    this.browser.panel = false;
                    this.navigate(&row, false, w, cx);
                } else {
                    this.directory(Directory::Join(row.id.clone()));
                }
                cx.notify();
            }))
    }
}
