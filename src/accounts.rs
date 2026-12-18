mod activity;
mod alerts;
mod links;
mod spaces;
pub use spaces::Visit;
pub mod tray;
use super::Murmur;
use gpui_kit::{
    Entity, EventEmitter, Window,
    component::{ActiveTheme, v_flex},
    div,
    prelude::*,
};
use murmur_core::{Account, Login};

pub enum AccountEvent {
    Parent(murmur_core::navigation::Place, bool),
    Thread(
        murmur_core::navigation::Place,
        murmur_core::navigation::Surface,
    ),
    Alerts(alerts::Change),
    Link(String),
    Expired(Account),
    Ready,
    DownloadPreferences,
    Workspaces,
    Tree(spaces::TreeAction),
    Add,
    Activity,
    Remove,
    Label,
}
impl EventEmitter<AccountEvent> for Murmur {}

/// Each tab owns its own inputs, subscription, transport, outbox and timelines.
/// Inactive workers update their original entity, never a global current account.
pub struct Accounts {
    alerts: alerts::Center,
    tray: tray::Tray,
    spaces: spaces::Spaces,
    tabs: Vec<Entity<Murmur>>,
    _shortcuts: gpui_kit::Subscription,
    input: crate::signals::InputClock,
    _idle: gpui_kit::Task<()>,
    _expiry: gpui_kit::Task<()>,
    _routes: gpui_kit::Task<()>,
    active: usize,
    activity: Option<activity::Panel>,
    notify: fn(),
}
impl Accounts {
    pub fn new(
        w: &mut Window,
        cx: &mut Context<Self>,
        notify: fn(),
        links: Option<async_channel::Receiver<String>>,
    ) -> Self {
        // Intercept before Kit dispatches Enter, Tab and cursor actions to the
        // text area. Only the active account in this window may consume a key.
        cx.observe_window_appearance(w, |this, w, cx| this.refresh_theme(w, cx))
            .detach();
        let input = crate::signals::InputClock::default();
        let idle = input.watch(cx);
        let keys = input.clone();
        let accounts = cx.weak_entity();
        let id = w.window_handle();
        let shortcuts = cx.intercept_keystrokes(move |e, w, cx| {
            if w.window_handle() == id {
                keys.record();
            }
            if w.window_handle() != id
                || matches!(
                    e.input_preference,
                    gpui_kit::InputPreference::CharacterInput
                )
            {
                return;
            }
            if let Some(owner) = accounts.upgrade() {
                if owner.update(cx, |v, cx| v.workspace_shortcut(e, w, cx)) {
                    return;
                }
                let group = owner.read(cx);
                if group.activity.is_some() {
                    owner.update(cx, |v, cx| v.activity_shortcut(e, w, cx));
                } else if let Some(active) = group.tabs.get(group.active).cloned() {
                    active.update(cx, |v, cx| v.shortcut(e, w, cx));
                }
            }
        });
        let expiry = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(120))
                    .await;
                if this
                    .update(cx, |v, cx| {
                        for account in &v.tabs {
                            let session = account.read(cx);
                            if !session.me.is_empty() {
                                session.request(murmur_core::Command::CheckSession);
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let load = cx.background_spawn(async {
            let vault = murmur_core::Accounts::load();
            let device = murmur_core::workspaces::Device::open(&vault);
            (vault, device)
        });
        cx.spawn_in(w, async move |this, cx| {
            let (vault, device) = load.await;
            let _ = this.update_in(cx, |v, w, cx| v.restore_accounts(vault, device, w, cx));
            if let Some(inbox) = links {
                while let Ok(link) = inbox.recv().await {
                    if this
                        .update_in(cx, |v, w, cx| v.open_link(&link, w, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            }
        })
        .detach();
        Self {
            alerts: alerts::Center::new(w, cx),
            tray: tray::Tray::new(w, cx),
            spaces: spaces::Spaces::default(),
            tabs: vec![],
            _shortcuts: shortcuts,
            _idle: idle,
            _expiry: expiry,
            _routes: Self::observe_routes(cx),
            input,
            active: 0,
            activity: None,
            notify,
        }
    }
    pub fn record_activity(&self, seen: std::time::Instant, cx: &mut Context<Self>) {
        let now = std::time::Instant::now();
        for tab in &self.tabs {
            tab.update(cx, |v, _| {
                v.signals
                    .publisher
                    .record(now, now.saturating_duration_since(seen));
            });
        }
    }
    fn refresh_theme(&self, w: &Window, cx: &mut Context<Self>) {
        if let Some(active) = self.tabs.get(self.active) {
            let settings = active.read(cx).display_settings().clone();
            let server = active.read(cx).server_theme().cloned();
            crate::theme::apply(&settings, server, crate::theme::system_dark(w), cx);
        }
    }

    fn add(&mut self, login: Option<Login>, window: &mut Window, cx: &mut Context<Self>) {
        let extra = login.is_none() && !self.tabs.is_empty();
        let owner = cx.weak_entity();
        let tab = cx.new(|cx| {
            let mut view = Murmur::new(window, cx, self.notify, login, owner);
            if extra {
                view.auth.additional();
            }
            view
        });
        tab.update(cx, |v, cx| v.watch_indicator(self.tray.online, cx));
        cx.subscribe_in(&tab, window, |this, source, event, window, cx| {
            if !this.tabs.contains(source) {
                return;
            }
            match event {
                AccountEvent::Alerts(change) => {
                    this.alerts.receive(source.entity_id(), change, cx);
                    return;
                }
                AccountEvent::Parent(place, append) => {
                    if let Some(i) = this.tabs.iter().position(|v| v == source) {
                        this.select(i, window, cx);
                        cx.activate(true);
                        window.activate_window();
                        source.update(cx, |v, cx| v.visit_parent(place, *append, window, cx));
                    }
                }
                AccountEvent::Thread(place, surface) => {
                    if let Some(i) = this.tabs.iter().position(|v| v == source) {
                        this.select(i, window, cx);
                        cx.activate(true);
                        window.activate_window();
                        source.update(cx, |v, cx| v.present_thread(place, *surface, window, cx));
                    }
                }
                AccountEvent::Ready => this.registered(source, window, cx),
                AccountEvent::Tree(action) => this.tree_action(action, window, cx),
                AccountEvent::Workspaces => this.open_editor(window, cx),
                AccountEvent::Add => this.add_account(window, cx),
                AccountEvent::Expired(account) => {
                    this.alerts.clear(source.entity_id(), cx);
                    let Some(i) = this.tabs.iter().position(|v| v == source) else {
                        return;
                    };
                    this.close_activity(window, cx);
                    let active = this.active;
                    this.add(
                        Some(Login {
                            server: account.server.clone(),
                            expected: Some(account.clone()),
                            ..Login::default()
                        }),
                        window,
                        cx,
                    );
                    if let Some(replacement) = this.tabs.pop() {
                        this.tabs[i] = replacement;
                    }
                    this.active = active;
                    if active == i {
                        this.tabs[i].update(cx, |v, cx| {
                            v.foreground.set(true);
                            v.login_rejected(murmur_core::auth::EXPIRED.into(), window, cx);
                        });
                    }
                }
                AccountEvent::Activity => this.open_activity(window, cx),
                AccountEvent::Remove => this.account_removed(source, window, cx),
                AccountEvent::Link(url) => this.open_link(url, window, cx),
                AccountEvent::DownloadPreferences => {
                    for other in &this.tabs {
                        if other != source && !other.read(cx).me.is_empty() {
                            other.update(cx, |v, _| v.reload_downloads());
                        }
                    }
                }
                AccountEvent::Label => {}
            }
            this.update_tray(cx);
            this.refresh_theme(window, cx);
            cx.notify();
        })
        .detach();
        self.active = self.tabs.len();
        self.tabs.push(tab);
    }
}
impl Render for Accounts {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = self.content(w, cx);
        crate::chrome::frame(
            "Murmur",
            body,
            w,
            cx,
            cx.listener(|v, _, w, cx| {
                if v.request_close(w, cx) {
                    w.remove_window();
                }
            }),
        )
    }
}

impl Accounts {
    fn content(&mut self, w: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        self.update_tray(cx);
        for (i, account) in self.tabs.iter().enumerate() {
            account.read(cx).foreground.set(
                i == self.active
                    && self.activity.is_none()
                    && !self.tray.hidden()
                    && !self.spaces.editing(),
            );
        }
        let mut font = gpui_kit::font(cx.theme().font_family.clone());
        // Emoji-only fonts lack Latin metrics and can only be fallback faces.
        let emoji = if cfg!(target_os = "windows") {
            "Segoe UI Emoji"
        } else {
            "Noto Color Emoji"
        };
        font.fallbacks = Some(gpui_kit::FontFallbacks::from_fonts(vec![emoji.into()]));
        let clicks = self.input.clone();
        let mouse = self.input.clone();
        let wheel = self.input.clone();
        let root = v_flex()
            .capture_any_mouse_down(move |_, _, _| clicks.record())
            .on_mouse_move(move |e, _, _| mouse.motion(e.position))
            .on_scroll(move |_, _, _| wheel.record())
            .font(font)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground);
        if let Some(editor) =
            self.editor_view(crate::chrome::viewport(w).width < gpui_kit::px(830.), cx)
        {
            return root.child(editor);
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return root
                .justify_center()
                .items_center()
                .child("Restoring sessions…");
        };
        if let Some(panel) = self.activity.as_ref() {
            return root.child(Self::activity_view(panel, cx));
        }
        root.when_some(
            self.account_strip(crate::chrome::viewport(w).width, cx),
            ParentElement::child,
        )
        .child(div().min_h_0().flex_1().child(tab.clone()))
    }
}

impl Accounts {
    // One observer for all tabs. Only local interface changes are relevant.
    // Avoid DNS probes or requests to unrelated connectivity services.
    fn observe_routes(cx: &Context<Self>) -> gpui_kit::Task<()> {
        cx.spawn(async move |this, cx| {
            let mut last = None;
            loop {
                let current = cx
                    .background_executor()
                    .spawn(async {
                        let mut addresses = if_addrs::get_if_addrs()
                            .ok()?
                            .into_iter()
                            .filter(|interface| !interface.is_loopback())
                            .map(|interface| (interface.ip(), interface.name))
                            .collect::<Vec<_>>();
                        addresses.sort_unstable();
                        Some(addresses)
                    })
                    .await;
                if let Some(addresses) = current {
                    if last.as_ref().is_some_and(|old| old != &addresses)
                        && this
                            .update(cx, |v, cx| {
                                for view in &v.tabs {
                                    view.read(cx).network.hint();
                                }
                            })
                            .is_err()
                    {
                        break;
                    }
                    last = Some(addresses);
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(5))
                    .await;
            }
        })
    }
}
