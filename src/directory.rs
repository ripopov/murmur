use crate::Murmur;
use gpui_kit::{
    FontWeight, SharedString, Window,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::{Command, Directory, Event, Item, Memberships};

#[derive(Default)]
pub struct Browser {
    pub members: Memberships,
    pub panel: bool,
    pub unread: bool,
    query: Option<Directory>,
    results: Vec<Item>,
    selected: Vec<Item>,
    opening: Option<String>,
}

impl Browser {
    pub fn label(&self, row: &Item) -> String {
        let Some(m) = self.members.get(&row.id) else {
            return row.name.clone();
        };
        let prefix = match m.kind.as_str() {
            "P" => "🔒 ",
            "D" => "",
            "G" => "◎ ",
            _ => "#  ",
        };
        let badge = if m.mentions > 0 {
            format!("   @{}", m.mentions)
        } else if m.unread > 0 {
            format!("   {}", m.unread)
        } else {
            String::new()
        };
        format!(
            "{}{}{prefix}{}{badge}",
            if m.favorite { "★ " } else { "" },
            if m.muted { "◌ " } else { "" },
            row.name
        )
    }
    pub fn visible(&self, id: &str) -> bool {
        !self.unread
            || self
                .members
                .get(id)
                .is_some_and(|r| r.mentions > 0 || r.unread > 0 && !r.muted)
    }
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
    pub fn directory_event(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Activity(channel) if !self.team.is_empty() => {
                if self.browser.members.contains_key(&channel) {
                    self.request(Command::Unread(channel));
                } else {
                    self.request(Command::Channels(self.team.clone()));
                }
            }
            Event::Counts(id, count, mentions) => {
                if let Some(row) = self.browser.members.get_mut(&id) {
                    row.unread = count;
                    row.mentions = mentions;
                }
            }
            Event::Channels(team, mut rows, members) if team == self.team => {
                self.load_profiles(
                    members
                        .values()
                        .filter(|m| !m.peer.is_empty())
                        .map(|m| m.peer.clone()),
                    false,
                );
                self.browser.members = members;
                rows.sort_by_key(|r| !self.browser.members.get(&r.id).is_some_and(|m| m.favorite));
                let target = self
                    .browser
                    .opening
                    .take()
                    .unwrap_or_else(|| self.state.channel.clone());
                if let Some(row) = rows
                    .iter()
                    .find(|r| r.id == target)
                    .or_else(|| rows.first())
                    && row.id != self.channel
                {
                    self.channel(row.id.clone(), w, cx);
                }
                self.channels = rows;
            }
            Event::Updated(team, action) if team == self.team => {
                self.browser.updated(action);
                self.channels
                    .sort_by_key(|r| !self.browser.members.get(&r.id).is_some_and(|m| m.favorite));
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
                self.request(Command::Channels(team));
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
    pub fn channel_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .justify_between()
            .child(
                Button::new("unread")
                    .small()
                    .ghost()
                    .label(if self.browser.unread {
                        "Unread"
                    } else {
                        "Channels"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.browser.unread = !this.browser.unread;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("discover")
                    .small()
                    .ghost()
                    .label(if self.browser.panel {
                        "Close"
                    } else {
                        "+ Manage"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.browser.panel = !this.browser.panel;
                        if this.browser.panel {
                            this.directory(Directory::Browse(
                                this.filter.read(cx).value().to_string(),
                            ));
                        }
                        cx.notify();
                    })),
            )
    }
    fn room_options(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut panel = v_flex().gap_1();
        if let Some(m) = self.browser.members.get(&self.channel) {
            let id = self.channel.clone();
            panel = panel
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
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
        panel = panel.child(self.room_options(cx));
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
            .children(self.browser.results.iter().map(|r| {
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
                    .hover(|d| d.bg(cx.theme().accent))
                    .when(selected, |d| d.font_weight(FontWeight::BOLD))
                    .child(format!("{prefix}{}", r.name))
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
            }))
    }
}
