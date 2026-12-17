//! Personal access tokens are only managed inside the selected account.
mod view;
use super::{Confirm, Murmur, Operation, Panel, Reply, Request, Token, view::rows::date};
use gpui_kit::{
    AppContext, ClipboardItem, Context, Entity, Focusable, KeystrokeEvent, Window,
    component::{
        calendar::Matcher,
        date_picker::{DatePickerEvent, DatePickerState},
        input::{InputEvent, InputState},
    },
};
use jiff::{ToSpan, Zoned};
use murmur_core::{
    Feature,
    security::tokens::{Expiry, Lifetime, Tokens},
};

pub(super) struct Editor {
    prior: Option<Token>,
    name: Entity<InputState>,
    calendar: Entity<DatePickerState>,
    choice: Expiry,
    limit: Lifetime,
}
pub(super) struct Review {
    pub title: String,
    pub notice: String,
    pub action: &'static str,
    pub request: Request,
}

const PRESETS: [(Expiry, &str); 6] = [
    (Expiry::Never, "No expiry"),
    (Expiry::Week, "7 days"),
    (Expiry::Month, "30 days"),
    (Expiry::Quarter, "90 days"),
    (Expiry::Year, "1 year"),
    (Expiry::Custom(None), "Custom"),
];

pub(super) fn confirm(row: &Token, op: Operation) -> (String, String, &'static str) {
    let (verb, detail) = match op {
        Operation::Enable => (
            "Enable",
            "Applications with this token can use it again until it expires.",
        ),
        Operation::Disable => (
            "Disable",
            "Applications using the token will lose access. You can enable it again.",
        ),
        Operation::Revoke => (
            "Revoke",
            "Applications using the token will lose access permanently.",
        ),
    };
    (
        format!("{verb} “{}”?", row.description),
        format!("{detail} Token ID  {}", row.id()),
        verb,
    )
}

fn expires(at: i64) -> String {
    if at == 0 {
        "No expiry".into()
    } else {
        format!("Expires {}", date(at))
    }
}
impl Editor {
    fn new(
        prior: Option<Token>,
        limit: Lifetime,
        w: &mut Window,
        cx: &mut Context<Murmur>,
    ) -> Self {
        let today = Zoned::now().date();
        let choice = limit.initial(today);
        let max = limit
            .max_days()
            .and_then(|n| today.checked_add(i64::from(n).days()).ok());
        let calendar = cx.new(|cx| {
            DatePickerState::new(w, cx)
                .date_format("%Y-%m-%d")
                .disabled_matcher(Matcher::interval(
                    today.to_string().parse().ok(),
                    max.and_then(|day| day.to_string().parse().ok()),
                ))
        });
        if let Expiry::Custom(Some(day)) = choice {
            calendar.update(cx, |v, cx| {
                v.set_date(
                    gpui_kit::component::calendar::Date::Single(day.to_string().parse().ok()),
                    w,
                    cx,
                );
            });
        }
        let name = cx.new(|cx| InputState::new(w, cx).placeholder("For example, calendar sync"));
        cx.subscribe_in(&name, w, |v, source, e: &InputEvent, w, cx| {
            if matches!(e, InputEvent::PressEnter { .. })
                && v.security
                    .as_ref()
                    .and_then(|p| p.token.as_ref())
                    .is_some_and(|t| t.name == *source)
            {
                v.review_token(w, cx);
            }
        })
        .detach();
        cx.subscribe_in(
            &calendar,
            w,
            |v, source, DatePickerEvent::Change(value), _, cx| {
                if let Some(p) = v
                    .security
                    .as_mut()
                    .filter(|p| p.confirm.is_none() && !p.writing())
                    && let Some(form) = p.token.as_mut().filter(|t| t.calendar == *source)
                {
                    form.choice = Expiry::Custom(
                        value
                            .start()
                            .and_then(|t| t.date().to_string().parse().ok()),
                    );
                    p.issue = None;
                    cx.notify();
                }
            },
        )
        .detach();
        Self {
            prior,
            name,
            calendar,
            choice,
            limit,
        }
    }
    pub(super) fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        if self.prior.is_none() {
            self.name.read(cx).focus_handle(cx).focus(w, cx);
        }
    }
    fn review(&self, choices: &Tokens, cx: &Context<Murmur>) -> Result<Review, &'static str> {
        let at = self.limit.resolve(self.choice, &Zoned::now())?;
        let expiry = expires(at);
        let (title, action, warning, request) = if let Some(row) = &self.prior {
            (
                format!("Regenerate “{}”?", row.description),
                "Regenerate",
                "The old token stops working immediately. Update the applications that use it.",
                row.regenerate(choices, self.choice)?,
            )
        } else {
            let value = self.name.read(cx).value();
            (
                format!("Create “{}”?", value.trim()),
                "Create token",
                "Anyone with this token can act as you. Keep it private.",
                choices.create(&value, self.choice)?,
            )
        };
        Ok(Review {
            title,
            notice: format!("{expiry}. {warning} The secret will only appear on the next screen."),
            action,
            request,
        })
    }
}
impl Panel {
    const fn tokens(&self) -> Option<&Tokens> {
        if let Some(Reply::Tokens(t)) = &self.rows {
            Some(t)
        } else {
            None
        }
    }
    pub const fn cover_token(&mut self) {
        self.reveal = false;
    }
}
impl Murmur {
    pub(super) fn can_manage_tokens(&self) -> bool {
        self.config.enabled(Feature::PersonalTokens)
            && self
                .contacts
                .people
                .get(&self.me)
                .is_some_and(|p| p.token_role)
    }

    pub(super) fn edit_token(
        &mut self,
        index: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_manage_tokens() {
            return;
        }
        let Some(p) = self
            .security
            .as_mut()
            .filter(|p| p.pending.is_none() && !p.form())
        else {
            return;
        };
        let Some(rows) = p.tokens() else {
            return;
        };
        let prior = if let Some(i) = index {
            let Some(token) = rows.page.rows.get(i).filter(|r| r.enabled) else {
                return;
            };
            Some(token.clone())
        } else {
            None
        };
        let form = Editor::new(prior, rows.lifetime, w, cx);
        p.focus.focus(w, cx);
        form.focus(w, cx);
        p.token = Some(form);
        p.note = None;
        p.issue = None;
        cx.notify();
    }
    pub(super) fn toggle_token(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(p) = self
            .security
            .as_mut()
            .filter(|p| p.pending.is_none() && !p.form())
            && let Some(row) = p.tokens().and_then(|t| t.page.rows.get(i))
        {
            p.confirm = Some(Confirm::Token(
                row.clone(),
                if row.enabled {
                    Operation::Disable
                } else {
                    Operation::Enable
                },
            ));
            p.selected = Some(i);
            cx.notify();
        }
    }
    fn review_token(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self
            .security
            .as_mut()
            .filter(|p| p.pending.is_none() && p.confirm.is_none())
        else {
            return;
        };
        let (Some(t), Some(editor)) = (p.tokens(), p.token.as_ref()) else {
            return;
        };
        match editor.review(t, cx) {
            Ok(review) => {
                p.issue = None;
                p.focus.focus(w, cx);
                p.confirm = Some(Confirm::Issue(Box::new(review)));
            }
            Err(msg) => p.issue = Some(msg),
        }
        cx.notify();
    }
    fn preset(&mut self, choice: Expiry, cx: &mut Context<Self>) {
        if let Some(p) = self
            .security
            .as_mut()
            .filter(|p| p.pending.is_none() && p.confirm.is_none())
            && let Some(editor) = p.token.as_mut().filter(|t| t.limit.allows(choice))
        {
            editor.choice = if matches!(choice, Expiry::Custom(_)) {
                Expiry::Custom(
                    editor
                        .calendar
                        .read(cx)
                        .date()
                        .start()
                        .and_then(|t| t.to_string().parse().ok()),
                )
            } else {
                choice
            };
            p.issue = None;
            cx.notify();
        }
    }
    fn secret_action(&mut self, copy: bool, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.security
            && let Some(Reply::Issued(result)) = &p.rows
        {
            if copy {
                cx.write_to_clipboard(ClipboardItem::new_string(result.secret().to_owned()));
                p.note = Some("Copied. Clear the clipboard after pasting into your application.");
            } else {
                p.reveal = !p.reveal;
            }
            cx.notify();
        }
    }
    pub(super) fn token_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if self.security.as_ref().is_some_and(Panel::issued) {
            match key {
                "c" if m.control => self.secret_action(true, cx),
                "r" if m.control => self.secret_action(false, cx),
                _ => return false,
            }
        } else if key == "s" && m.control {
            self.review_token(w, cx);
        } else if m.alt
            && let Ok(n) = key.parse::<usize>()
            && let Some((choice, _)) = n.checked_sub(1).and_then(|i| PRESETS.get(i))
        {
            self.preset(*choice, cx);
        } else {
            return false;
        }
        true
    }
}
