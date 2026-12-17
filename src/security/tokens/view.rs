use super::{Editor, Expiry, Murmur, PRESETS, Panel, Reply, Token, expires};
use crate::{
    security::view::{hint, label},
    signin::field,
};
use gpui_kit::{
    Context,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        date_picker::DatePicker,
        h_flex,
        input::Input,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::security::tokens::{Issued, Status};

impl Editor {
    fn view(&self, busy: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let renew = self.prior.is_some();
        let explanation = self.limit.max_days().map_or_else(
            || "Choose a limited lifetime when possible.".to_owned(),
            |days| format!("Your server limits each token to {days} days."),
        );
        let selected = self.choice;
        v_flex()
            .w_full()
            .max_w(px(620.))
            .gap_3()
            .child(label(if renew {
                "Regenerate personal access token"
            } else {
                "New personal access token"
            }))
            .map(|r| {
                if let Some(row) = &self.prior {
                    r.child(hint(format!("{}  ·  {}", row.description, row.id()), cx))
                        .child("Regenerating will invalidate the previous secret.")
                } else {
                    r.child(hint(
                        "A personal token gives an application access to Mattermost as you.",
                        cx,
                    ))
                    .child(field(
                        "Description",
                        Input::new(&self.name).disabled(busy).tab_index(1),
                    ))
                }
            })
            .child(
                v_flex()
                    .gap_1()
                    .child(label("Expiry"))
                    .child(hint(explanation, cx)),
            )
            .child(
                h_flex().flex_wrap().gap_1().children(
                    PRESETS
                        .iter()
                        .copied()
                        .enumerate()
                        .filter(|(_, (pick, _))| self.limit.allows(*pick))
                        .map(|(i, (pick, title))| {
                            let active = selected == pick
                                || matches!(
                                    (pick, selected),
                                    (Expiry::Custom(_), Expiry::Custom(_))
                                );
                            Button::new(("token-lifetime", i))
                                .small()
                                .label(title)
                                .when(active, ButtonVariants::primary)
                                .tooltip(format!("{title} (Alt+{})", i + 1))
                                .disabled(busy)
                                .on_click(cx.listener(move |v, _, _, cx| v.preset(pick, cx)))
                        }),
                ),
            )
            .when(matches!(selected, Expiry::Custom(_)), |r| {
                r.child(
                    div().max_w(px(260.)).child(
                        DatePicker::new(&self.calendar)
                            .cleanable(true)
                            .disabled(busy),
                    ),
                )
            })
            .child(hint(
                self.limit
                    .resolve(selected, &jiff::Zoned::now())
                    .map_or_else(|_| "Dates use your local time zone.".to_owned(), expires),
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .justify_end()
                    .child(
                        Button::new("token-cancel")
                            .ghost()
                            .label("Cancel")
                            .disabled(busy)
                            .on_click(cx.listener(|v, _, w, cx| v.access_back(w, cx))),
                    )
                    .child(
                        Button::new("token-next")
                            .primary()
                            .label(if renew {
                                "Review replacement"
                            } else {
                                "Review token"
                            })
                            .tooltip("Review (Ctrl+S)")
                            .disabled(busy)
                            .on_click(cx.listener(|v, _, w, cx| v.review_token(w, cx))),
                    ),
            )
    }
}

impl Panel {
    pub(in crate::security) fn token_row(
        &self,
        i: usize,
        row: &Token,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let (status, color) = match row.status(jiff::Timestamp::now()) {
            Status::Disabled => ("Disabled", cx.theme().muted_foreground),
            Status::Expired => ("Expired", cx.theme().danger),
            Status::Expiring => ("Expires soon", cx.theme().warning),
            Status::Active => ("Active", cx.theme().success),
        };
        let enabled = row.enabled;
        let busy = self.pending.is_some();
        self.row(i, cx)
            .child(
                h_flex()
                    .gap_3()
                    .child(Icon::new(I::KeyRound).text_color(color))
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(label(row.description.clone()))
                            .child(hint(expires(row.expires), cx)),
                    )
                    .child(div().text_sm().text_color(color).child(status))
                    .child(self.expand(i, cx)),
            )
            .when(self.expanded == Some(i), |r| {
                r.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(hint(format!("Token ID  {}", row.id()), cx))
                        .child(div().flex_1())
                        .when(enabled, |d| {
                            d.child(
                                Button::new(("token-rotate", i))
                                    .small()
                                    .icon(I::RefreshCw)
                                    .label("Regenerate")
                                    .tooltip("Regenerate (Ctrl+R)")
                                    .disabled(busy)
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        v.edit_token(Some(i), w, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new(("token-switch", i))
                                .small()
                                .label(if enabled { "Disable" } else { "Enable" })
                                .tooltip("Disable or enable (Ctrl+D)")
                                .disabled(busy)
                                .on_click(cx.listener(move |v, _, _, cx| v.toggle_token(i, cx))),
                        )
                        .child(self.remove(i, "Revoke", cx)),
                )
            })
    }
    fn issued_view(&self, issued: &Issued, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let token = &issued.token;
        let action = if self.reveal { "Hide" } else { "Reveal" };
        let unexpected = issued.requested_expiry != 0
            && (token.expires == 0 || token.expires > issued.requested_expiry);
        v_flex().gap_3().w_full().max_w(px(620.))
            .child(label("Save your personal access token"))
            .child(hint(format!("{}  ·  {}",token.description,expires(token.expires)),cx))
            .when(unexpected, |r|r.child(div().text_color(cx.theme().danger)
                  .child("The server issued a longer lifetime than requested. Revoke this token if the expiry is unsuitable.")))
            .child("You cannot retrieve this secret after leaving this screen. Store it in a password manager.")
            .child(h_flex().gap_2().flex_wrap().p_3().rounded_md().bg(cx.theme().muted)
                .child(div().flex_1().text_sm().child(if self.reveal{issued.secret().to_owned()}else{"••••••••••••••••".to_owned()}))
                .child(Button::new("token-reveal").small().label(action)
                        .icon(if self.reveal{I::EyeOff}else{I::Eye})
                        .tooltip("Show or hide the secret (Ctrl+R)")
                        .on_click(cx.listener(|v,_,_,cx|v.secret_action(false,cx))))
                .child(Button::new("token-copy").small().primary().icon(I::Copy).label("Copy")
                        .tooltip("Copy secret to clipboard (Ctrl+C)")
                        .on_click(cx.listener(|v,_,_,cx|v.secret_action(true,cx)))))
            .child(hint("Copying may add this secret to clipboard history.",cx))
            .child(h_flex().justify_end().child(
                Button::new("token-finish").label("Done").tooltip("Close secret (Esc)")
                    .on_click(cx.listener(|v,_,w,cx|v.access_back(w,cx)))))
    }
    pub(in crate::security) fn token_view(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .id("manage-token")
            .min_h_0()
            .items_center()
            .p_5()
            .overflow_y_scroll()
            .map(|d| {
                if let Some(Reply::Issued(issued)) = &self.rows {
                    d.child(self.issued_view(issued, cx))
                } else if let Some(editor) = &self.token {
                    d.child(editor.view(self.writing(), cx))
                } else {
                    d
                }
            })
    }
}
