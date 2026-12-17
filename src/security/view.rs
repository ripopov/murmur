use super::{Confirm, Murmur, Panel, Reply, Tab};
use crate::theme::icon;
use gpui_kit::{
    FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
pub(super) mod rows;

pub(super) fn hint<S: Into<String>>(s: S, cx: &Context<Murmur>) -> impl IntoElement + use<S> {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
}
pub(super) fn label<S: Into<String>>(s: S) -> impl IntoElement + use<S> {
    div().font_weight(FontWeight::SEMIBOLD).child(s.into())
}
const TABS: [(Tab, I, &str, &str); 5] = [
    (
        Tab::Devices,
        I::Monitor,
        "Sessions",
        "Active sessions (Alt+1)",
    ),
    (
        Tab::History,
        I::FileClock,
        "Access history",
        "Access history (Alt+2)",
    ),
    (
        Tab::Apps,
        I::AppWindow,
        "Connected apps",
        "Connected applications (Alt+3)",
    ),
    (
        Tab::SignIn,
        I::KeyRound,
        "Sign-in details",
        "Sign-in details (Alt+4)",
    ),
    (
        Tab::Tokens,
        I::LockKeyhole,
        "Access tokens",
        "Personal access tokens (Alt+5)",
    ),
];

impl Panel {
    fn heading(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let user = app.contacts.people.username(&app.me);
        let tab = self.tab;
        let (page, _) = self.page();
        let confirmed = self.form();
        let tokens = app.can_manage_tokens();
        v_flex()
            .flex_shrink_0()
            .gap_3()
            .p_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_3()
                    .child(app.avatar(&app.me, 40., cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Account security"),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("@{user}  ·  {}", app.host)),
                            ),
                    )
                    .when(!confirmed, |row| {
                        row.child(
                            icon("security-refresh", I::RefreshCw, "Refresh (F5)")
                                .disabled(self.pending.is_some())
                                .on_click(
                                    cx.listener(move |v, _, _, cx| v.access_load(tab, page, cx)),
                                ),
                        )
                    })
                    .child(
                        icon(
                            "security-close",
                            I::X,
                            if confirmed {
                                "Cancel (Esc)"
                            } else {
                                "Close (Esc)"
                            },
                        )
                        .disabled(self.writing())
                        .on_click(cx.listener(|v, _, w, cx| v.access_back(w, cx))),
                    ),
            )
            .when(!confirmed, |root| {
                root.child(
                    h_flex().flex_wrap().gap_1().children(
                        TABS.into_iter()
                            .filter(|(key, ..)| *key != Tab::Tokens || tokens)
                            .map(|(key, i, text, tip)| {
                                Button::new(text)
                                    .ghost()
                                    .small()
                                    .when(key == tab, ButtonVariants::primary)
                                    .icon(i)
                                    .label(text)
                                    .tooltip(tip)
                                    .disabled(self.writing())
                                    .on_click(
                                        cx.listener(move |v, _, _, cx| v.access_load(key, 0, cx)),
                                    )
                            }),
                    ),
                )
            })
    }

    fn confirmation(action: &Confirm, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let (title, details, verb) = match action {
            Confirm::Device(name, target) => (
                format!("Sign out of {name}?"),
                format!(
                    "Session {} will end immediately. If this is the current session, you will need to sign in again.",
                    target.id()
                ),
                "Sign out",
            ),
            Confirm::Remove(f) if f.required()=>(
                "Reset two-factor authentication?".to_owned(),
                "This removes the existing authenticator and signs you out. You must set up a new authenticator when you sign back in.".to_owned(),"Reset and sign out"),
            Confirm::Remove(_)=>(
                "Remove two-factor authentication?".to_owned(),
                "Future sign-ins will no longer require a code from your authenticator.".to_owned(),"Remove"),
            Confirm::Token(row,op)=>super::tokens::confirm(row,*op),
            Confirm::Issue(review)=>(review.title.clone(),review.notice.clone(),review.action),
            Confirm::App(name, target) => (
                format!("Disconnect {name}?"),
                format!(
                    "Application {} will lose access to your account. You can authorize it again from the application.",
                    target.id()
                ),
                "Disconnect",
            ),
        };
        v_flex()
            .gap_3()
            .p_5()
            .child(label(title))
            .child(hint(details, cx))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("security-cancel")
                            .label("Cancel")
                            .on_click(cx.listener(|v, _, w, cx| v.access_back(w, cx))),
                    )
                    .child(
                        Button::new("security-confirm")
                            .danger()
                            .label(verb)
                            .on_click(cx.listener(|v, _, _, cx| v.access_confirm(cx))),
                    ),
            )
    }
    fn footer(&self, compact: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let tab = self.tab;
        let (page, more) = self.page();
        let busy = self.pending.is_some();
        let msg = if self.writing() {
            Some("Saving…")
        } else if busy {
            Some("Loading…")
        } else {
            self.issue.or(self.note)
        };
        h_flex()
            .gap_2()
            .px_4()
            .py_2()
            .flex_shrink_0()
            .flex_wrap()
            .border_t_1()
            .border_color(cx.theme().border)
            .when_some(msg, |d, msg| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(if self.issue.is_some() {
                            cx.theme().danger
                        } else {
                            cx.theme().primary
                        })
                        .child(msg),
                )
            })
            .when(msg.is_none() && !compact && self.count() > 0 && !self.form(), |d| {
                d.child(hint(
                    if tab == Tab::Tokens { "Ctrl+N  Create    Ctrl+R  Regenerate    Ctrl+D  Disable or enable    Delete  Revoke" } else if tab == Tab::History {
                        "↑↓  Navigate    Enter  Details"
                    } else {
                        "↑↓  Navigate    Enter  Details    Delete  Review removal"
                    },
                    cx,
                ))
            })
            .child(div().flex_1())
            .when(!self.form() && (page != 0 || more), |d| {
                d.child(
                    icon("access-previous", I::ChevronLeft, "Previous page (Page Up)")
                        .small()
                        .disabled(page == 0 || busy)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.access_load(tab, page.saturating_sub(1), cx);
                        })),
                )
                .child(hint(format!("Page {}", page.saturating_add(1)), cx))
                .child(
                    icon("access-next", I::ChevronRight, "Next page (Page Down)")
                        .small()
                        .disabled(!more || busy)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.access_load(tab, page.saturating_add(1), cx);
                        })),
                )
            })
    }
    pub fn render(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .items_center()
            .bg(cx.theme().sidebar)
            .when(!compact, Styled::p_5)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(920.))
                    .max_h_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(self.heading(app, cx))
                    .map(|outer| {
                        if let Some(action) = &self.confirm {
                            return outer.child(Self::confirmation(action, cx));
                        }
                        if self.tab == Tab::Tokens && self.form() {
                            return outer
                                .child(self.token_view(cx))
                                .child(self.footer(compact, cx));
                        }
                        if self.tab == Tab::SignIn {
                            return outer
                                .child(self.signin_view(cx))
                                .child(self.footer(compact, cx));
                        }
                        outer
                            .child(self.access_rows(compact, cx))
                            .child(self.footer(compact, cx))
                    }),
            )
    }
}
