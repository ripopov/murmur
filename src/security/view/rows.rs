use super::*;
use murmur_core::security::{Application, Audit, Device};

pub(in crate::security) fn date(ms: i64) -> String {
    if ms <= 0 {
        return "—".into();
    }
    jiff::Timestamp::from_millisecond(ms).map_or_else(
        |_| "—".into(),
        |time| {
            time.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%b %-d, %Y · %H:%M:%S")
                .to_string()
        },
    )
}

fn meta(title: &'static str, value: &str, cx: &Context<Murmur>) -> impl IntoElement + use<> {
    h_flex()
        .flex_wrap()
        .gap_1()
        .text_sm()
        .child(div().w(px(108.)).child(hint(title, cx)))
        .child(value.to_owned())
}
impl Panel {
    pub(in crate::security) fn row(&self, i: usize, cx: &Context<Murmur>) -> gpui_kit::Div {
        v_flex()
            .gap_2()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(if self.selected == Some(i) {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .when(self.expanded == Some(i), |d| d.bg(cx.theme().muted))
            .flex_shrink_0()
    }
    pub(in crate::security) fn expand(&self, i: usize, cx: &Context<Murmur>) -> Button {
        icon(
            ("security-more", i),
            if self.expanded == Some(i) {
                I::ChevronUp
            } else {
                I::ChevronDown
            },
            "Show or hide details",
        )
        .small()
        .disabled(self.pending.is_some())
        .on_click(cx.listener(move |v, _, _, cx| {
            if let Some(f) = &mut v.security {
                f.toggle(i);
            }
            cx.notify();
        }))
    }
    pub(in crate::security) fn remove(
        &self,
        i: usize,
        text: &'static str,
        cx: &Context<Murmur>,
    ) -> Button {
        Button::new(("security-remove", i))
            .small()
            .label(text)
            .disabled(self.pending.is_some())
            .on_click(cx.listener(move |v, _, _, cx| {
                if let Some(f) = &mut v.security {
                    f.ask(i);
                }
                cx.notify();
            }))
    }
    fn device(&self, i: usize, d: &Device, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let platform = if d.oauth {
            format!("{} · OAuth", d.platform)
        } else {
            d.platform.clone()
        };
        self.row(i, cx)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Icon::new(if d.mobile { I::Smartphone } else { I::Monitor })
                            .text_color(cx.theme().primary),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(label(platform))
                            .child(hint(format!("Last activity  {}", date(d.last)), cx)),
                    )
                    .child(self.expand(i, cx))
                    .child(self.remove(i, "Sign out", cx)),
            )
            .when(self.expanded == Some(i), |root| {
                root.child(meta("First active", &date(d.first), cx))
                    .when(d.expires > 0, |r| {
                        r.child(meta("Expires", &date(d.expires), cx))
                    })
                    .child(meta("OS", &d.system, cx))
                    .child(meta("Browser", &d.browser, cx))
                    .child(meta("Session ID", d.target.id(), cx))
            })
    }
    fn app(&self, i: usize, a: &Application, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        self.row(i, cx)
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(I::AppWindow).text_color(cx.theme().primary))
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(label(a.name.clone()))
                            .child(hint(a.description.clone(), cx)),
                    )
                    .child(self.expand(i, cx))
                    .child(self.remove(i, "Disconnect", cx)),
            )
            .when(self.expanded == Some(i), |root| {
                root.child(meta("Website", &a.site, cx))
                    .child(meta("Client ID", a.target.id(), cx))
            })
    }
    fn audit(
        &self,
        i: usize,
        a: &Audit,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let show = self.expanded == Some(i);
        self.row(i, cx)
            .text_sm()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(label(a.action.clone()))
                            .child(hint(date(a.at), cx)),
                    )
                    .when(!compact, |r| {
                        r.child(div().w(px(148.)).truncate().child(a.ip.clone()))
                            .child(div().w(px(216.)).truncate().child(a.session.clone()))
                    })
                    .child(self.expand(i, cx)),
            )
            .when(show, |root| {
                root.child(meta("IP address", &a.ip, cx))
                    .child(meta("Session ID", &a.session, cx))
            })
    }
    pub(super) fn access_rows(
        &self,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let title = match self.tab {
            Tab::SignIn => "Sign-in details",
            Tab::Tokens => "Personal access tokens",
            Tab::Devices => "Active sessions",
            Tab::History => "Access history",
            Tab::Apps => "Applications with access to this account",
        };
        v_flex()
            .min_h_0()
            .gap_2()
            .p_4()
            .child(
                h_flex()
                    .gap_2()
                    .px_3()
                    .flex_shrink_0()
                    .child(div().flex_1().child(label(title)))
                    .when(self.tab==Tab::Tokens, |d|d.child(Button::new("new-token").primary().small().icon(I::Plus).label("Create token").tooltip("Create a personal access token (Ctrl+N)").disabled(self.pending.is_some()||self.rows.is_none()).on_click(cx.listener(|v,_,w,cx|v.edit_token(None,w,cx)))))
                    .when(!compact && self.tab == Tab::History, |d| {
                        d.child(div().w(px(148.)).child(hint("IP address", cx)))
                            .child(div().w(px(216.)).child(hint("Session ID", cx)))
                            .child(div().w(px(24.)))
                    }),
            )
            .child(
                v_flex()
                    .id(("security-list", self.tab as usize))
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .gap_2()
                    .map(|r| match &self.rows {
                        Some(Reply::Tokens(tokens))=>r.children(tokens.page.rows.iter().enumerate().map(|(i,t)|self.token_row(i,t,cx))),
                        Some(Reply::Sessions(list)) => {
                            r.children(list.iter().enumerate().map(|(i, d)| self.device(i, d, cx)))
                        }
                        Some(Reply::Apps(page)) => r.children(
                            page.rows
                                .iter()
                                .enumerate()
                                .map(|(i, a)| self.app(i, a, cx)),
                        ),
                        Some(Reply::History(page)) => r.children(
                            page.rows
                                .iter()
                                .enumerate()
                                .map(|(i, a)| self.audit(i, a, compact, cx)),
                        ),
                        _ => r,
                    }),
            )
            .when(
                self.pending.is_none() && self.issue.is_none() && self.count() == 0,
                |d| {
                    d.child(hint(
                        match self.tab {
                            Tab::Tokens if self.page().0==0=>"No tokens yet. A token lets an application access Mattermost as you. Keep each one private.",
                            Tab::Tokens=>"No more access tokens.",
                            Tab::History => "No more access records.",
                            Tab::SignIn => "Sign-in details unavailable.",
                            Tab::Devices => "No active device sessions.",
                            Tab::Apps if self.page().0 == 0 => {
                                "No applications have access to this account."
                            }
                            Tab::Apps => "No more applications.",
                        },
                        cx,
                    ))
                },
            )
    }
}
