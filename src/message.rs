use crate::{Murmur, status::emoji, theme::icon};
use gpui_kit::component::{spinner::Spinner, tooltip::Tooltip};
use gpui_kit::{
    FontWeight, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px, relative,
};
use jiff::{Timestamp, Zoned, civil::Date, tz::TimeZone};
use murmur_core::{Delivery, Post, Profile};
use std::collections::{BTreeMap, BTreeSet};

fn delivery_slot(state: Delivery, index: usize, color: gpui_kit::Hsla) -> impl IntoElement + use<> {
    // All three states occupy the same space so a confirmation does not
    // change the wrap point of a bubble while the reader is scrolling.
    let (label, glyph) = match state {
        Delivery::Sending => (
            "Sending",
            Spinner::new().small().color(color).into_any_element(),
        ),
        Delivery::Accepted => (
            "Accepted by server",
            Icon::new(I::Check)
                .small()
                .text_color(color)
                .into_any_element(),
        ),
        Delivery::Unconfirmed => (
            "Delivery unconfirmed",
            Icon::new(I::TriangleAlert)
                .small()
                .text_color(color)
                .into_any_element(),
        ),
    };
    h_flex()
        .id(("delivery", index))
        .absolute()
        .bottom_0()
        .right_0()
        .size(px(18.))
        .justify_center()
        .role(gpui_kit::Role::Status)
        .aria_label(label)
        .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
        .child(glyph)
}

fn local(ms: i64) -> Option<Zoned> {
    Timestamp::from_millisecond(ms)
        .ok()
        .map(|t| t.to_zoned(TimeZone::system()))
}
fn day(ms: i64) -> Option<Date> {
    local(ms).map(|t| t.date())
}
fn calendar(date: Date, today: Date) -> String {
    if date == today {
        "Today".into()
    } else if today.yesterday().ok() == Some(date) {
        "Yesterday".into()
    } else {
        date.strftime("%A, %b %-d, %Y").to_string()
    }
}
fn grouped(earlier: &Post, next: &Post) -> bool {
    earlier.channel == next.channel
        && earlier.author == next.author
        && earlier.root == next.root
        && earlier.presentation.is_none()
        && next.presentation.is_none()
        && earlier.kind.is_empty()
        && next.kind.is_empty()
        && !next.priority.active()
        && next.edited == 0
        && !earlier.id.is_empty()
        && !next.id.is_empty()
        && (0..=300_000).contains(&next.time.saturating_sub(earlier.time))
        && day(earlier.time) == day(next.time)
}
pub fn reactions(p: &Post) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut groups = BTreeMap::<&str, BTreeSet<&str>>::new();
    for (name, user) in &p.reactions {
        if !name.is_empty() && !user.is_empty() {
            groups.entry(name).or_default().insert(user);
        }
    }
    groups
}
impl Murmur {
    pub fn day_change(&self, p: &Post, index: usize) -> Option<Date> {
        let today = day(p.time)?;
        (index == 0 || day(self.timeline.rows[index - 1].time) != Some(today)).then_some(today)
    }
    pub fn date_line(date: Date, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rule = || div().flex_1().h(px(1.)).bg(cx.theme().border);
        h_flex()
            .mx_5()
            .my_3()
            .gap_3()
            .child(rule())
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(calendar(date, Zoned::now().date())),
            )
            .child(rule())
    }
    fn user_line(&self, p: &Post, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let author = p.author.clone();
        let (family, size) = crate::theme::fonts::chat(cx);
        let profile = self.contacts.people.get(&author);
        let name = profile.map_or_else(|| "…".into(), Profile::display);
        let status = profile
            .filter(|v| v.status.active())
            .map(|v| emoji(&v.status.emoji));
        let hook = p.presentation.as_ref().filter(|a| a.webhook);
        let name = hook
            .and_then(|a| a.username(&self.config))
            .map_or(name, str::to_owned);
        let role = hook
            .map(|_| "Webhook")
            .or_else(|| profile.and_then(|v| v.role.label()));
        h_flex()
            .gap_2()
            .min_w_0()
            .child(
                div()
                    .id(("author", i))
                    .font_family(family)
                    .text_size(size)
                    .cursor_pointer()
                    .hover(gpui_kit::Styled::underline)
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name)
                    .on_click(
                        self.listen(cx, move |v, _, _, cx| v.show_profile(author.clone(), cx)),
                    ),
            )
            .when_some(status, gpui_kit::ParentElement::child)
            .when_some(role, |d, r| d.child(crate::profiles::role_badge(r, cx)))
            .child(self.time_label(p, cx))
    }
    fn own_bubble(&self, p: &Post) -> bool {
        p.authored_by(&self.me)
    }

    fn timestamp_color(&self, p: &Post, cx: &Context<Self>) -> gpui_kit::Hsla {
        let s = crate::theme::active(cx);
        let surface = if !self.bubbles() {
            s.chat.background
        } else if self.own_bubble(p) {
            s.chat.outgoing
        } else {
            s.chat.incoming
        };
        crate::theme::color(s.colors.muted.readable_on(surface))
    }

    fn time_label(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let time = local(p.time).map_or_else(String::new, |t| t.strftime("%H:%M").to_string());
        h_flex()
            .gap_1()
            .text_xs()
            .text_color(self.timestamp_color(p, cx))
            .child(time)
            .when(p.edited > 0, |d| d.child("edited"))
            .when(p.sending(), |d| d.child("Sending…"))
    }
    fn post_actions(&self, p: &Post, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = p.id.clone();
        let mine = self.tools.saved.contains(&id);
        let root = if p.root.is_empty() {
            id.clone()
        } else {
            p.root.clone()
        };
        let menu = !id.is_empty() && self.tools.menu == id;
        let failed = p.failed.then(|| p.key().to_owned());
        h_flex()
            .gap_1()
            .text_color(cx.theme().muted_foreground)
            .when(p.ordinary(), |d| d.child(Self::reminder_button(p, i, cx)))
            .when(p.pinned, |d| {
                d.child(Icon::new(I::Pin).small().text_color(cx.theme().primary))
            })
            .when(mine, |d| {
                d.child(
                    Icon::new(I::Bookmark)
                        .small()
                        .text_color(cx.theme().primary),
                )
            })
            .when_some(failed, |d, post| {
                d.child(
                    Button::new(("retry", i))
                        .small()
                        .label("Retry")
                        .icon(I::RefreshCw)
                        .on_click(self.listen(cx, move |v, _, _, cx| {
                            v.retry(&post);
                            cx.notify();
                        })),
                )
            })
            .when(!id.is_empty(), |d| {
                let target = id.clone();
                d.child(
                    icon(("react", i), I::FaceGrinning, "Add reaction")
                        .small()
                        .on_click(self.listen(cx, move |v, _, w, cx| {
                            v.open_picker(Some(target.clone()), w, cx);
                        })),
                )
                .when(self.reply.is_empty(), |d| {
                    d.child(Self::reply_action(
                        icon(("reply", i), I::MessageCircle, "Reply in thread").small(),
                        root,
                        cx,
                    ))
                })
                .child(
                    icon(("more", i), I::Ellipsis, "Message actions")
                        .small()
                        .when(menu, ButtonVariants::primary)
                        .on_click(self.listen(cx, move |v, _, _, cx| {
                            v.toggle_menu(&id);
                            cx.notify();
                        })),
                )
            })
    }
    fn reaction_buttons(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_wrap()
            .gap_1()
            .mt_1()
            .children(reactions(p).into_iter().map(|(name, users)| {
                let reacted = users.contains(self.me.as_str());
                let people = users
                    .iter()
                    .map(|&u| {
                        if u == self.me {
                            "You".into()
                        } else {
                            self.contacts
                                .people
                                .get(u)
                                .map_or_else(|| "Member".into(), Profile::display)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let label = h_flex()
                    .gap_1()
                    .child(self.glyph(name, 18.))
                    .child(users.len().to_string());
                let id = SharedString::from(format!("reaction-{}-{name}", p.id));
                let name = name.to_owned();
                let post = p.clone();
                Button::new(id)
                    .small()
                    .child(label)
                    .tooltip(format!("{people}  ·  :{name}:"))
                    .accessibility_label(format!(
                        "{} :{name}:",
                        if reacted {
                            "Remove reaction"
                        } else {
                            "React with"
                        }
                    ))
                    .when(reacted, ButtonVariants::primary)
                    .on_click(self.listen(cx, move |v, _, _, _| {
                        v.react(&post, &name);
                    }))
            }))
    }
    pub fn rich_post(&self, p: &Post, readonly: bool, cx: &Context<Self>) -> gpui_kit::Div {
        v_flex()
            .min_w_0()
            .when(p.priority.active(), |d| {
                d.child(h_flex().child(Self::priority_tag(p.priority, cx)))
            })
            .when(p.original.is_some(), |d| d.child(self.attribution(p, cx)))
            .when_some(p.quote.as_deref(), |d, q| {
                d.child(self.quote_card(q, p.key(), false, cx))
            })
            .when(!p.display_body().is_empty(), |d| {
                if readonly {
                    d.child(self.body(p, cx))
                } else {
                    d.child(self.selectable_body(p, cx))
                }
            })
            .when_some(p.presentation.as_deref(), |d, data| {
                d.child(self.present_cards(&p.id, data, p.author == self.me, !readonly, cx))
            })
            .children(p.embeds.iter().map(|e| self.embed_card(p.key(), e, cx)))
            .children(self.attachment_rows(&p.files, &p.id, cx))
            .when(p.withheld_files > 0, |d| {
                d.child(
                    h_flex()
                        .gap_1()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(Icon::new(I::LockKeyhole).small())
                        .child(if p.withheld_files == 1 {
                            "1 restricted attachment".to_owned()
                        } else {
                            format!("{} restricted attachments", p.withheld_files)
                        }),
                )
            })
    }
    fn content(&self, p: &Post, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let menu = !p.id.is_empty() && self.tools.menu == p.id;
        let delivery = self.bubbles().then(|| p.delivery(&self.me)).flatten();
        v_flex()
            .min_w_0()
            .when_some(delivery, |d, state| {
                d.relative().pr(px(22.)).min_h(px(18.)).child(delivery_slot(
                    state,
                    i,
                    self.timestamp_color(p, cx),
                ))
            })
            .when(!p.root.is_empty() && self.reply.is_empty(), |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(self.timestamp_color(p, cx))
                        .child("Thread reply"),
                )
            })
            .child(
                self.rich_post(p, false, cx)
                    .when(!self.bubbles() && p.sending(), |body| body.opacity(0.5)),
            )
            .when(p.id.is_empty() && (p.failed || !p.files.is_empty()), |d| {
                d.child(self.delivery(p, cx))
            })
            .when(p.priority.ack && !p.id.is_empty(), |d| {
                d.child(self.receipt_button(p, cx))
            })
            .when(!p.reactions.is_empty(), |d| {
                d.child(self.reaction_buttons(p, cx))
            })
            .when(p.replies > 0 && self.reply.is_empty(), |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .text_color(cx.theme().primary)
                        .child(self.reply_link(p, i, cx))
                        .when(p.last_reply > 0, |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(
                                        "Last reply {}",
                                        crate::timestamp(p.last_reply)
                                    )),
                            )
                        }),
                )
            })
            .when(menu, |d| d.child(div().py_2().child(self.options(p, cx))))
    }
    fn classic(&self, p: &Post, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let compact =
            i > 0 && self.scroll.reading.boundary != p.id && grouped(&self.timeline.rows[i - 1], p);
        let author = p.author.clone();
        let menu = !p.id.is_empty() && self.tools.menu == p.id;
        let size = if self.frame.standard { 32. } else { 40. };
        let floating = self.frame.standard
            && !menu
            && !p.failed
            && !p.pinned
            && !self.tools.saved.contains(&p.id);
        h_flex()
            .relative()
            .group("post")
            .items_start()
            .w_full()
            .px_5()
            .when(self.frame.standard, gpui_kit::Styled::px_6)
            .gap_3()
            .py_1()
            .when(!compact, gpui_kit::Styled::pt_3)
            .when(self.scroll.is_target(&p.id), |d| {
                d.bg(cx.theme().sidebar_accent)
            })
            .hover(|d| d.bg(cx.theme().muted))
            .child(
                div()
                    .w(px(size))
                    .flex_shrink_0()
                    .when(compact, |d| {
                        d.invisible()
                            .group_hover("post", gpui_kit::Styled::visible)
                            .child(self.time_label(p, cx))
                    })
                    .when(!compact, |d| {
                        d.child(
                            div()
                                .id(("portrait", i))
                                .cursor_pointer()
                                .child(self.post_avatar(p, size, cx))
                                .on_click(self.listen(cx, move |v, _, _, cx| {
                                    v.show_profile(author.clone(), cx);
                                })),
                        )
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .when(!compact, |d| d.child(self.user_line(p, i, cx)))
                    .child(self.content(p, i, cx)),
            )
            .child(
                div()
                    .when(
                        !menu
                            && !p.failed
                            && !p.pinned
                            && !self.tools.saved.contains(&p.id)
                            && !cfg!(target_os = "android"),
                        |d| d.invisible().group_hover("post", gpui_kit::Styled::visible),
                    )
                    .when(floating, |d| {
                        d.absolute()
                            .right_4()
                            .top_0()
                            .rounded_md()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .shadow_sm()
                    })
                    .child(self.post_actions(p, i, cx)),
            )
    }
    fn bubble(
        &self,
        p: &Post,
        i: usize,
        viewport: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let own = self.own_bubble(p);
        let scheme = crate::theme::active(cx);
        let shape = self
            .state
            .appearance
            .layout
            .measure(crate::theme::fonts::average(cx), viewport);
        let background = if own {
            scheme.chat.outgoing
        } else {
            scheme.chat.incoming
        };
        let author = p.author.clone();
        h_flex()
            .w_full()
            .items_end()
            .gap_2()
            .px_3()
            .py_1()
            .when(own && shape.opposite, Styled::justify_end)
            .when(!own, |d| {
                d.child(
                    div()
                        .id(("portrait", i))
                        .cursor_pointer()
                        .child(self.post_avatar(p, 30., cx))
                        .on_click(
                            self.listen(cx, move |v, _, _, cx| v.show_profile(author.clone(), cx)),
                        ),
                )
            })
            .child(
                v_flex()
                    .max_w(relative(0.87))
                    .when(viewport > 0., |d| d.max_w(px(shape.maximum)))
                    .min_w_0()
                    .rounded_lg()
                    .px_3()
                    .py_2()
                    .bg(crate::theme::color(background))
                    .text_color(crate::theme::color(
                        scheme.colors.text.readable_on(background),
                    ))
                    .when(self.scroll.is_target(&p.id), |d| {
                        d.border_1().border_color(cx.theme().primary)
                    })
                    .child(
                        h_flex()
                            .min_h(px(24.))
                            .justify_between()
                            .gap_2()
                            .when(!own, |d| d.child(self.user_line(p, i, cx)))
                            .when(own, |d| d.child(self.time_label(p, cx)))
                            .child(self.post_actions(p, i, cx)),
                    )
                    .child(self.content(p, i, cx)),
            )
    }
    pub fn post(
        &self,
        p: &Post,
        i: usize,
        viewport: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        if p.deleted() {
            return h_flex()
                .mx_5()
                .py_2()
                .gap_2()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(I::Trash).small())
                .child("Message deleted")
                .into_any_element();
        }
        if p.protected() {
            return h_flex()
                .mx_5()
                .py_2()
                .gap_3()
                .items_start()
                .child(self.avatar(&p.author, 34., cx))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(self.user_line(p, i, cx))
                        .child(self.protected_card(p, i, cx)),
                )
                .into_any_element();
        }
        if p.kind.starts_with("system_") && p.files.is_empty() && !p.body.is_empty() {
            return v_flex()
                .mx_5()
                .py_1()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(
                    h_flex()
                        .gap_2()
                        .child(Icon::new(I::Info).small())
                        .child(div().flex_1().min_w_0().child(self.body(p, cx)))
                        .child(self.post_actions(p, i, cx)),
                )
                .when(!p.id.is_empty() && self.tools.menu == p.id, |d| {
                    d.child(self.options(p, cx))
                })
                .into_any_element();
        }
        if self.bubbles() {
            self.bubble(p, i, viewport, cx).into_any_element()
        } else {
            self.classic(p, i, cx).into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::outgoing;
    #[test]
    fn grouping_requires_same_author_day_and_conversation() -> Result<(), jiff::Error> {
        let mut a = outgoing("chat".into(), "user".into(), "ok".into(), String::new());
        a.id = "first".into();
        let today = Date::new(2026, 9, 29)?;
        let in_zone = |h, m| {
            today
                .at(h, m, 0, 0)
                .to_zoned(TimeZone::system())
                .map(|t| t.timestamp().as_millisecond())
        };
        a.time = in_zone(10, 0)?;
        let mut b = a.clone();
        b.id = "second".into();
        assert!(grouped(&a, &b));
        b.priority.level = murmur_core::Level::Important;
        assert!(!grouped(&a, &b));
        b.priority.level = murmur_core::Level::Standard;
        b.edited = 1;
        assert!(!grouped(&a, &b));
        b.edited = 0;
        b.time += 300_000;
        assert!(grouped(&a, &b));
        b.time += 1;
        assert!(!grouped(&a, &b));
        b.time = a.time;
        b.root = "root".into();
        assert!(!grouped(&a, &b));
        b.root.clear();
        b.author = "guest".into();
        assert!(!grouped(&a, &b));
        b.author.clone_from(&a.author);
        b.kind = "system_join_channel".into();
        assert!(!grouped(&a, &b));
        b.kind.clear();
        a.time = in_zone(23, 59)?;
        b.time = a.time + 120_000;
        assert!(!grouped(&a, &b));
        b.time = a.time;
        b.id.clear();
        assert!(!grouped(&a, &b));
        Ok(())
    }
    #[test]
    fn dates_cross_year_and_leap_day() -> Result<(), jiff::Error> {
        let now = Date::new(2024, 3, 1)?;
        assert_eq!(calendar(Date::new(2024, 2, 29)?, now), "Yesterday");
        assert_eq!(calendar(now, now), "Today");
        assert!(calendar(Date::new(2023, 1, 1)?, now).contains("2023"));
        assert!(day(i64::MAX).is_none());
        Ok(())
    }
    #[test]
    fn repeated_reaction_only_counts_once_per_user() {
        let mut p = outgoing("chat".into(), "user".into(), "ok".into(), String::new());
        for user in ["me", "other", "me", ""] {
            p.reactions.push(("+1".into(), user.into()));
        }
        assert_eq!(reactions(&p)["+1"].len(), 2);
        assert!(reactions(&p)["+1"].contains("me"));
    }
}
