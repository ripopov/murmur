use super::{Action, Confirm, Murmur, now};
use crate::theme::icon;
use gpui_kit::{
    ClipboardItem, FontWeight,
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
use murmur_core::{Post, burn::Stamp};

pub(super) fn duration(ms: i64) -> String {
    let seconds = ms.saturating_add(999).max(0) / 1000;
    if seconds >= 60 && seconds % 60 == 0 {
        format!("{} min", seconds / 60)
    } else if seconds >= 60 {
        format!("{} min {} sec", seconds / 60, seconds % 60)
    } else {
        format!("{seconds} sec")
    }
}

fn countdown(ms: i64) -> String {
    let seconds = ms.saturating_add(999).max(0) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Murmur {
    fn burn_caption(&self, stamp: &Stamp, own: bool, at: i64) -> String {
        if let Some(until) = stamp.opened_until {
            return format!("Disappears in {}", countdown(until.saturating_sub(at)));
        }
        if own {
            let count = stamp.readers;
            return self.signals.members.filter(|&total| total > 1).map_or_else(
                || format!("Opened by {count}"),
                |total| format!("Opened by {count} of {}", total - 1),
            );
        }
        let length = stamp
            .duration_ms
            .unwrap_or_else(|| self.config.burn_seconds.saturating_mul(1000));
        format!("Disappears {} after opening", duration(length))
    }

    fn burn_prompt(
        &self,
        p: &Post,
        prompt: &Confirm,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = prompt.action == Action::Open;
        let remember = prompt.remember;
        let text = if open {
            "Opening starts the timer on all your devices. You won’t be able to reopen this message after it expires."
        } else if p.author == self.me {
            "Delete this message for everyone? Recipients will lose access immediately."
        } else {
            "Delete your copy now? You won’t be able to open it again."
        };
        v_flex()
            .gap_2()
            .text_sm()
            .child(text)
            .when(open, |d| {
                d.child(
                    h_flex().child(
                        Button::new("remember-reveal")
                            .small()
                            .ghost()
                            .icon(if remember { I::SquareCheck } else { I::Square })
                            .label("Don’t ask again on this account")
                            .on_click(cx.listener(|v, _, _, cx| {
                                if let Some(p) = v.burn.prompt.as_mut() {
                                    p.remember = !p.remember;
                                }
                                cx.notify();
                            })),
                    ),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("apply-reveal")
                            .small()
                            .when_else(open, ButtonVariants::primary, ButtonVariants::danger)
                            .label(if open { "Reveal message" } else { "Delete now" })
                            .on_click(cx.listener(|v, _, _, cx| v.confirm_burn(cx))),
                    )
                    .child(
                        Button::new("cancel-reveal")
                            .small()
                            .ghost()
                            .label("Cancel")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.burn.prompt = None;
                                v.scroll.invalidate();
                                cx.notify();
                            })),
                    ),
            )
    }

    fn burn_actions(
        &self,
        p: &Post,
        i: usize,
        seen: bool,
        active: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let own = p.author == self.me;
        let first = !own && !active;
        let id = p.id.clone();
        let erase = id.clone();
        let waiting = self
            .burn
            .entries
            .get(&id)
            .is_some_and(|e| e.pending.is_some());
        h_flex()
            .gap_1()
            .flex_wrap()
            .when(first && self.state.skip_reveal_warning, |d| {
                d.child(
                    icon(
                        ("restore-reveal", i),
                        I::ShieldCheck,
                        "Ask before revealing messages again",
                    )
                    .small()
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.state.skip_reveal_warning = false;
                        v.persist();
                        v.scroll.invalidate();
                        cx.notify();
                    })),
                )
            })
            .child(
                Button::new(("reveal", i))
                    .small()
                    .disabled(waiting)
                    .when_else(first, ButtonVariants::primary, ButtonVariants::ghost)
                    .icon(if seen { I::EyeOff } else { I::Eye })
                    .label(if waiting {
                        "Working…"
                    } else if seen {
                        "Hide"
                    } else if first {
                        "Reveal"
                    } else {
                        "View"
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if seen {
                            v.burn.forget(&id);
                            v.scroll.invalidate();
                            cx.notify();
                        } else {
                            v.ask_burn(&id, Action::Open, cx);
                        }
                    })),
            )
            .when(own, |d| {
                d.when_some(p.redirect(&self.host), |d, link| {
                    d.child(
                        icon(("burn-link", i), I::Link, "Copy message link")
                            .small()
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                            })),
                    )
                })
            })
            .when(!first, |d| {
                d.child(
                    icon(
                        ("burn-delete", i),
                        I::Trash,
                        if own {
                            "Delete for everyone"
                        } else {
                            "Delete my copy"
                        },
                    )
                    .small()
                    .disabled(waiting)
                    .on_click(
                        cx.listener(move |v, _, _, cx| v.ask_burn(&erase, Action::Erase, cx)),
                    ),
                )
            })
    }

    pub fn protected_card(
        &self,
        p: &Post,
        i: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let at = now();
        let Some(stamp) = p.burn.as_deref() else {
            return h_flex()
                .gap_2()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(I::LockKeyhole).small())
                .child("Message restricted")
                .into_any_element();
        };
        if stamp.expired(at) {
            return div().into_any_element();
        }
        let own = p.author == self.me;
        let active = stamp.opened_until.is_some();
        let entry = self.burn.entries.get(&p.id);
        let body = entry.and_then(|e| e.open.as_ref()?.content(at));
        let prompt = self.burn.prompt.as_ref().filter(|v| v.id == p.id);
        let caption = self.burn_caption(stamp, own, at);
        v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .rounded_lg()
            .p_3()
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .text_color(cx.theme().warning)
                            .child(Icon::new(I::Flame).size(px(19.))),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(144.))
                            .gap_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_sm()
                                    .child("Burn on read"),
                            )
                            .child(
                                div()
                                    .id(("burn-caption",i))
                                    .when(own, |d|d.tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(
                                        "Only you can see this count. Your timer starts when everyone has opened the message."
                                    ).build(w,cx)))
                                    .text_xs()
                                    .text_color(if active {
                                        cx.theme().primary
                                    } else {
                                        cx.theme().muted_foreground
                                    })
                                    .child(caption),
                            ),
                    )
                    .when(prompt.is_none(), |d| {
                        d.child(self.burn_actions(p, i, body.is_some(), active, cx))
                    }),
            )
            .when_some(prompt, |d, ask| d.child(self.burn_prompt(p, ask, cx)))
            .when_some(body, |d, (text, files)| {
                d.when(!text.is_empty(), |d| {
                    d.child(div().w_full().child(text.to_owned()))
                })
                .when(!files.is_empty(), |d| {
                    d.child(self.burn_files(p, files, cx))
                })
            })
            .when_some(entry.filter(|e| !e.error.is_empty()), |d, e| {
                d.child(div().text_sm().text_color(cx.theme().danger).child(e.error))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn countdown_rounds_up_only_for_remaining_fractional_seconds() {
        assert_eq!(countdown(60_001), "1:01");
        assert_eq!(countdown(1), "0:01");
        assert_eq!(countdown(-1), "0:00");
        assert_eq!(duration(10 * 60_000), "10 min");
        assert_eq!(duration(90_000), "1 min 30 sec");
        assert_eq!(duration(7000), "7 sec");
    }
}
