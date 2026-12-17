use super::{Form, Tab};
use crate::{Murmur, theme::icon};
use gpui_kit::{
    FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        switch::Switch,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::alerts::{Comments, Level, Preview, PushWhen};

const DEFAULTS: &[(Level, &str)] = &[
    (Level::Inherit, "Default"),
    (Level::All, "All"),
    (Level::Mentions, "Mentions"),
    (Level::None, "Off"),
];
const THREADS: &[(Level, &str)] = &[
    (Level::Inherit, "Default"),
    (Level::All, "All replies"),
    (Level::Mentions, "Mentions"),
];
const FLAG: &[(Option<bool>, &str)] =
    &[(None, "Default"), (Some(true), "On"), (Some(false), "Off")];

pub(super) fn note(text: &'static str, cx: &Context<Murmur>) -> impl IntoElement + use<> {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}
pub(super) fn heading<T: Into<String>>(text: T, cx: &Context<Murmur>) -> impl IntoElement + use<T> {
    div()
        .pt_2()
        .pb_1()
        .text_sm()
        .text_color(cx.theme().primary)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}
fn label(text: &'static str) -> impl IntoElement {
    div().text_sm().font_weight(FontWeight::MEDIUM).child(text)
}
pub(super) fn item(
    text: &'static str,
    cx: &Context<Murmur>,
) -> impl ParentElement + IntoElement + use<> {
    h_flex()
        .flex_wrap()
        .justify_between()
        .gap_2()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(label(text))
}
pub(super) fn choice<T: Copy + PartialEq + 'static>(
    text: &'static str,
    current: T,
    options: &[(T, &'static str)],
    change: fn(&mut Form, T),
    cx: &Context<Murmur>,
) -> impl IntoElement + use<T> {
    let line = h_flex()
        .flex_wrap()
        .gap_1()
        .children(options.iter().copied().enumerate().map(|(i, (key, name))| {
            Button::new((text, i))
                .small()
                .ghost()
                .label(name)
                .accessibility_label(format!("{text}, {name}"))
                .when(current == key, ButtonVariants::primary)
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(f) = &mut v.notifications
                        && f.pending.is_none()
                    {
                        change(f, key);
                        f.message = "";
                        cx.notify();
                    }
                }))
        }));
    item(text, cx).child(line)
}
pub(super) fn toggle(
    text: &'static str,
    checked: bool,
    change: fn(&mut Form, bool),
    cx: &Context<Murmur>,
) -> impl IntoElement + use<> {
    item(text, cx).child(
        Switch::new(text)
            .checked(checked)
            .accessibility_label(text)
            .tab_stop(true)
            .on_change(cx.listener(move |v, checked: &bool, _, cx| {
                if let Some(f) = &mut v.notifications
                    && f.pending.is_none()
                {
                    change(f, *checked);
                    f.message = "";
                    cx.notify();
                }
            })),
    )
}
impl Form {
    fn device(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let local = self.local;
        v_flex().gap_1()
            .child(heading("On this device",cx))
            .child(note("Applies to this account on this computer. Muted channels and Do Not Disturb stay quiet.",cx))
            .child(toggle("Show desktop notifications",local.enabled,|f,on|f.local.enabled=on,cx))
            .child(toggle("Play notification sounds",local.sounds,|f,on|f.local.sounds=on,cx))
            .child(choice("Message preview",local.preview,&[(Preview::Full,"Full message"),(Preview::Sender,"Sender only"),(Preview::Private,"Private")],|f,x|f.local.preview=x,cx))
            .child(heading("Channel activity",cx))
            .child(note("Direct messages are included. Explicit channel settings take priority.",cx))
            .child(toggle("Mentions and keywords",local.channels.mentions,|f,on|f.local.channels.mentions=on,cx))
            .child(toggle("Messages in favorites",local.channels.favorites,|f,on|f.local.channels.favorites=on,cx))
            .child(toggle("All channel messages",local.channels.all,|f,on|f.local.channels.all=on,cx))
            .child(toggle("Replies in followed threads",local.followed,|f,on|f.local.followed=on,cx))
    }
    fn account(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let p = &self.save.account;
        v_flex()
            .gap_1()
            .child(heading("Account defaults", cx))
            .child(note(
                "These preferences are saved on your Mattermost server.",
                cx,
            ))
            .child(choice(
                "Desktop notifications",
                p.desktop,
                &DEFAULTS[1..],
                |f, x| f.save.account.desktop = x,
                cx,
            ))
            .child(choice(
                "Desktop thread replies",
                p.threads,
                &THREADS[1..],
                |f, x| f.save.account.threads = x,
                cx,
            ))
            .child(toggle(
                "Desktop sounds",
                p.sound,
                |f, x| f.save.account.sound = x,
                cx,
            ))
            .child(heading("Email and mobile delivery", cx))
            .child(toggle(
                "Email notifications",
                p.email.enabled,
                |f, x| f.save.account.email.enabled = x,
                cx,
            ))
            .child(choice(
                "Email thread replies",
                p.email.threads,
                &THREADS[1..],
                |f, x| f.save.account.email.threads = x,
                cx,
            ))
            .child(choice(
                "Mobile notifications",
                p.push,
                &DEFAULTS[1..],
                |f, x| f.save.account.push = x,
                cx,
            ))
            .child(choice(
                "Mobile thread replies",
                p.push_threads,
                &THREADS[1..],
                |f, x| f.save.account.push_threads = x,
                cx,
            ))
            .child(choice(
                "Send mobile alerts",
                p.when,
                &[
                    (PushWhen::Online, "Always"),
                    (PushWhen::Away, "When away"),
                    (PushWhen::Offline, "Offline"),
                ],
                |f, x| f.save.account.when = x,
                cx,
            ))
    }
    fn mentions(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let p = &self.save.account;
        let m = &p.mentions;
        v_flex()
            .gap_2()
            .child(heading("What counts as a mention", cx))
            .child(note(
                "Your @username always counts. Separate extra words or phrases with commas.",
                cx,
            ))
            .child(label("Words that notify me"))
            .child(
                Input::new(&self.keywords)
                    .aria_label("Words that notify me")
                    .disabled(self.pending.is_some()),
            )
            .child(label("Highlight without notifying"))
            .child(
                Input::new(&self.highlights)
                    .aria_label("Highlight without notifying")
                    .disabled(self.pending.is_some()),
            )
            .child(toggle(
                "My first name (case sensitive)",
                m.mention_first,
                |f, x| f.save.account.mentions.mention_first = x,
                cx,
            ))
            .child(toggle(
                "Channel mentions like @here, @all and @channel",
                m.channel,
                |f, x| f.save.account.mentions.channel = x,
                cx,
            ))
            .child(toggle(
                "Follow threads with channel mentions",
                m.auto_follow,
                |f, x| f.save.account.mentions.auto_follow = x,
                cx,
            ))
            .child(choice(
                "Notify me of replies",
                p.comments,
                &[
                    (Comments::Never, "Never"),
                    (Comments::Own, "My posts"),
                    (Comments::Any, "Participated"),
                ],
                |f, x| f.save.account.comments = x,
                cx,
            ))
    }
    fn channel(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex().gap_1().when_some(self.save.room.as_ref(),|d,(_,_,m)|{
            d.child(heading(self.room.clone(),cx))
                .child(note("Default uses your account settings. Muting keeps mention badges and silences alerts.",cx))
                .child(toggle("Mute this conversation",m.muted,|f,x|if let Some((_,_,m))=&mut f.save.room{m.muted=x},cx))
                .child(toggle("Follow all new threads",m.alerts.follow,|f,x|if let Some((_,_,m))=&mut f.save.room{m.alerts.follow=x},cx))
                .child(choice("Ignore channel mentions",m.alerts.ignore_channel,FLAG,|f,x|if let Some((_,_,m))=&mut f.save.room{m.alerts.ignore_channel=x},cx))
                .child(heading("Delivery overrides",cx))
                .child(choice("Desktop notifications",m.alerts.desktop,DEFAULTS,|f,x|if let Some((_,_,m))=&mut f.save.room{m.alerts.desktop=x},cx))
                .child(choice("Desktop thread replies",m.alerts.threads,THREADS,|f,x|if let Some((_,_,m))=&mut f.save.room{m.alerts.threads=x},cx))
                .child(choice("Desktop sounds",m.alerts.sound,FLAG,|f,x|if let Some((_,_,m))=&mut f.save.room{m.alerts.sound=x},cx))
                .child(choice("Mobile notifications",m.alerts.push,DEFAULTS,|f,x|if let Some((_,_,m))=&mut f.save.room{m.alerts.push=x},cx))
                .child(choice("Mobile thread replies",m.alerts.push_threads,THREADS,|f,x|if let Some((_,_,m))=&mut f.save.room{m.alerts.push_threads=x},cx))
        })
    }
}

impl Form {
    fn header(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let tabs = [
            (Tab::Device, "This device", I::Bell),
            (Tab::Account, "Account", I::UserRound),
            (Tab::Mentions, "Mentions", I::AtSign),
            (Tab::Channel, "Channel", I::Hash),
            (Tab::Sounds, "Sounds", I::AudioLines),
        ];
        v_flex()
            .gap_3()
            .px_5()
            .py_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Icon::new(I::BellRing)
                            .size_5()
                            .text_color(cx.theme().primary),
                    )
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Notifications"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(self.user.clone()),
                    )
                    .child(
                        icon("close-alerts", I::X, "Close (Esc)")
                            .disabled(self.pending.is_some())
                            .on_click(cx.listener(|v, _, w, cx| v.close_notifications(w, cx))),
                    ),
            )
            .child(
                h_flex().flex_wrap().gap_1().children(
                    tabs.into_iter()
                        .enumerate()
                        .filter(|(_, (t, _, _))| *t != Tab::Channel || self.save.room.is_some())
                        .map(|(i, (t, text, name))| {
                            Button::new(("alerts-tab", i))
                                .ghost()
                                .label(text)
                                .icon(name)
                                .tooltip(format!("{text} (Alt+{})", i + 1))
                                .when(t == self.tab, ButtonVariants::primary)
                                .disabled(self.pending.is_some())
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    if let Some(form) = &mut v.notifications {
                                        form.switch(t);
                                        w.blur(cx);
                                        cx.notify();
                                    }
                                }))
                        }),
                ),
            )
    }
    fn footer(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .px_5()
            .py_4()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .when(!self.message.is_empty(), |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().primary)
                        .child(self.message),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Button::new("test-notifications")
                            .ghost()
                            .icon(I::Send)
                            .label("Send test")
                            .tooltip("Request a test notification using saved preferences (Alt+T)")
                            .disabled(self.pending.is_some())
                            .on_click(
                                cx.listener(|v, _, w, cx| v.update_notifications(true, w, cx)),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("cancel-notifications")
                            .ghost()
                            .label("Cancel")
                            .disabled(self.pending.is_some())
                            .on_click(cx.listener(|v, _, w, cx| v.close_notifications(w, cx))),
                    )
                    .child(
                        Button::new("save-notifications")
                            .primary()
                            .label("Save changes")
                            .tooltip("Save changes (Ctrl+S)")
                            .disabled(self.pending.is_some())
                            .on_click(
                                cx.listener(|v, _, w, cx| v.update_notifications(false, w, cx)),
                            ),
                    ),
            )
    }
    pub fn render(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .when(!compact, Styled::p_5)
            .child(
                v_flex()
                    .rounded_lg()
                    .max_h_full()
                    .h(px(696.))
                    .w_full()
                    .max_w(px(780.))
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(self.header(cx))
                    .child(
                        v_flex()
                            .min_h_0()
                            .flex_1()
                            .id(("notification-body", self.tab as usize))
                            .overflow_y_scroll()
                            .px_5()
                            .pt_2()
                            .pb_4()
                            .map(|d| match self.tab {
                                Tab::Sounds => d.child(self.tones(cx)),
                                Tab::Device => d.child(self.device(cx)),
                                Tab::Account => d.child(self.account(cx)),
                                Tab::Mentions => d.child(self.mentions(cx)),
                                Tab::Channel => d.child(self.channel(cx)),
                            }),
                    )
                    .child(self.footer(cx)),
            )
    }
}
