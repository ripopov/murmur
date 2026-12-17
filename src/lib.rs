mod accounts;
use accounts::AccountEvent;
mod conversation;
mod directory;
mod files;
mod history;
mod search;
use gpui_kit::{
    AppContext, Bounds, Entity, FontWeight, SharedString, Task, TaskExt, Window, WindowBounds,
    WindowOptions,
    component::{
        ActiveTheme, Theme, ThemeMode,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px, relative, size,
};
use history::History;
use murmur_core::{
    Command, Event, Item, Login, Post, Timeline, Workspace, connect_with_notifications, outgoing,
};
use std::collections::HashMap;

struct Murmur {
    preview_id: String,
    preview: Option<files::Viewer>,
    browser: directory::Browser,
    search: Entity<InputState>,
    panel: search::SearchPanel,
    tools: conversation::Tools,
    server: Entity<InputState>,
    user: Entity<InputState>,
    code: Entity<InputState>,
    challenge: bool,
    password: Entity<InputState>,
    composer: Entity<InputState>,
    filter: Entity<InputState>,
    commands: Option<async_channel::Sender<Command>>,
    worker: Option<Task<()>>,
    me: String,
    host: String,
    notice: &'static str,
    teams: Vec<Item>,
    channels: Vec<Item>,
    team: String,
    channel: String,
    names: HashMap<String, String>,
    timeline: Timeline,
    scroll: History,
    state: Workspace,
    saver: Option<async_channel::Sender<Workspace>>,
    reply: String,
    navigation: bool,
    notify: fn(),
}
fn input(
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut Context<Murmur>,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}
impl Murmur {
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        notify: fn(),
        login: Option<Login>,
    ) -> Self {
        let composer = input("Write a message…", window, cx);
        cx.subscribe_in(&composer, window, |this, _, ev: &InputEvent, w, cx| {
            if matches!(ev, InputEvent::Change) {
                this.save(cx);
            } else if matches!(ev, InputEvent::PressEnter { .. }) {
                this.submit(w, cx);
            }
        })
        .detach();
        let filter = input("Find a channel", window, cx);
        cx.subscribe(&filter, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Password or access token")
                .masked(true)
        });
        let code = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Authentication code")
                .masked(true)
        });
        for field in [&password, &code] {
            cx.subscribe_in(field, window, |this, _, ev: &InputEvent, w, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.login(w, cx);
                }
            })
            .detach();
        }
        let search = input("Search messages", window, cx);
        cx.subscribe(&search, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.search(cx);
            }
        })
        .detach();
        let mut view = Self {
            preview_id: String::new(),
            preview: None,
            browser: directory::Browser::default(),
            search,
            panel: search::SearchPanel::new(window, cx),
            tools: conversation::Tools::default(),
            server: input("https://chat.example.org", window, cx),
            user: input("Email or username", window, cx),
            password,
            code,
            challenge: false,
            composer,
            filter,
            commands: None,
            worker: None,
            me: String::new(),
            notice: "",
            host: String::new(),
            teams: vec![],
            channels: vec![],
            team: String::new(),
            channel: String::new(),
            names: HashMap::new(),
            timeline: Timeline::default(),
            scroll: History::default(),
            state: Workspace::default(),
            saver: None,
            reply: String::new(),
            navigation: true,
            notify,
        };
        if let Some(login) = login {
            view.notice = "Restoring session…";
            view.server
                .update(cx, |p, cx| p.set_value(login.server.clone(), window, cx));
            view.start(Some(login), window, cx);
        }
        view
    }
    fn start(&mut self, login: Option<Login>, window: &Window, cx: &Context<Self>) {
        if let Some(login) = &login {
            login
                .server
                .trim()
                .trim_end_matches('/')
                .clone_into(&mut self.host);
        }
        let (commands, events) = connect_with_notifications(login, self.notify);
        self.commands = Some(commands);
        self.worker = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update_in(cx, |v, w, cx| {
                        v.apply(event, w, cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
    fn login(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.commands.is_some() {
            return;
        }
        self.notice = "Signing in…";
        self.start(
            Some(Login {
                server: self.server.read(cx).value().to_string(),
                user: self.user.read(cx).value().to_string(),
                code: self.code.read(cx).value().to_string(),
                secret: self.password.read(cx).value().to_string(),
            }),
            w,
            cx,
        );
        self.code.update(cx, |p, cx| p.set_value("", w, cx));
        self.password.update(cx, |p, cx| p.set_value("", w, cx));
        cx.notify();
    }
    fn request(&self, cmd: Command) {
        if let Some(tx) = &self.commands {
            let _ = tx.try_send(cmd);
        }
    }
    fn team(&mut self, id: String) {
        self.browser = directory::Browser::default();
        self.team = id;
        self.channels.clear();
        self.channel.clear();
        self.timeline = Timeline::default();
        self.request(Command::Channels(self.team.clone()));
    }
    fn save(&mut self, cx: &Context<Self>) {
        if self.channel.is_empty() {
            return;
        }
        self.state.team.clone_from(&self.team);
        self.state.channel.clone_from(&self.channel);
        self.state
            .edit(&self.channel, self.composer.read(cx).value().to_string());
        self.persist();
    }
    fn persist(&self) {
        if let Some(tx) = &self.saver {
            let _ = tx.try_send(self.state.clone());
        }
    }
    fn channel(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let draft = self.state.drafts.get(&id).cloned().unwrap_or_default();
        self.composer.update(cx, |p, cx| p.set_value(draft, w, cx));
        self.preview_id.clear();
        self.preview = None;
        self.tools.query = None;
        self.tools.results.clear();
        self.tools.menu.clear();
        self.tools.edit = None;
        self.tools.deleting.clear();
        self.channel = id;
        self.save(cx);
        self.timeline = Timeline::default();
        self.timeline.seed(self.state.cached(&self.channel));
        for p in self.state.pending(&self.channel) {
            self.timeline.merge(p.clone());
        }
        self.scroll = History::default();
        self.reply.clear();
        self.request(Command::History(self.channel.clone()));
    }
    fn author(&mut self, p: &Post) {
        if !self.names.contains_key(&p.author) {
            self.names.insert(p.author.clone(), "…".into());
            self.request(Command::Author(p.author.clone()));
        }
    }
    fn merge(&mut self, channel: &str, posts: Vec<Post>) {
        let mut updated = false;
        for p in posts {
            updated |= self.state.reconcile(&p);
            if channel == self.channel {
                self.author(&p);
                self.timeline.merge(p);
            }
        }
        if channel == self.channel && !self.timeline.detached() {
            self.state.cache(channel, &self.timeline.rows);
            updated = true;
        }
        if updated {
            self.persist();
        }
    }
    fn results_loaded(&mut self, query: &murmur_core::Collection, rows: Vec<Post>) {
        for p in &rows {
            self.author(p);
        }
        if *query == murmur_core::Collection::Saved {
            self.tools.saved.extend(rows.iter().map(|p| p.id.clone()));
        }
        self.tools.results = rows;
    }
    fn set_saved(&mut self, id: String, enabled: bool) {
        if enabled {
            self.tools.saved.insert(id);
            self.notice = "Saved";
        } else {
            self.tools.saved.remove(&id);
            self.tools.results.retain(|p| p.id != id);
            self.notice = "Removed from Saved";
        }
    }
    fn apply(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::SignedIn(me, state, saver) => {
                self.state = *state;
                self.saver = saver;
                self.me = me;
                self.request(Command::Author(self.me.clone()));
                cx.emit(AccountEvent::Label);
                self.notice = "";
                self.request(Command::Teams);
                self.sync_preferences();
            }
            e @ (Event::Preferences(..) | Event::PreferencesChanged | Event::SearchWritten(..)) => {
                self.preference_event(e);
            }
            Event::Preview(id, view) if id == self.preview_id => {
                self.preview = Some(view.into());
                self.scroll.invalidate();
            }
            Event::SignedOut => cx.emit(AccountEvent::Remove),
            Event::Rejected(e) => {
                self.challenge |= e == murmur_core::MFA_REQUIRED;
                self.commands = None;
                self.notice = e;
            }
            Event::Notice(e) => self.notice = e,
            Event::Connected => {
                if self.notice.starts_with("Disconnected") {
                    self.sync_preferences();
                    self.notice = "";
                }
                if !self.channel.is_empty() {
                    self.request(Command::History(self.channel.clone()));
                }
            }
            Event::Teams(rows) => {
                if let Some(row) = rows
                    .iter()
                    .find(|r| r.id == self.state.team)
                    .or_else(|| rows.first())
                {
                    self.team(row.id.clone());
                } else {
                    self.notice = "No teams available";
                }
                self.teams = rows;
            }
            e @ (Event::Activity(..)
            | Event::Counts(..)
            | Event::Channels(..)
            | Event::Opened(..)
            | Event::Found(..)
            | Event::Updated(..)) => self.directory_event(e, w, cx),
            Event::Posts(channel, posts) => self.merge(&channel, posts),
            Event::Author(row) => {
                if row.id == self.me {
                    cx.emit(AccountEvent::Label);
                }
                self.names.insert(row.id, row.name);
            }
            Event::Recent(channel, posts) if channel == self.channel => {
                self.timeline.discard_snapshot();
                self.merge(&channel, posts);
            }
            Event::Earlier(channel, cursor, posts) if channel == self.channel => {
                for post in &posts {
                    self.author(post);
                }
                self.timeline.prepend(&cursor, posts);
            }
            Event::Collection(query, rows) if self.tools.query.as_ref() == Some(&query) => {
                self.results_loaded(&query, rows);
            }
            Event::Saved(id, enabled) => self.set_saved(id, enabled),
            e => self.post_update(e),
        }
    }
    fn post_update(&mut self, event: Event) {
        match event {
            Event::Edited(p) => {
                if self
                    .tools
                    .edit
                    .as_ref()
                    .is_some_and(|(row, _)| row.id == p.id)
                {
                    self.tools.edit = None;
                }
                if p.channel == self.channel {
                    self.timeline.merge(p);
                }
            }
            Event::Changed(p, msg) if p.channel == self.channel => {
                self.timeline.merge(p);
                self.scroll.invalidate();
                self.notice = msg;
            }
            Event::Deleted(p) => {
                self.state.remove_cached(&p);
                self.persist();
                if p.channel == self.channel {
                    self.timeline.delete(&p);
                }
                self.tools.results.retain(|r| r.id != p.id);
            }

            _ => {}
        }
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let body = self.composer.read(cx).value().to_string();
        if self.channel.is_empty()
            || (body.trim().is_empty()
                && self
                    .state
                    .files
                    .get(&self.channel)
                    .is_none_or(Vec::is_empty))
        {
            return;
        }
        let mut p = outgoing(
            self.channel.clone(),
            self.me.clone(),
            body,
            std::mem::take(&mut self.reply),
        );
        p.files = self.state.files.remove(&self.channel).unwrap_or_default();
        self.send(p);
        self.composer.update(cx, |p, cx| p.set_value("", w, cx));
        cx.notify();
    }
    fn send(&mut self, mut p: Post) {
        p.failed = false;
        self.state.enqueue(&p);
        self.persist();
        self.timeline.merge(p.clone());
        self.request(Command::Send(p));
        self.scroll.finish();
    }
    fn navigate(&mut self, row: &Item, team: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        self.reply.clear();
        if team {
            self.composer.update(cx, |p, cx| p.set_value("", w, cx));
        }
        if team {
            self.team(row.id.clone());
        } else {
            self.channel(row.id.clone(), w, cx);
            self.navigation = false;
        }
        cx.notify();
    }
    fn sign_in(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex().size_full().justify_center().items_center().child(
            v_flex()
                .w(px(400.))
                .max_w_full()
                .p_8()
                .gap_3()
                .rounded_xl()
                .bg(cx.theme().muted)
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .child("Murmur"),
                )
                .child(
                    div()
                        .mb_3()
                        .text_color(cx.theme().muted_foreground)
                        .child("Sign in to your Mattermost server"),
                )
                .child("Server address")
                .child(Input::new(&self.server))
                .child("Account")
                .child(Input::new(&self.user))
                .child(Input::new(&self.password))
                .when(self.challenge, |form| form.child(Input::new(&self.code)))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("For token sign-in, leave the username blank."),
                )
                .child(
                    Button::new("sign-in")
                        .primary()
                        .label("Sign in")
                        .on_click(cx.listener(|this, _, w, cx| this.login(w, cx))),
                )
                .child(self.notice),
        )
    }
    fn choices(&self, teams: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let query = self.filter.read(cx).value().to_lowercase();
        let (items, selected) = if teams {
            (&self.teams, &self.team)
        } else {
            (&self.channels, &self.channel)
        };
        v_flex().gap_1().children(
            items
                .iter()
                .filter(|r| {
                    teams || self.browser.visible(&r.id) && r.name.to_lowercase().contains(&query)
                })
                .map(|r| {
                    let row = r.clone();
                    div()
                        .id(SharedString::from(r.id.clone()))
                        .cursor_pointer()
                        .rounded_md()
                        .px_3()
                        .py_2()
                        .truncate()
                        .when(r.id == *selected, |d| {
                            d.bg(gpui_kit::rgb(0x002d_6499))
                                .text_color(gpui_kit::rgb(0x00ff_ffff))
                        })
                        .hover(|d| {
                            d.bg(cx.theme().accent)
                                .text_color(cx.theme().accent_foreground)
                        })
                        .when(
                            self.browser
                                .members
                                .get(&r.id)
                                .is_some_and(|m| m.unread > 0),
                            |d| d.font_weight(FontWeight::BOLD),
                        )
                        .child(self.browser.label(r))
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.navigate(&row, teams, w, cx)),
                        )
                }),
        )
    }
    fn sidebar(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .w(px(244.))
            .when(compact, Styled::w_full)
            .flex_shrink_0()
            .h_full()
            .bg(cx.theme().muted)
            .p_3()
            .gap_3()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .child("Murmur"),
            )
            .child(Input::new(&self.filter))
            .child(
                v_flex()
                    .id("navigation")
                    .flex_1()
                    .overflow_y_scroll()
                    .gap_2()
                    .child("Teams")
                    .child(self.choices(true, cx))
                    .child(self.channel_bar(cx))
                    .when(self.browser.panel, |d| d.child(self.directory_panel(cx)))
                    .when(!self.browser.panel, |d| d.child(self.choices(false, cx))),
            )
            .child(
                Button::new("theme")
                    .label(if cx.theme().is_dark() {
                        "Light theme"
                    } else {
                        "Dark theme"
                    })
                    .on_click(cx.listener(|_, _, w, cx| {
                        let mode = if cx.theme().is_dark() {
                            ThemeMode::Light
                        } else {
                            ThemeMode::Dark
                        };
                        Theme::change(mode, Some(w), cx);
                        cx.notify();
                    })),
            )
            .child(div().truncate().text_sm().child(format!(
                "@{}  ·  {}",
                self.names.get(&self.me).map_or("…", String::as_str),
                self.host
            )))
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        Button::new("add")
                            .label("Add account")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(AccountEvent::Add))),
                    )
                    .child(
                        Button::new("logout")
                            .label("Sign out")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save(cx);
                                this.request(Command::Logout);
                                this.notice = "Signing out…";
                                cx.notify();
                            })),
                    ),
            )
    }
    fn post(&self, p: &Post, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = p.id.clone();
        let mine = p.author == self.me;
        let name = if mine {
            "You".into()
        } else {
            self.names.get(&p.author).cloned().unwrap_or_default()
        };
        let root = if p.root.is_empty() {
            p.id.clone()
        } else {
            p.root.clone()
        };
        let label = if p.sending() {
            "Sending…"
        } else if p.failed {
            "Retry"
        } else {
            "Reply"
        };
        let stamp = timestamp(p.time);
        let failed = p.failed.then(|| p.clone());
        h_flex().w_full().when(mine, Styled::justify_end).child(
            v_flex()
                .max_w(relative(0.82))
                .rounded_lg()
                .px_4()
                .py_2()
                .bg(if mine {
                    gpui_kit::rgb(if cx.theme().is_dark() {
                        0x0019_3855
                    } else {
                        0x00dc_eeff
                    })
                    .into()
                } else {
                    cx.theme().muted
                })
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .when(!p.id.is_empty(), |d| {
                            d.child(Button::new(("more", i)).ghost().label("•••").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.toggle_menu(&id);
                                    cx.notify();
                                }),
                            ))
                        })
                        .child(Button::new(("action", i)).ghost().label(label).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(p) = &failed {
                                    this.send(p.clone());
                                } else if !root.is_empty() {
                                    this.reply.clone_from(&root);
                                }
                                cx.notify();
                            }),
                        )),
                )
                .when(!p.root.is_empty(), |d| {
                    d.child(div().text_xs().child("Thread reply"))
                })
                .when(p.pinned, |d| d.child(div().text_xs().child("Pinned")))
                .when(!p.body.is_empty(), |d| d.child(Self::body(p)))
                .children(p.files.iter().map(|f| self.attachment(f, cx)))
                .when(!stamp.is_empty(), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(stamp),
                    )
                })
                .when(!p.reactions.is_empty(), |d| {
                    d.child(
                        div().text_sm().child(
                            p.reactions
                                .iter()
                                .map(|(e, _)| format!(":{e}:"))
                                .collect::<Vec<_>>()
                                .join(" "),
                        ),
                    )
                })
                .when(!p.id.is_empty() && self.tools.menu == p.id, |d| {
                    d.child(self.options(p, cx))
                }),
        )
    }
    fn chat(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let title = self
            .channels
            .iter()
            .find(|r| r.id == self.channel)
            .map_or_else(|| "Select a channel".into(), |r| format!("#  {}", r.name));
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_2()
            .p_4()
            .child(
                h_flex()
                    .justify_between()
                    .when(compact, |d| {
                        d.child(Button::new("back").label("Channels").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.navigation = true;
                                cx.notify();
                            },
                        )))
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(
                        Button::new("refresh")
                            .label("Refresh")
                            .on_click(cx.listener(|this, _, _, _| {
                                if this.channel.is_empty() {
                                    this.request(Command::Teams);
                                } else {
                                    this.request(Command::History(this.channel.clone()));
                                }
                            })),
                    ),
            )
            .child(self.search_panel(cx))
            .when(!self.notice.is_empty(), |d| d.child(self.notice))
            .when(self.tools.query.is_some(), |d| d.child(self.results(cx)))
            .when(self.tools.query.is_none(), |d| {
                d.when(self.timeline.can_prepend(), |d| {
                    d.child(Self::load_older(cx))
                })
                .child(self.history(cx))
                .when(self.timeline.detached(), |d| {
                    d.child(
                        Button::new("latest")
                            .label("Jump to latest")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.timeline.latest();
                                this.scroll.finish();
                                this.request(Command::History(this.channel.clone()));
                                cx.notify();
                            })),
                    )
                })
                .when(self.tools.edit.is_some(), |d| d.child(self.editor(cx)))
                .when(!self.reply.is_empty(), |d| {
                    d.child(
                        Button::new("cancel")
                            .label("Replying in thread   ×")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reply.clear();
                                cx.notify();
                            })),
                    )
                })
                .when(
                    self.state
                        .files
                        .get(&self.channel)
                        .is_some_and(|files| !files.is_empty()),
                    |d| d.child(self.queued_files(cx)),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(Self::attach(cx))
                        .child(Input::new(&self.composer))
                        .child(
                            Button::new("send")
                                .primary()
                                .label("Send")
                                .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx))),
                        ),
                )
            })
    }
}
impl Render for Murmur {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.scroll.sync(&self.timeline.rows);
        let compact = window.viewport_size().width < px(680.);
        let root = h_flex()
            .size_full()
            .when(cfg!(target_os = "android"), |d| d.pt(px(30.)).pb(px(32.)))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground);
        if self.me.is_empty() {
            root.child(self.sign_in(cx))
        } else {
            root.when(!compact || self.navigation, |d| {
                d.child(self.sidebar(compact, cx))
            })
            .when(!compact || !self.navigation, |d| {
                d.child(self.chat(compact, cx))
            })
        }
    }
}
/// Start Murmur on the supplied GPUI platform.
pub fn run(application: gpui_kit::Application, notify: fn()) {
    application
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            // Some Android images only ship Roboto, outside the GPUI fallback stack.
            #[cfg(target_os = "android")]
            if cx
                .text_system()
                .add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!(
                    "../android/fonts/DejaVuSans.ttf"
                ))])
                .is_err()
            {
                cx.quit();
                return;
            }
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1100.), px(760.)),
                        cx,
                    ))),
                    ..Default::default()
                },
                cx,
                move |w, cx| {
                    w.set_window_title("Murmur");
                    cx.new(|cx| accounts::Accounts::new(w, cx, notify))
                },
            )
            .detach_and_log_err(cx);
        });
}

fn timestamp(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms).map_or_else(
        |_| String::new(),
        |time| {
            time.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%b %-d · %H:%M")
                .to_string()
        },
    )
}

#[cfg(target_os = "android")]
pub use murmur_core::set_data_path;
