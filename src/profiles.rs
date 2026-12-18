use crate::{
    AccountEvent, Murmur,
    files::Viewer,
    input,
    status::{StatusEditor, status_label},
};
use gpui_kit::{
    App, ClipboardItem, Entity, FontWeight, Image, PathPromptOptions, Window,
    component::{
        ActiveTheme, Sizable,
        avatar::Avatar,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Command, Details, Directory, Event, People, Post, Profile, ProfileChange, Status,
    appearance::Rgb,
};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

const PHOTO_LIMIT: usize = 256;

#[derive(Default)]
pub struct Contacts {
    pub people: People,
    photos: HashMap<String, Arc<Image>>,
    order: VecDeque<String>,
    selected: String,
    back: bool,
    epoch: u64,
    details: Option<[Entity<InputState>; 4]>,
    pub editor: Option<StatusEditor>,
}
impl Contacts {
    pub const fn open(&self) -> bool {
        !self.selected.is_empty()
    }
    pub fn close(&mut self) {
        self.invalidate_editor();
        self.selected.clear();
        self.details = None;
        self.editor = None;
    }
    const fn invalidate_editor(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
    fn photo(&mut self, id: String, img: Arc<Image>) {
        self.order.retain(|i| i != &id);
        self.order.push_back(id.clone());
        self.photos.insert(id, img);
        if self.order.len() > PHOTO_LIMIT
            && let Some(old) = self.order.pop_front()
        {
            self.photos.remove(&old);
        }
    }
}

pub fn role_badge(label: &'static str, cx: &App) -> impl IntoElement + use<> {
    div()
        .flex_shrink_0()
        .rounded_sm()
        .px_1()
        .bg(cx.theme().accent)
        .text_color(cx.theme().accent_foreground)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}
fn availability(value: &str, cx: &App) -> (&'static str, Rgb) {
    if let Some(p) = crate::theme::server_colors(cx) {
        match value {
            "online" => return ("Online", p.online_indicator),
            "away" => return ("Away", p.away_indicator),
            "dnd" => return ("Do not disturb", p.dnd_indicator),
            _ => {}
        }
    }
    let (label, color) = match value {
        "online" => ("Online", 0x002c_c88b),
        "away" => ("Away", 0x00fa_b942),
        "dnd" => ("Do not disturb", 0x00f0_5968),
        "ooo" => ("Out of office", 0x009b_89e8),
        "offline" => ("Offline", 0x0080_8b9b),
        _ => ("Unknown", 0x0080_8b9b),
    };
    (label, Rgb::from_packed(color))
}
fn local_time(profile: &Profile) -> Option<String> {
    let zone = jiff::tz::TimeZone::get(&profile.timezone).ok()?;
    let time = jiff::Timestamp::now().to_zoned(zone);
    Some(format!(
        "{}   ·   {}",
        time.strftime("%a %H:%M"),
        profile.timezone.replace('_', " ")
    ))
}
pub fn prefilled(
    label: &'static str,
    value: &str,
    w: &mut Window,
    cx: &mut Context<Murmur>,
) -> Entity<InputState> {
    let field = input(label, w, cx);
    field.update(cx, |v, cx| v.set_value(value.to_owned(), w, cx));
    field
}
impl Murmur {
    pub fn load_profiles(&mut self, ids: impl IntoIterator<Item = String>, refresh: bool) {
        let ids: Vec<_> = ids.into_iter().collect();
        for cmd in self
            .contacts
            .people
            .queue(ids.iter().map(String::as_str), refresh)
        {
            self.request(cmd);
        }
    }
    pub fn authors(&mut self, posts: &[Post]) {
        for cmd in self.contacts.people.queue(
            posts.iter().flat_map(|p| {
                std::iter::once(p.author.as_str())
                    .chain(p.original.iter().map(|o| o.author.as_str()))
                    .chain(p.embeds.iter().map(|e| e.author.as_str()))
                    .chain(p.acknowledgements.keys().map(String::as_str))
            }),
            false,
        ) {
            self.request(cmd);
        }
    }
    pub fn refresh_people(&mut self) {
        let ids = std::iter::once(self.me.clone())
            .chain(self.timeline.rows.iter().map(|p| p.author.clone()))
            .chain(self.browser.members.values().map(|m| m.peer.clone()))
            .collect::<Vec<_>>();
        self.load_profiles(ids, true);
    }
    pub fn profile_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Profiles(profiles) => match self.contacts.people.resolve(profiles) {
                Ok(changes) => {
                    for p in changes {
                        self.contacts.photos.remove(&p.user);
                        if p.version > 0 {
                            self.request(Command::Picture(p));
                        }
                    }
                    for row in &mut self.channels {
                        if let Some(m) = self.browser.members.get(&row.id)
                            && !m.peer.is_empty()
                            && let Some(user) = self.contacts.people.get(&m.peer)
                        {
                            row.name = format!("@{}", user.username);
                        }
                    }
                    self.chat_profiles();
                    cx.emit(AccountEvent::Label);
                    self.scroll.invalidate();
                }
                Err(e) => self.notice = e,
            },
            Event::ProfileChanged(id) if self.contacts.people.known(&id) => {
                self.load_profiles([id], true);
            }
            Event::Availability(epoch, status) => {
                self.contacts.people.presence(self.me.clone(), status);
                if self.contacts.epoch == epoch {
                    self.contacts.editor = None;
                }
            }
            Event::ProfileSaved(epoch) => {
                self.load_profiles([self.me.clone()], true);
                if self.contacts.epoch == epoch {
                    self.contacts.details = None;
                    self.contacts.editor = None;
                }
                self.notice = "Profile updated";
            }
            Event::Picture(p, Some(view)) => {
                if self
                    .contacts
                    .people
                    .get(&p.user)
                    .is_some_and(|user| user.picture == p.version)
                    && let Viewer::Image(img) = Viewer::from(view)
                {
                    self.contacts.photo(p.user, img);
                }
            }
            Event::Presence(id, status) => self.contacts.people.presence(id, status),
            Event::RecentStatuses(epoch, rows) if self.contacts.epoch == epoch => {
                if let Some(editor) = &mut self.contacts.editor {
                    editor.recent = rows;
                }
            }
            _ => {}
        }
    }
    pub fn avatar(&self, user: &str, size: f32, cx: &App) -> impl IntoElement + use<> {
        let row = self.contacts.people.get(user);
        let name = row.map(Profile::display);
        let colors = crate::theme::active(cx).colors;
        let (_, color) = availability(row.map_or("", |r| &r.presence), cx);
        let badge = (size * 0.32).clamp(10., 19.);
        div()
            .relative()
            .flex_shrink_0()
            .size(px(size))
            .child(
                Avatar::new()
                    .with_size(px(size))
                    .placeholder(
                        gpui_kit::component::Icon::new(gpui_kit::assets::IconName::User)
                            .text_color(crate::theme::color(
                                colors.avatar.readable_on(colors.header),
                            )),
                    )
                    .when_some(name, gpui_kit::component::avatar::Avatar::name)
                    .when_some(self.contacts.photos.get(user), |a, img| a.src(img.clone())),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(-1.))
                    .right(px(-1.))
                    .size(px(badge))
                    .rounded_full()
                    .border_2()
                    // Preserve the selected fill. The ring separates the
                    // indicator from both the photo and the chat surface.
                    .border_color(
                        crate::theme::server_colors(cx).map_or(cx.theme().background, |p| {
                            crate::theme::color(p.center_channel_bg.marker_on(color))
                        }),
                    )
                    .bg(crate::theme::color(color)),
            )
    }
    pub fn show_profile(&mut self, id: String, cx: &mut Context<Self>) {
        if id.is_empty() {
            return;
        }
        self.contacts.close();
        self.contacts.back = self.navigation;
        self.navigation = false;
        self.contacts.selected.clone_from(&id);
        self.load_profiles([id], true);
        cx.notify();
    }
    pub fn identity(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let people = &self.contacts.people;
        let subtitle = people
            .get(&self.me)
            .filter(|p| p.status.active())
            .map_or_else(|| self.host.clone(), |p| status_label(&p.status));
        h_flex()
            .id("identity")
            .gap_2()
            .rounded_md()
            .p_1()
            .cursor_pointer()
            .hover(|d| crate::theme::Navigation::Sidebar.hover(d, cx))
            .child(self.avatar(&self.me, 36., cx))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("@{}", people.username(&self.me))),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .when(crate::theme::navigation_colors(cx).is_none(), |d| {
                                d.text_color(cx.theme().muted_foreground)
                            })
                            .child(subtitle),
                    ),
            )
            .on_click(cx.listener(|v, _, _, cx| v.show_profile(v.me.clone(), cx)))
    }
    pub fn profile(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = self.contacts.selected.clone();
        let profile = self.contacts.people.get(&id);
        let editing = self.contacts.editor.is_some() || self.contacts.details.is_some();
        let title = if self.me == id {
            "Your profile"
        } else {
            "Profile"
        };
        v_flex()
            .flex_1()
            .h_full()
            .min_w_0()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .child(div().text_xl().font_weight(FontWeight::BOLD).child(title))
                    .child(
                        Button::new("contact-close")
                            .label(if editing { "Cancel" } else { "Back" })
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if editing {
                                    v.contacts.editor = None;
                                    v.contacts.details = None;
                                } else {
                                    v.contacts.close();
                                    v.navigation = v.contacts.back;
                                }
                                cx.notify();
                            })),
                    ),
            )
            .when(!self.notice.is_empty(), |d| d.child(self.notice))
            .child(
                v_flex()
                    .id("profile-view")
                    .flex_1()
                    .overflow_y_scroll()
                    .items_center()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(580.))
                            .gap_4()
                            .pb_8()
                            .when_some(profile, |d, p| {
                                if let Some(editor) = &self.contacts.editor {
                                    d.child(editor.view(cx))
                                } else if let Some(fields) = &self.contacts.details {
                                    d.child(Self::edit_details(fields, cx))
                                } else {
                                    d.child(self.contact_info(p, cx))
                                        .when(p.id == self.me, |d| {
                                            d.child(Self::account_options(p, cx))
                                        })
                                }
                            })
                            .when(profile.is_none(), |d| {
                                d.child("Looking up profile…").child(
                                    Button::new("retry-profile").label("Retry").on_click(
                                        cx.listener(move |v, _, _, _| {
                                            v.load_profiles([id.clone()], true);
                                        }),
                                    ),
                                )
                            }),
                    ),
            )
    }
    pub fn contact_info(&self, p: &Profile, cx: &Context<Self>) -> impl IntoElement + use<> {
        let user = p.id.clone();
        let name = format!("@{}", p.username);
        let role = if p.active {
            p.role.label().unwrap_or_default()
        } else {
            "Deactivated"
        };
        let (availability, color) = availability(&p.presence, cx);
        let color = color.readable_on(crate::theme::active(cx).colors.header);
        let mut lines = vec![p.details.position.clone(), p.email.clone()];
        lines.extend(local_time(p));
        v_flex()
            .p_4()
            .rounded_xl()
            .gap_3()
            .bg(cx.theme().muted)
            .child(
                h_flex().gap_3().child(self.avatar(&p.id, 68., cx)).child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .text_2xl()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(p.display()),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(crate::theme::color(color))
                                        .child(availability),
                                )
                                .when(!role.is_empty(), |d| d.child(role_badge(role, cx))),
                        ),
                ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(div().truncate().child(name.clone()))
                    .child(
                        Button::new("copy-handle")
                            .small()
                            .label("Copy")
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(name.clone()));
                                v.notice = "Username copied";
                                cx.notify();
                            })),
                    ),
            )
            .children(
                lines
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .map(|s| div().text_sm().child(s)),
            )
            .when(p.id != self.me && p.status.active(), |d| {
                d.child(status_label(&p.status))
            })
            .when(p.id != self.me && p.active, |d| {
                d.child(
                    Button::new("direct")
                        .primary()
                        .label("Send a message")
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.contacts.close();
                            v.manage = None;
                            v.chat_picker = None;
                            v.directory(Directory::Direct(vec![user.clone()]));
                            cx.notify();
                        })),
                )
            })
    }
    fn account_options(p: &Profile, cx: &Context<Self>) -> impl IntoElement + use<> {
        let status = p.status.clone();
        let details = p.details.clone();
        let active = status.active();
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("custom-status")
                            .flex_1()
                            .label(if active {
                                status_label(&status)
                            } else {
                                "Set a custom status".into()
                            })
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.contacts.invalidate_editor();
                                v.contacts.editor = Some(StatusEditor::new(&status, false, w, cx));
                                v.request(Command::RecentStatuses(v.contacts.epoch));
                                cx.notify();
                            })),
                    )
                    .when(active, |d| {
                        d.child(
                            Button::new("clear-status")
                                .label("Clear")
                                .on_click(cx.listener(|v, _, _, _| {
                                    v.change(ProfileChange::Custom(
                                        Status::default(),
                                        String::new(),
                                    ));
                                })),
                        )
                    }),
            )
            .child("Availability")
            .child(
                h_flex().gap_1().flex_wrap().children(
                    ["online", "away", "dnd", "offline"]
                        .into_iter()
                        .map(|value| {
                            Button::new(value)
                                .label(availability(value, cx).0)
                                .when(p.presence == value, ButtonVariants::primary)
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    if value == "dnd" {
                                        v.contacts.invalidate_editor();
                                        v.contacts.editor = Some(StatusEditor::new(
                                            &Status::default(),
                                            true,
                                            w,
                                            cx,
                                        ));
                                        cx.notify();
                                    } else {
                                        v.change(ProfileChange::Availability(
                                            value.into(),
                                            String::new(),
                                            String::new(),
                                        ));
                                    }
                                }))
                        }),
                ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .pt_2()
                    .child(
                        Button::new("edit-details")
                            .label("Edit profile")
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.contacts.invalidate_editor();
                                v.contacts.details = Some([
                                    prefilled("First name", &details.first, w, cx),
                                    prefilled("Last name", &details.last, w, cx),
                                    prefilled("Nickname", &details.nickname, w, cx),
                                    prefilled("Position", &details.position, w, cx),
                                ]);
                                cx.notify();
                            })),
                    )
                    .child(Self::new_photo(cx))
                    .child(
                        Button::new("profile-security")
                            .label("Security")
                            .on_click(cx.listener(|v, _, w, cx| v.open_security(w, cx))),
                    )
                    .when(p.picture > 0, |d| {
                        d.child(Button::new("reset-photo").label("Reset photo").on_click(
                            cx.listener(|v, _, _, _| v.change(ProfileChange::Photo(None))),
                        ))
                    }),
            )
    }
    pub fn change(&self, change: ProfileChange) {
        self.request(Command::ChangeProfile(self.contacts.epoch, change));
    }
    fn new_photo(cx: &Context<Self>) -> Button {
        Button::new("new-photo")
            .label("Change photo")
            .on_click(cx.listener(|_, _, _, cx| {
                let prompt = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("Choose profile photo".into()),
                });
                cx.spawn(async move |this, cx| {
                    let result = prompt.await;
                    let _ = this.update(cx, |v, cx| {
                        match result {
                            Ok(Ok(Some(mut paths))) => {
                                if let Some(path) = paths.pop() {
                                    v.change(ProfileChange::Photo(Some(path)));
                                }
                            }
                            Ok(Ok(None)) => {}
                            _ => v.notice = "Unable to open the file picker",
                        }
                        cx.notify();
                    });
                })
                .detach();
            }))
    }
    fn edit_details(
        fields: &[Entity<InputState>; 4],
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .gap_3()
            .children(
                ["First name", "Last name", "Nickname", "Position"]
                    .into_iter()
                    .zip(fields)
                    .map(|(label, f)| v_flex().gap_1().child(label).child(Input::new(f))),
            )
            .child(
                Button::new("save-profile")
                    .primary()
                    .label("Save changes")
                    .on_click(cx.listener(|v, _, _, cx| {
                        if let Some(fields) = &v.contacts.details {
                            let [first, last, nickname, position] = fields
                                .each_ref()
                                .map(|f| f.read(cx).value().trim().to_owned());
                            v.change(ProfileChange::Details(Details {
                                first,
                                last,
                                nickname,
                                position,
                            }));
                        }
                    })),
            )
    }
}
