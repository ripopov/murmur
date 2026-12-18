mod accounts;
mod appearance;
mod archive;
mod art;
mod attention;
mod bookmarks;
mod burn;
use accounts::AccountEvent;
mod chat;
mod chats;
mod chrome;
mod complete;
mod composer;
mod conversation;
mod direct;
mod directory;
mod discover;
mod drafts;
mod edit;
mod files;
mod forward;
mod gallery;
mod groups;
mod history;
mod idle;
mod integration;
mod manage;
mod markdown;
use murmur_core::markup;
mod mentions;
mod message;
mod navigation;
mod network;
mod notifications;
mod overview;
mod panes;
mod picker;
mod placement;
mod playback;
mod profiles;
mod quote;
mod results;
mod schedule;
mod search;
mod security;
mod shell;
mod shutdown;
mod sidebar;
mod signals;
mod signin;
mod sound;
mod spelling;
mod status;
mod teams;
mod theme;
mod threads;
mod transfers;
mod voice;
use gpui_kit::{
    AppContext, Entity, Task, TaskExt, Window,
    component::{
        ActiveTheme, h_flex,
        input::{InputEvent, InputState, TextareaState},
    },
    prelude::*,
    px,
};
use history::History;
use murmur_core::{
    Command, Event, Item, Login, Post, Timeline, Workspace, connect_with_notifications, outgoing,
};
use profiles::Contacts;

struct Murmur {
    panes: panes::Panes,
    bookmarks: bookmarks::Bar,
    integrations: integration::Interactions,
    burn: burn::State,
    transfers: transfers::Transfers,
    voice: Option<voice::Recorder>,
    player: Option<playback::Player>,
    gallery: gallery::Gallery,
    importing: std::collections::HashMap<String, usize>,
    preview_id: String,
    preview: Option<files::Viewer>,
    browser: directory::Browser,
    frame: shell::Frame,
    directs: murmur_core::direct::Directs,
    search: Entity<InputState>,
    panel: search::SearchPanel,
    mentions: mentions::Panel,
    overview: overview::Overview,
    signals: signals::Session,
    network: network::State,
    manage: Option<manage::Panel>,
    team_picker: Option<teams::Picker>,
    discovery: Option<discover::Picker>,
    archive: Option<archive::Panel>,
    appearance: Option<appearance::Panel>,
    server_themes: murmur_core::appearance::server::Themes,
    chat_picker: Option<chats::Picker>,
    groups: Option<groups::Panel>,
    security: Option<security::Panel>,
    admission: Option<security::Gate>,
    notifications: Option<notifications::Form>,
    waiting_alerts: std::collections::VecDeque<murmur_core::alerts::Incoming>,
    access_revision: u64,
    tools: conversation::Tools,
    auth: signin::Form,
    composer: Entity<TextareaState>,
    shelf: chat::Shelf,
    config: murmur_core::Capabilities,
    formatting: composer::Formatting,
    completion: complete::Completion,
    proof: spelling::Proof,
    picker: Option<picker::Picker>,
    art: art::Art,
    filter: Entity<InputState>,
    category: Entity<InputState>,
    commands: Option<async_channel::Sender<Command>>,
    worker: Option<Task<()>>,
    me: String,
    owner: gpui_kit::WeakEntity<accounts::Accounts>,
    account_key: String,
    host: String,
    pending_link: Option<murmur_core::links::Destination>,
    notice: &'static str,
    teams: Vec<Item>,
    team_icons: teams::Icons,
    channels: Vec<Item>,
    team: String,
    channel: String,
    contacts: Contacts,
    timeline: Timeline,
    scroll: History,
    foreground: std::rc::Rc<std::cell::Cell<bool>>,
    state: Workspace,
    saver: Option<murmur_core::Writer>,
    reply: String,
    inbox: threads::Inbox,
    drafts: drafts::Panel,
    schedule: schedule::Panel,
    navigation: bool,
    tab_view: navigation::View,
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
    fn make_composer(window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .submit_on_enter(true)
                .placeholder("Write a message…")
        });
        let main = window.window_handle();
        let owner = cx.weak_entity();
        gpui_kit::App::subscribe(cx, &composer, move |source, ev: &InputEvent, cx| {
            let Some(view) = owner.upgrade() else {
                return;
            };
            let id = source.entity_id();
            let handle = view.read(cx).panes.host(id).unwrap_or(main);
            let _ = handle.update(cx, |_, w, cx| {
                view.update(cx, |this, cx| {
                    this.in_chat(id, |this| {
                        if matches!(ev, InputEvent::Change) {
                            this.typing_changed(w, cx);
                            this.save(cx);
                            this.complete(cx);
                            this.proofread(true, cx);
                            cx.notify();
                        } else if this.message_enter(false, ev, w, cx) {
                            this.submit(w, cx);
                        }
                    })
                })
            });
        })
        .detach();
        composer
    }
    fn make_search(window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let search = input("Search messages", window, cx);
        cx.subscribe_in(
            &search,
            window,
            |this, _, ev: &InputEvent, w, cx| match ev {
                InputEvent::Change => this.search_changed(w, cx),
                InputEvent::PressEnter { .. } => this.search(cx),
                _ => {}
            },
        )
        .detach();
        search
    }
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        notify: fn(),
        login: Option<Login>,
        owner: gpui_kit::WeakEntity<accounts::Accounts>,
    ) -> Self {
        Self::observe_account(window, cx);
        let composer = Self::make_composer(window, cx);
        let filter = input("Find channels", window, cx);
        cx.subscribe_in(&filter, window, |this, _, ev: &InputEvent, w, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.jump_first(w, cx);
            }
            cx.notify();
        })
        .detach();
        let category = input("Category name", window, cx);
        cx.subscribe(&category, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let search = Self::make_search(window, cx);
        let mut view = Self {
            panes: panes::Panes::default(),
            bookmarks: bookmarks::Bar::default(),
            integrations: integration::Interactions::default(),
            burn: burn::State::default(),
            transfers: transfers::Transfers::default(),
            voice: None,
            player: None,
            gallery: gallery::Gallery::default(),
            importing: std::collections::HashMap::new(),
            preview_id: String::new(),
            preview: None,
            browser: directory::Browser::default(),
            frame: shell::Frame::default(),
            directs: murmur_core::direct::Directs::default(),
            search,
            panel: search::SearchPanel::new(window, cx),
            mentions: mentions::Panel::default(),
            overview: overview::Overview::default(),
            signals: signals::Session::default(),
            network: network::State::default(),
            manage: None,
            team_picker: None,
            discovery: None,
            archive: None,
            appearance: None,
            server_themes: murmur_core::appearance::server::Themes::default(),
            chat_picker: None,
            groups: None,
            security: None,
            admission: None,
            notifications: None,
            waiting_alerts: std::collections::VecDeque::new(),
            access_revision: 0,
            tools: conversation::Tools::default(),
            auth: signin::Form::new(window, cx),
            composer,
            shelf: chat::Shelf::None,
            config: murmur_core::Capabilities::default(),
            formatting: composer::Formatting::default(),
            completion: complete::Completion::default(),
            proof: spelling::Proof::default(),
            picker: None,
            art: art::Art::default(),
            filter,
            category,
            commands: None,
            worker: None,
            me: String::new(),
            owner,
            account_key: String::new(),
            notice: "",
            host: String::new(),
            pending_link: None,
            teams: vec![],
            team_icons: teams::Icons::default(),
            channels: vec![],
            team: String::new(),
            channel: String::new(),
            contacts: Contacts::default(),
            timeline: Timeline::default(),
            scroll: History::default(),
            foreground: std::rc::Rc::default(),
            state: Workspace::default(),
            saver: None,
            reply: String::new(),
            inbox: threads::Inbox::default(),
            drafts: drafts::Panel::default(),
            schedule: schedule::Panel::default(),
            navigation: true,
            tab_view: navigation::View::default(),
            notify,
        };
        cx.on_release(|v, cx| {
            v.panes.close_all(cx);
            v.gallery.clear();
            v.gallery.release(cx);
        })
        .detach();
        if let Some(login) = login {
            view.restore_login(login, window, cx);
        } else {
            gpui_kit::Focusable::focus_handle(view.auth.server.read(cx), cx).focus(window, cx);
        }
        view
    }
    fn cover_private(&mut self) {
        self.transfers.leave_downloads();
        if let Some(p) = &mut self.security {
            p.cover_token();
        }
        self.burn.cover();
    }
    fn observe_account(window: &mut Window, cx: &mut Context<Self>) {
        let mut backgrounded = None;
        cx.observe_window_activation(window, move |v, w, cx| {
            if !w.is_window_active() {
                backgrounded = Some(std::time::Instant::now());
                if let Some(p) = &mut v.security {
                    p.cover_token();
                }
                v.cancel_recording();
            } else if !v.me.is_empty() {
                v.network.hint();
                v.request(Command::CheckSession);
            } else if backgrounded
                .take()
                .is_some_and(|at| at.elapsed() >= std::time::Duration::from_secs(1))
            {
                // Initial focus and brief activation changes during startup
                // must not skip the first scheduled token check.
                v.connection_hint(w, cx);
            }
            cx.notify();
        })
        .detach();
        cx.observe_in(&cx.entity(), window, |v, _, w, cx| {
            v.sync_tabs();
            v.sync_panes(w, cx);
        })
        .detach();
    }
    fn start(&mut self, mut login: Option<Login>, window: &Window, cx: &Context<Self>) {
        self.auth.issue = None;
        if let Some(login) = &mut login {
            if let Err(message) = self.auth.bind(login) {
                self.notice = message;
                self.auth.issue = Some(message.into());
                return;
            }
            login
                .server
                .trim()
                .trim_end_matches('/')
                .clone_into(&mut self.host);
        }
        let (commands, events) = connect_with_notifications(login, self.notify);
        self.commands = Some(commands);
        let main = window.window_handle();
        self.worker = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let Some(view) = this.upgrade() else {
                    break;
                };
                cx.update(|cx| {
                    let app = view.read(cx);
                    let window = app
                        .pane_target(&event)
                        .and_then(|id| app.panes.host(id))
                        .unwrap_or(main);
                    let _ = window.update(cx, |_, w, cx| {
                        view.update(cx, |v, cx| {
                            v.apply(event, w, cx);
                            v.gallery.release(cx);
                            cx.notify();
                        });
                    });
                });
            }
        }));
    }
    fn request(&self, cmd: Command) {
        if let Some(tx) = &self.commands {
            let _ = tx.try_send(cmd);
        }
    }
    fn team(&mut self, id: String) {
        self.team_theme_changed(&id);
        self.team_icons.retry(&id);
        self.discovery = None;
        self.archive = None;
        self.chat_picker = None;
        self.burn = burn::State::default();
        self.tab_view.restoring = None;
        self.cancel_recording();
        self.stop_playback();
        self.gallery.clear();
        self.integrations = integration::Interactions::default();
        self.completion.disarm();
        self.completion.invalidate_members();
        self.leave_typing();
        self.contacts.close();
        self.browser = directory::Browser::default();
        self.team = id;
        self.tools.feed.close();
        self.shelf = chat::Shelf::None;
        self.tools.link = None;
        self.channels.clear();
        self.channel.clear();
        self.bookmarks = bookmarks::Bar::default();
        self.reply.clear();
        self.inbox.reset();
        self.schedule = schedule::Panel::default();
        self.refresh_scheduled();
        self.refresh_threads();
        self.timeline = Timeline::default();
        self.request(Command::Channels(self.access_revision, self.team.clone()));
    }
    fn save(&mut self, cx: &Context<Self>) {
        if self.channel.is_empty() {
            return;
        }
        if !self.panes.scoped {
            self.state.team.clone_from(&self.team);
            self.state.channel.clone_from(&self.channel);
            self.state.thread.clone_from(&self.reply);
        }
        let slot = self.slot();
        let body = self.composer.read(cx).value();
        if !self.completion.as_literal(&slot, &body) {
            self.completion.disarm();
        }
        if self.state.drafts.get(&slot).map_or("", String::as_str) == body.as_str() {
            self.persist();
        } else {
            self.state.edit(&slot, body.to_string());
            self.draft_changed(&slot, cx);
        }
    }
    fn persist(&self) {
        if let Some(tx) = &self.saver {
            tx.submit(self.state.clone());
        }
    }
    fn channel(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        self.open_conversation(id, String::new(), w, cx);
    }
    fn slot(&self) -> String {
        Workspace::slot(&self.channel, &self.reply)
    }
    fn open_conversation(
        &mut self,
        id: String,
        root: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save(cx);
        self.cancel_recording();
        self.stop_playback();
        if self.gallery.visible(w) {
            self.gallery.close();
        }
        self.completion.disarm();
        self.leave_typing();
        self.panes.focused = None;
        self.burn = burn::State::default();
        if self.recover_thread(&id, &root, w, cx) {
            return;
        }
        if self.channel != id {
            self.completion.invalidate_members();
            self.signals.members = None;
            self.load_members(id.clone());
        }
        let slot = Workspace::slot(&id, &root);
        self.drafts.close();
        if let Some(member) = self.browser.members.get(&id) {
            self.state
                .remember_room(&id, if member.direct() { "" } else { &self.team });
        }
        let changed = self.channel != id;
        self.show_direct(&id, None);
        self.channel = id;
        if changed {
            self.bookmarks = bookmarks::Bar::default();
            self.load_bookmarks();
        }
        self.reply = root;
        self.inbox.open = false;
        self.shelf = chat::Shelf::None;
        self.completion.clear();
        self.picker = None;
        self.formatting = composer::Formatting::default();
        self.notice = "";
        self.inbox.active = self.inbox.queue.find(&self.reply).cloned();
        if !cfg!(target_os = "android") && self.foreground.get() {
            gpui_kit::Focusable::focus_handle(self.composer.read(cx), cx).focus(w, cx);
        }
        let draft = self.state.drafts.get(&slot).cloned().unwrap_or_default();
        let placeholder = if self.reply.is_empty() {
            format!("Write to {}…", self.channel_name())
        } else {
            "Reply to this thread…".into()
        };
        self.composer.update(cx, |p, cx| {
            p.set_placeholder(placeholder, w, cx);
        });
        self.reset_composer(draft, w, cx);
        self.contacts.close();
        self.preview_id.clear();
        self.preview = None;
        self.tools.feed.close();
        self.tools.menu.clear();
        self.tools.edit = None;
        self.tools.selection = None;
        self.tools.reminder = None;
        self.tools.priority = false;
        self.tools.link = None;
        self.tools.deleting.clear();
        self.save(cx);
        self.timeline = Timeline::default();
        self.scroll = History::new(cx, self.composer.entity_id());
        self.seed_history();
    }
    fn seed_history(&mut self) {
        let slot = self.slot();
        let accepts =
            |p: &Post| p.root == self.reply || self.reply.is_empty() && !self.inbox.collapsed;
        let cached: Vec<_> = self
            .state
            .cached(&slot)
            .iter()
            .filter(|p| accepts(p))
            .cloned()
            .collect();
        self.timeline.seed(&cached);
        for p in self.state.pending(&self.channel).filter(|p| accepts(p)) {
            self.timeline.merge(p.clone());
        }
        if self.inbox.collapsed && !self.reply.is_empty() {
            self.scroll.reading =
                murmur_core::Reading::thread(self.team.clone(), self.reply.clone());
            self.inspect_thread();
        }
        self.refresh_history();
    }
    fn merge(&mut self, channel: &str, posts: Vec<Post>) {
        let mut updated = false;
        if channel == self.channel {
            self.authors(&posts);
        }
        for p in posts {
            if let Some(row) = self.browser.members.get_mut(channel)
                && !p.id.is_empty()
                && (p.root.is_empty() || !self.inbox.collapsed)
            {
                row.last_post = row.last_post.max(p.time);
            }
            updated |= self.state.reconcile(&p);
            if channel == self.channel {
                self.route_post(p);
            }
        }
        if channel == self.channel && !self.timeline.detached() {
            self.state.cache(&self.slot(), &self.timeline.rows);
            updated = true;
        }
        if updated {
            self.persist();
        }
    }
    fn set_saved(&mut self, id: String, enabled: bool) {
        if enabled {
            self.tools.saved.insert(id);
            if self.tools.feed.query.is_none() {
                self.notice = "Saved";
            }
        } else {
            self.tools.saved.remove(&id);
            if matches!(self.tools.feed.query, Some(murmur_core::Collection::Saved)) {
                self.tools.feed.remove(&id);
            }
            if self.tools.feed.query.is_none() {
                self.notice = "Removed from Saved";
            }
        }
    }
    fn apply(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        let before = self.badge_count();
        let preview = if matches!(
            event,
            Event::LiveEdit(_) | Event::Deleted(_) | Event::Bookmarks(..)
        ) {
            self.gallery.origin.clone()
        } else {
            None
        };
        let refresh = matches!(
            event,
            Event::History(..)
                | Event::Posts(..)
                | Event::LiveEdit(_)
                | Event::Deleted(_)
                | Event::Burn(..)
                | Event::BurnChanged(_)
        );
        match &event {
            Event::SignedIn(..) | Event::Rejected(_) => self.admission = None,
            Event::SignedOut | Event::Expired(_) | Event::Disconnected(_) => {
                self.admission = None;
                self.burn = burn::State::default();
                self.groups = None;
                self.appearance = None;
                self.security = None;
            }
            Event::Socket(None) | Event::Reconnected(_) => self.burn.cover(),
            _ => {}
        }
        self.archive_observe(&event, cx);
        self.observe_membership(&event);
        self.observe_overview(&event);
        self.observe_indicator(&event, cx);
        self.observe_alerts(&event, w, cx);
        self.observe_playback(&event, cx);
        if let Some(id) = self.pane_target(&event) {
            self.in_chat(id, |v| v.route_event(event, w, cx));
        } else {
            self.broadcast_panes(&event);
            self.route_event(event, w, cx);
        }
        if preview.is_some() && !self.gallery.open() {
            self.return_from_gallery(preview, w, cx);
        }
        if refresh {
            self.refresh_burn(cx);
        }
        if before != self.badge_count() {
            cx.emit(AccountEvent::Label);
        }
    }
    fn route_event(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Enrolled(id, result) => self.enrolled(id, result, w, cx),
            Event::Document(ticket, result) => self.received_document(ticket, result, w, cx),
            Event::ConfigChanged => self.request(Command::RefreshConfig),
            Event::ClientConfig(Ok(update)) => {
                self.update_policy(update.themes, cx);
                self.update_picker(update.gifs, update.emoji, w, cx);
            }
            Event::ClientConfig(Err(_)) => (),
            Event::ThemeSnapshot(id, result) => self.theme_snapshot(id, result, cx),
            Event::ThemeSaved(ticket, result) => self.theme_saved(ticket, result, w, cx),
            Event::TeamIcon(stamp, result) => self.team_icons.receive(stamp, result, cx),
            Event::Image(job, result) => self.received_image(job, result),
            Event::Inline(job, result) => self.receive_art(job, result, cx),
            Event::Preview(id, view) if id == self.preview_id => {
                self.preview = Some(view.into());
                self.tools.result_list.invalidate();
                self.scroll.invalidate();
            }
            Event::Voice(id, result) => self.ready_recording(id, result, w, cx),
            Event::Playback(id, file) => self.media_ready(id, file, w, cx),
            Event::OpenDialog(open) => self.receive_dialog(open, w, cx),
            Event::Dialog(ticket, result) => self.dialog_result(ticket, result, w, cx),
            Event::Interacted(ticket, reply) => self.interacted(ticket, reply, w, cx),
            Event::Choices(id, rows) => self.choices_result(id, rows, w, cx),
            Event::Burn(ticket, reply) => self.burn_result(ticket, reply, w, cx),
            Event::BurnChanged(change) => self.burn_changed(change),
            Event::Bookmarks(channel, id, result) => {
                self.received_bookmarks(&channel, id, result, w, cx);
            }
            Event::BookmarksChanged(channel) if channel.is_empty() || self.channel == channel => {
                self.load_bookmarks();
            }
            Event::Downloads(id, result) => self.download_reply(id, result, cx),
            Event::Transfer(update) => {
                if let Some(form) = self.burn.form.as_mut() {
                    form.progress(&update);
                }
                self.bookmarks.progress(&update);
                self.transferred(update);
            }
            Event::Visibility(write, result) => self.direct_changed(&write, result, w, cx),
            Event::Access(change) => self.access_changed(change, w, cx),
            Event::Managed(ticket, scope, result) => self.managed(ticket, &scope, result, w, cx),
            Event::AlertSettings(ticket, result) => self.notification_result(ticket, result, w, cx),
            Event::Overview(ticket, data) => self.receive_overview(ticket, data, cx),
            Event::Expired(account) => self.replace_session(
                Login {
                    server: account.server.clone(),
                    expected: Some(account),
                    ..Login::default()
                },
                cx,
            ),
            Event::Disconnected(login) => self.replace_session(*login, cx),
            other => self.apply_account(other, w, cx),
        }
    }
    fn authenticated(
        &mut self,
        me: String,
        state: Workspace,
        saver: Option<murmur_core::Writer>,
        config: murmur_core::Capabilities,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.auth.bound.as_ref().map(|a| a.id().to_owned());
        let alias = self.auth.accepted(w, cx);
        self.inbox.collapsed = config.collapsed;
        self.config = config;
        self.server_themes = murmur_core::appearance::server::Themes::default();
        self.state = state;
        self.proof = spelling::Proof::default();
        self.proofread(false, cx);
        if let Some(writer) = &saver {
            shutdown::observe(writer.drain(), cx);
        }
        self.saver = saver;
        self.me = me;
        self.transfers = transfers::Transfers::default();
        self.team_icons = teams::Icons::default();
        self.reload_downloads();
        if let Ok(base) = murmur_core::auth::address(&self.host) {
            self.host = base;
        }
        self.account_key =
            previous.unwrap_or_else(|| murmur_core::Account::verified_id(&self.host, &self.me));
        cx.emit(AccountEvent::Ready(alias));
        self.load_profiles([self.me.clone()], false);
        cx.emit(AccountEvent::Label);
        self.notice = "";
        self.request(Command::Teams(self.access_revision));
        self.sync_preferences();
    }
    fn replace_session(&mut self, login: Login, cx: &mut Context<Self>) {
        self.save(cx);
        self.commands = None;
        self.saver = None;
        self.end_account_session();
        cx.emit(AccountEvent::Reconnect(Box::new(login)));
    }
    fn end_account_session(&mut self) {
        self.network = network::State::default();
        self.server_themes = murmur_core::appearance::server::Themes::default();
        self.appearance = None;
        self.cancel_recording();
        self.stop_playback();
        self.gallery.clear();
        self.transfers = transfers::Transfers::default();
        self.team_icons = teams::Icons::default();
        self.integrations = integration::Interactions::default();
        self.proof = spelling::Proof::default();
        self.manage = None;
    }
    fn apply_account(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::SignedIn(me, state, saver, config) => {
                self.authenticated(me, *state, saver, config, w, cx);
            }
            e @ (Event::Preferences(..) | Event::PreferencesChanged | Event::SearchWritten(..)) => {
                self.preference_event(e, cx);
            }
            e @ (Event::Drafts(_) | Event::DraftsChanged | Event::DraftPreference(_)) => {
                self.draft_event(e, w, cx);
            }
            Event::Schedule(team, ticket, reply) => {
                self.schedule_reply(&team, ticket, reply, w, cx);
            }
            Event::ScheduleChanged => self.refresh_scheduled(),
            Event::Custom(reply) => self.artwork(reply, cx),
            Event::MentionScope(id, roster) => self.receive_members(id, roster, cx),
            Event::Required(stage) => self.require(stage, w, cx),
            Event::AnswerRejected(message) => self.setup_error(message, w, cx),
            Event::Discovered(reply) if self.chat_picker.is_some() => {
                self.chat_results(*reply, w, cx);
            }
            Event::Discovered(reply) => self.discovered(*reply, w, cx),
            Event::Security(id, reply) => self.access_result(id, reply, w, cx),
            Event::GroupsChanged => self.group_refresh(cx),
            Event::Groups(id, reply) => self.group_response(id, reply, w, cx),
            Event::SearchHints(id, rows) => self.found_hints(id, rows, cx),
            Event::Suggestions(generation, rows) => self.suggestions(generation, rows),
            Event::Executed(job, result) => self.executed(&job, result, w, cx),
            Event::Prepared(slot, n, result) => self.prepared(&slot, n, result, cx),
            Event::SignedOut => {
                self.end_account_session();
                cx.emit(AccountEvent::Remove);
            }
            Event::Rejected(e) => self.login_rejected(e, w, cx),
            Event::Notice(e) => self.notice = e,
            Event::Network(link) => self.observe_link(link, cx),
            Event::Polled(reply) => self.polled(reply, w, cx),
            Event::Reconnecting(delay, reason) => self.reconnecting(delay, reason, cx),
            Event::Connected => self.connected(None),
            Event::Reconnected(gap) => self.connected(Some(gap)),
            Event::Teams(rev, rows, icons) if rev == self.access_revision => {
                self.team_icons.replace(icons);
                self.team_list(rows, w, cx);
            }
            e @ (Event::Activity(..)
            | Event::Counts(..)
            | Event::Member(..)
            | Event::UnreadFrom(..)
            | Event::Channels(..)
            | Event::Categories(..)
            | Event::CategoriesChanged(_)
            | Event::Opened(..)
            | Event::Found(..)
            | Event::Updated(..)) => self.directory_event(e, w, cx),
            e @ (Event::Threads(..)
            | Event::ThreadState(..)
            | Event::ThreadsChanged(_)
            | Event::Parent(_)
            | Event::Followed(..)) => self.thread_event(e),
            e @ (Event::Socket(_)
            | Event::Typing(_)
            | Event::Participants(..)
            | Event::MemberCount(..)
            | Event::Posts(..)
            | Event::LiveEdit(_)) => self.signal_event(e, cx),
            e @ (Event::Profiles(_)
            | Event::ProfileChanged(_)
            | Event::ProfileSaved(_)
            | Event::Availability(..)
            | Event::Picture(..)
            | Event::Presence(..)
            | Event::RecentStatuses(..)) => {
                self.profile_event(e, cx);
                self.pending_alerts(w, cx);
                self.continue_link(w, cx);
            }
            Event::Marked(mark, result) => self.mark_confirmed(&mark, result),
            Event::Archived(reply) => self.archive_response(*reply, w, cx),
            Event::History(q, page) => self.history_received(&q, page),
            Event::Reaction(id, emoji, user, add) => {
                if self.timeline.react(&id, emoji, user, add) {
                    self.scroll.invalidate();
                }
            }
            Event::Private(note) => self.private_note(note),
            Event::Acknowledged(row) => self.receipt(&row),
            Event::Reminded(ticket, result) => self.reminded(ticket, result, w, cx),
            Event::Forward(ticket, reply) => self.forward_reply(ticket, reply, w, cx),
            Event::Located(ticket, result) => self.located(ticket, result, w, cx),
            Event::Revised(ticket, result) => self.revised(ticket, result, w, cx),
            Event::Saved(id, enabled) => self.set_saved(id, enabled),
            e => self.post_update(e),
        }
    }
    fn post_update(&mut self, event: Event) {
        match event {
            Event::Destinations(ticket, rooms) => self.mentions.receive(ticket, rooms),
            Event::Collection(query, result) if self.tools.feed.accepts(&query) => {
                if let Ok(batch) = &result {
                    self.authors(&batch.rows);
                    self.load_profiles(
                        batch
                            .files
                            .iter()
                            .map(|f| f.uploader.clone())
                            .filter(|id| !id.is_empty()),
                        false,
                    );
                    if matches!(self.tools.feed.query, Some(murmur_core::Collection::Saved)) {
                        self.tools
                            .saved
                            .extend(batch.rows.iter().map(|p| p.id.clone()));
                    }
                }
                self.tools.feed.apply(&query, result);
            }
            Event::Changed(p, msg) if p.channel == self.channel => {
                self.route_post(p);
                self.scroll.invalidate();
                self.notice = msg;
            }
            Event::Deleted(p) => {
                self.gallery.deleted(&p);
                if self.tools.edit.as_ref().is_some_and(|e| e.targets(&p.id)) {
                    self.tools.edit = None;
                    self.notice = "The edited post was deleted";
                }
                self.state.remove_cached(&p);
                self.persist();
                if p.channel == self.channel {
                    if p.id == self.reply {
                        self.timeline.parent = None;
                        self.notice = "The original message was deleted";
                    }
                    self.update_parent(&p);
                    self.timeline.delete(&p);
                }
                self.tools.feed.remove(&p.id);
            }

            _ => {}
        }
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.voice.is_some() {
            return;
        }
        if self.pasting(false) {
            self.notice = "Wait for the paste to finish";
            cx.notify();
            return;
        }
        if self.importing.contains_key(&self.slot()) {
            self.notice = "Wait for attachments to finish preparing";
            cx.notify();
            return;
        }
        let body = self.composer.read(cx).value().to_string();
        if self.channel.is_empty()
            || (body.trim().is_empty()
                && self.state.files.get(&self.slot()).is_none_or(Vec::is_empty))
        {
            return;
        }
        if (self.drafts.open && !self.in_window()) || self.state.conflict(&self.slot()).is_some() {
            self.notice = "Choose a draft version before sending";
            cx.notify();
            return;
        }
        if self.draft_length(&body) > self.config.post_limit {
            self.notice = "Message exceeds the server limit";
            cx.notify();
            return;
        }
        if self
            .state
            .files
            .get(&self.slot())
            .is_some_and(|files| files.len() > murmur_core::Selection::LIMIT)
        {
            self.notice = murmur_core::Selection::TOO_MANY;
            cx.notify();
            return;
        }
        let priority = self.priority();
        if let Some(msg) = priority.problem(&self.config, &self.reply, &body) {
            self.notice = msg;
            cx.notify();
            return;
        }
        let quoting = self.state.quotes.contains_key(&self.slot()) || priority.active();
        if !quoting
            && body.starts_with('/')
            && !body.starts_with("//")
            && body.len() > 1
            && !self.completion.as_literal(&self.slot(), &body)
        {
            self.invoke(body, None, w, cx);
            return;
        }
        if !quoting
            && let Some((name, _)) = murmur_core::reaction_expression(&body)
            && (murmur_core::emoji::lookup(name).is_some() || self.art.records.contains_key(name))
            && self.state.files.get(&self.slot()).is_none_or(Vec::is_empty)
            && let Some(p) = self
                .timeline
                .last_message(&self.channel, &self.reply, None)
                .cloned()
        {
            self.invoke(body, Some(p), w, cx);
            return;
        }
        let mut p = outgoing(
            self.channel.clone(),
            self.me.clone(),
            body,
            self.reply.clone(),
        );
        self.completion.clear_failure(&self.slot());
        self.completion.clear();
        self.picker = None;
        self.formatting = composer::Formatting::default();
        if !self.state.compose.pinned {
            self.state.compose.toolbar = false;
        }
        self.tools.priority = false;
        self.state.submit(&mut p);
        self.delay_drafts(cx);
        self.dispatch(p);
        self.reset_composer(String::new(), w, cx);
        cx.notify();
    }
    fn retry(&mut self, key: &str) {
        if let Some(post) = self.state.retry_pending(key) {
            self.dispatch(post);
        }
    }
    fn dispatch(&mut self, p: Post) {
        self.persist();
        self.timeline.merge(p.clone());
        let control = self.transfers.upload(&p);
        self.request(Command::Send(p, control));
        self.scroll.invalidate();
        self.scroll.finish();
    }
    fn navigate(&mut self, row: &Item, team: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.pending_link = None;
        self.save(cx);
        self.drafts.close();
        self.inbox.open = false;
        if team {
            self.reset_composer(String::new(), w, cx);
        }
        if team {
            self.team(row.id.clone());
        } else {
            self.filter.update(cx, |s, cx| s.set_value("", w, cx));
            if self.channel == row.id && self.reply.is_empty() {
                self.contacts.close();
                self.tools.feed.close();
            } else {
                self.channel(row.id.clone(), w, cx);
            }
            self.navigation = false;
            self.browser.panel = false;
            self.browser.popup = sidebar::Popup::None;
        }
        cx.notify();
    }
}
impl Murmur {
    fn attachment_width(&self, width: f32, cx: &Context<Self>) -> f32 {
        let max = if self.bubbles() {
            self.state
                .appearance
                .layout
                .measure(theme::fonts::average(cx), width)
                .maximum
        } else {
            width
        };
        (max - 100.).clamp(48., 648.)
    }
}
impl Render for Murmur {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::fonts::measure(window, cx);
        self.gallery.release(cx);
        self.scroll.sync(&self.timeline.rows);
        self.tools.result_list.sync(&self.tools.feed);
        self.observe_reads(window, cx);
        let compact = sidebar::compact(window);
        let viewport = crate::chrome::viewport(window);
        let width = f32::from(viewport.width)
            - if compact {
                0.
            } else {
                f32::from(sidebar::width(cx.theme().font_size))
            };
        let standard = self
            .state
            .appearance
            .workspace
            .standard(f32::from(viewport.width), f32::from(viewport.height))
            && !compact;
        self.frame = shell::Frame {
            standard,
            pane: if self.dock_id().is_some() && self.chat_visible(window) {
                let capacity = u16::try_from(u32::from(px(width))).unwrap_or(u16::MAX);
                width - f32::from(self.state.tabs.dock_width(capacity, 460))
            } else {
                width
            },
        };
        self.gallery.display_scale(window.scale_factor());
        self.gallery.available = self.attachment_width(width, cx);
        let root = h_flex()
            .size_full()
            .when(cfg!(target_os = "android"), |d| d.pt(px(30.)).pb(px(32.)))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground);
        if let Some(gate) = &self.admission {
            root.child(gate.render(self, compact, cx))
        } else if self.me.is_empty() {
            root.child(self.sign_in(window, cx))
        } else if self.dialog_open() {
            root.child(self.show_dialog(cx))
        } else if let Some(form) = &self.burn.form {
            root.child(form.render(self, cx))
        } else if let Some(form) = &self.notifications {
            root.child(form.render(compact, cx))
        } else if self.gallery.visible(window) {
            root.child(self.gallery_view(window, cx))
        } else if self.bookmarks.open {
            root.child(self.bookmark_panel(cx))
        } else if let Some(form) = &self.network.panel {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.appearance {
            root.child(form.render(window, compact, cx))
        } else if let Some(form) = &self.security {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.groups {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.archive {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.chat_picker {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.discovery {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.team_picker {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.manage {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.schedule.form {
            root.child(form.render(self, compact, cx))
        } else if let Some(form) = &self.tools.forward {
            root.child(form.render(self, compact, cx))
        } else {
            root.child(
                gpui_kit::component::v_flex()
                    .size_full()
                    .when(standard, |d| d.child(self.workspace_header(cx)))
                    .child(
                        gpui_kit::div()
                            .flex_1()
                            .min_h_0()
                            .child(self.workspace_view(compact, width, window, cx)),
                    ),
            )
        }
    }
}

impl Murmur {
    fn workspace_view(
        &mut self,
        compact: bool,
        width: f32,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        h_flex()
            .size_full()
            .when(!compact || self.navigation, |d| {
                d.child(self.sidebar(compact, cx))
            })
            .when(!compact || !self.navigation, |root| {
                let d = gpui_kit::component::v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .when(self.state.tabs.visible(), |d| d.child(self.tab_bar(cx)));
                let center = if self.contacts.open() {
                    d.child(self.profile(cx))
                } else if self.drafts.open && self.schedule.open {
                    d.child(self.scheduled_view(compact, cx))
                } else if self.drafts.open {
                    d.child(self.drafts_view(compact, cx))
                } else if self.inbox.open {
                    d.child(self.threads_view(compact, cx))
                } else {
                    d.child(self.chat(
                        compact
                            || width < (40. * f32::from(cx.theme().font_size)).max(645.)
                            || self.dock_id().is_some(),
                        compact,
                        cx,
                    ))
                };
                let center = gpui_kit::div()
                    .size_full()
                    .flex_1()
                    .min_w_0()
                    .capture_any_mouse_down(cx.listener(|v, _, _, _| v.panes.focused = None))
                    .child(center)
                    .into_any();
                root.child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(self.split_view(center, width, window, cx)),
                )
            })
    }
}

fn install_quit(cx: &mut gpui_kit::App) {
    cx.intercept_keystrokes(|event, w, cx| {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control && modifiers.shift && !modifiers.alt && event.keystroke.key == "q" {
            cx.stop_propagation();
            w.prevent_default();
            cx.quit();
        }
    })
    .detach();
    #[cfg(target_os = "linux")]
    {
        use async_signal::{Signal, Signals};
        use futures_lite::StreamExt;
        if let Ok(mut signals) = Signals::new([Signal::Term, Signal::Int]) {
            cx.spawn(async move |cx| {
                if signals.next().await.is_some() {
                    cx.update(|app| app.quit());
                }
            })
            .detach();
        }
    }
}

/// Start Murmur on the supplied GPUI platform.
pub fn run(application: gpui_kit::Application, notify: fn()) {
    run_with_links(application, notify, None);
}
/// Open the main window and handle links received from the desktop.
pub fn run_with_links(
    application: gpui_kit::Application,
    notify: fn(),
    links: Option<async_channel::Receiver<String>>,
) {
    let saves = shutdown::Saves::default();
    let pending = saves.clone();
    let startup = application
        .background_executor()
        .spawn(async { placement::Layout::load() });
    application
        .with_assets(gpui_kit::assets::AllAssets)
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
            cx.set_app_identity("io.github.ripopov.Murmur", "Murmur");
            gpui_kit::init(cx);
            pending.install(cx);
            install_quit(cx);
            theme::apply(
                &murmur_core::appearance::Settings::default(),
                None,
                true,
                cx,
            );
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                let layout = startup.await;
                cx.update(move |cx| {
                    placement::init(layout, cx);
                    gpui_kit::open_window(
                        placement::Surface::Main.options(cx),
                        cx,
                        move |w, cx| {
                            w.set_window_title("Murmur");
                            cx.new(|cx| {
                                placement::Surface::Main.track(w, cx);
                                accounts::Accounts::new(w, cx, notify, links)
                            })
                        },
                    )
                    .detach_and_log_err(cx);
                });
            })
            .detach();
        });
    saves.finish();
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
