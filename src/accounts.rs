mod activity;
mod alerts;
mod links;
pub mod tray;
use super::Murmur;
use gpui_kit::{
    Entity, EventEmitter, Window,
    component::{
        ActiveTheme,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::{Account, Login};

pub enum AccountEvent {
    Alerts(alerts::Change),
    Link(String),
    Expired(Account),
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
    tabs: Vec<Entity<Murmur>>,
    _shortcuts: gpui_kit::Subscription,
    input: crate::signals::InputClock,
    _idle: gpui_kit::Task<()>,
    _expiry: gpui_kit::Task<()>,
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
        let load = cx.background_spawn(async { murmur_core::Accounts::load() });
        cx.spawn_in(w, async move |this, cx| {
            let murmur_core::Accounts { entries, issue } = load.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if entries.is_empty() {
                    this.add(None, w, cx);
                } else {
                    for login in entries {
                        this.add(Some(login), w, cx);
                    }
                    this.active = 0;
                }
                if let Some(issue) = issue
                    && let Some(view) = this.tabs.first()
                {
                    view.update(cx, |v, cx| {
                        v.auth.issue = Some(issue);
                        cx.notify();
                    });
                }
                cx.notify();
            });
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
            tabs: vec![],
            _shortcuts: shortcuts,
            _idle: idle,
            _expiry: expiry,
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
    fn add(&mut self, login: Option<Login>, window: &mut Window, cx: &mut Context<Self>) {
        let extra = login.is_none() && !self.tabs.is_empty();
        let tab = cx.new(|cx| {
            let mut view = Murmur::new(window, cx, self.notify, login);
            if extra {
                view.auth.additional();
            }
            view
        });
        tab.update(cx, |v, cx| v.watch_indicator(self.tray.online, cx));
        cx.subscribe_in(&tab, window, |this, source, event, window, cx| {
            match event {
                AccountEvent::Alerts(change) => {
                    this.alerts.receive(source.entity_id(), change, cx);
                    return;
                }
                AccountEvent::Add => {
                    if let Some(i) = this
                        .tabs
                        .iter()
                        .position(|v| v.read(cx).me.is_empty() && v.read(cx).auth.bound.is_none())
                    {
                        this.select(i, window, cx);
                    } else {
                        this.add(None, window, cx);
                        this.select(this.active, window, cx);
                    }
                }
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
                            v.login_rejected(murmur_core::auth::EXPIRED, window, cx);
                        });
                    }
                }
                AccountEvent::Activity => this.open_activity(window, cx),
                AccountEvent::Remove => {
                    this.alerts.clear(source.entity_id(), cx);
                    this.close_activity(window, cx);
                    this.tabs.retain(|v| v != source);
                    if this.tabs.is_empty() {
                        this.add(None, window, cx);
                    }
                    this.active = this.active.min(this.tabs.len() - 1);
                }
                AccountEvent::Link(url) => this.open_link(url, window, cx),
                AccountEvent::Label => {}
            }
            this.update_tray(cx);
            if let Some(active) = this.tabs.get(this.active) {
                let light = active.read(cx).state.light;
                if light == cx.theme().is_dark() {
                    crate::theme::apply(light, cx);
                }
            }
            cx.notify();
        })
        .detach();
        self.active = self.tabs.len();
        self.tabs.push(tab);
    }
}
impl Render for Accounts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_tray(cx);
        for (i, account) in self.tabs.iter().enumerate() {
            account
                .read(cx)
                .foreground
                .set(i == self.active && self.activity.is_none() && !self.tray.hidden());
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
        let Some(tab) = self.tabs.get(self.active) else {
            return root
                .justify_center()
                .items_center()
                .child("Restoring sessions…");
        };
        if let Some(panel) = self.activity.as_ref() {
            return root.child(self.activity_view(panel, cx));
        }
        root.when(self.tabs.len() > 1, |d| {
            d.child(
                h_flex()
                    .id("accounts")
                    .overflow_x_scroll()
                    .gap_1()
                    .p_1()
                    .when(cfg!(target_os = "android"), Styled::pt_8)
                    .children(self.tabs.iter().enumerate().map(|(i, v)| {
                        let view = v.read(cx);
                        let title = if view.me.is_empty() {
                            view.auth.bound.as_ref().map_or_else(
                                || "Sign in".to_owned(),
                                |user| format!("Sign in · {}", user.username),
                            )
                        } else {
                            format!(
                                "@{}  ·  {}",
                                view.contacts.people.username(&view.me),
                                view.host
                            )
                        };
                        let count = view.badge_count();
                        let title = if count == 0 {
                            title
                        } else {
                            format!("{title}  ·  {count}")
                        };
                        Button::new(("account", i))
                            .label(title)
                            .when(i == self.active, ButtonVariants::primary)
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.select(i, w, cx);
                                cx.notify();
                            }))
                    })),
            )
        })
        .child(div().min_h_0().flex_1().child(tab.clone()))
    }
}
