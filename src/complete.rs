mod references;
use crate::{Murmur, markup::Edit, theme::icon};
use gpui_kit::{
    Focusable, KeystrokeEvent, Task, Window,
    assets::IconName as I,
    component::{ActiveTheme, Icon, Sizable, h_flex, v_flex},
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Command, CommandReply, Feature, Invocation, Kind, Origin, Suggestion, Token,
    references::Roster, transfer::Id,
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Completion {
    pub generation: u64,
    token: Option<Token>,
    timer: Option<Task<()>>,
    suggestions: Vec<Suggestion>,
    selected: usize,
    moved: bool,
    sent: bool,
    allow_name: bool,
    pub fetching: Option<Id>,
    roster: Option<Box<Roster>>,
    running: HashMap<String, usize>,
    replies: HashMap<String, CommandReply>,
    rejected: HashSet<String>,
    literal: Option<(String, String)>,
}
impl Completion {
    pub fn action_reply(&mut self, slot: String, reply: CommandReply) {
        self.clear_failure(&slot);
        self.replies.insert(slot, reply);
    }
    pub fn clear(&mut self) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.generation = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.suggestions.clear();
        self.timer = None;
        self.selected = 0;
        self.sent = false;
        self.allow_name = false;
        self.moved = false;
        self.token = None;
    }
    pub fn as_literal(&self, slot: &str, body: &str) -> bool {
        self.literal
            .as_ref()
            .is_some_and(|(key, text)| key == slot && text == body)
    }
    pub fn disarm(&mut self) {
        if let Some((slot, _)) = self.literal.take() {
            self.clear_failure(&slot);
        }
    }
    pub fn clear_failure(&mut self, slot: &str) {
        if self.literal.as_ref().is_some_and(|(key, _)| key == slot) {
            self.literal = None;
        }
        if self.rejected.remove(slot) {
            self.replies.remove(slot);
        }
    }
    fn accept(&mut self, generation: u64, rows: Vec<Suggestion>) {
        if generation != self.generation || self.token.is_none() {
            return;
        }
        for row in rows {
            if !self.suggestions.iter().any(|a| a.value == row.value) {
                self.suggestions.push(row);
            }
        }
        self.sort();
        self.suggestions.truncate(64);
        self.selected = self.selected.min(self.suggestions.len().saturating_sub(1));
    }
}
fn local(token: &Token) -> Vec<Suggestion> {
    let term = token.term.to_lowercase();
    let mut list = vec![];
    if token.kind == Kind::Emoji {
        for glyph in
            murmur_core::emoji::all().filter(|s| s.group != "tone" || term.contains("_skin"))
        {
            if glyph.names().any(|code| code.starts_with(&term)) {
                list.push(Suggestion {
                    origin: Origin::Standard,
                    value: glyph.name.into(),
                    detail: glyph.name.replace(['_', '-'], " "),
                    id: String::new(),
                });
            }
        }
        list.sort_by_cached_key(|s| (s.value.len(), s.value.clone()));
        list.truncate(8);
    }
    list
}
impl Murmur {
    pub fn complete(&mut self, cx: &Context<Self>) {
        let token = self.active_token(cx);
        if self.completion.token == token {
            return;
        }
        self.completion.clear();
        let Some(token) = token else {
            self.completion.allow_name = self.completion.fetching.is_some();
            return;
        };
        let generation = self.completion.generation;
        let query = token.request(generation, &self.team, &self.channel, &self.reply);
        match token.kind {
            Kind::User => self.prepare_mentions(&token),
            Kind::Channel => self.completion.suggestions = self.local_channels(&token),
            _ => self.completion.suggestions = local(&token),
        }
        let fetch = match token.kind {
            Kind::Command => self.config.enabled(Feature::Commands),
            Kind::Emoji => self.config.enabled(Feature::CustomEmoji),
            Kind::User => !token.term.contains(' '),
            Kind::Channel => true,
        };
        self.completion.token = Some(token);
        self.completion.sort();
        if fetch {
            let id = self.composer.entity_id();
            self.completion.timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(135))
                    .await;
                let _ = this.update(cx, |v, _| {
                    v.in_chat(id, |v| {
                        if v.completion.generation == generation {
                            v.completion.sent = true;
                            v.request(query);
                            v.search_groups();
                        }
                    });
                });
            }));
        }
    }
    pub fn suggestions(&mut self, generation: u64, rows: Vec<Suggestion>) {
        if generation != self.completion.generation {
            return;
        }
        if self
            .completion
            .token
            .as_ref()
            .is_some_and(|t| t.kind == Kind::User)
        {
            self.load_profiles(
                rows.iter()
                    .filter(|r| matches!(r.origin, Origin::Member | Origin::Outside))
                    .map(|r| r.id.clone()),
                false,
            );
        }
        self.completion.accept(generation, rows);
    }
    fn choose(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.completion.suggestions.get(index) else {
            return;
        };
        let Some(token) = self.completion.token.as_ref() else {
            return;
        };
        let field = self.composer.read(cx);
        let text = field.value();
        if self.active_token(cx).as_ref() != Some(token) {
            self.completion.clear();
            cx.notify();
            return;
        }
        let edit = Edit::replace(token.range.clone(), token.replacement(&text, &item.value));
        self.completion.clear();
        self.apply_edit(edit, w, cx);
    }
    pub fn completion_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.composer.read(cx).focus_handle(cx).is_focused(w) || self.completion.token.is_none()
        {
            return false;
        }
        let m = e.keystroke.modifiers;
        if m.control || m.alt || m.shift {
            return false;
        }
        let key = e.keystroke.key.as_str();
        let n = self.completion.suggestions.len();
        match key {
            "escape" => self.completion.clear(),
            "pageup" | "pagedown" if n != 0 => {
                self.completion.moved = true;
                self.completion.selected = if key == "pageup" {
                    self.completion.selected.saturating_sub(5)
                } else {
                    (self.completion.selected + 5).min(n - 1)
                };
            }
            "up" | "down" if n != 0 => {
                self.completion.moved = true;
                self.completion.selected =
                    (self.completion.selected + if key == "up" { n - 1 } else { 1 }) % n;
            }
            "enter" | "tab" if n != 0 => {
                let selected = self.completion.selected;
                if key == "enter"
                    && self.completion.token.as_ref().is_some_and(|t| {
                        t.kind == Kind::Command
                            && t.term == self.completion.suggestions[selected].value
                    })
                {
                    return false;
                }
                self.choose(selected, w, cx);
            }
            "left" | "right" | "home" | "end" => {
                self.completion.clear();
                cx.notify();
                return false;
            }
            _ => return false,
        }
        true
    }
    fn suggestion_row(
        &self,
        index: usize,
        row: &Suggestion,
        kind: Kind,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let prefix = match kind {
            Kind::Command => "/",
            Kind::User => "@",
            Kind::Channel => "~",
            Kind::Emoji => ":",
        };
        let label = if kind == Kind::Emoji {
            format!(":{}:", row.value)
        } else {
            format!("{prefix}{}", row.value)
        };
        let selected = self.completion.selected == index;
        h_flex()
            .id(("complete", index))
            .gap_2()
            .px_2()
            .h(px(36.))
            .rounded_md()
            .cursor_pointer()
            .when(selected, |d| {
                d.bg(cx.theme().sidebar_accent)
                    .text_color(cx.theme().sidebar_accent_foreground)
            })
            .hover(|d| d.bg(cx.theme().accent))
            .map(|d| match kind {
                Kind::User if row.origin == Origin::Group => d.child(Icon::new(I::Users).small()),
                Kind::User if !row.id.is_empty() => d.child(self.avatar(&row.id, 26., cx)),
                Kind::Emoji => d.child(
                    div()
                        .w(px(25.))
                        .truncate()
                        .child(self.glyph(&row.value, 21.)),
                ),
                _ => d.child(
                    Icon::new(match kind {
                        Kind::Channel => I::Hash,
                        Kind::Command => I::Terminal,
                        _ => I::AtSign,
                    })
                    .small(),
                ),
            })
            .child(div().truncate().child(label))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(row.detail.clone()),
            )
            .when(selected, |d| {
                d.when(self.completion.suggestions.len() > 5, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{} / {}",
                                index + 1,
                                self.completion.suggestions.len()
                            )),
                    )
                })
                .child(Icon::new(I::CornerDownLeft).small())
            })
            .on_click(self.listen(cx, move |v, _, w, cx| v.choose(index, w, cx)))
    }
    pub fn completion_list(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let n = if compact { 3 } else { 5 };
        let start = (self.completion.selected + 1).saturating_sub(n);
        let count = self.completion.suggestions.len();
        v_flex()
            .id("composer-choices")
            .when_some(self.completion.token.as_ref(), |d, t| {
                d.when(!self.completion.suggestions.is_empty(), |d| {
                    d.gap_1()
                        .p_1()
                        .when(count > n, |d| {
                            d.on_scroll(self.listen(cx, |v, e: &gpui_kit::ScrollEvent, _, cx| {
                                let delta = e.delta.pixel_delta(px(24.)).y;
                                let menu = &mut v.completion;
                                menu.moved = true;
                                if delta < px(0.) {
                                    menu.selected = (menu.selected + 1)
                                        .min(menu.suggestions.len().saturating_sub(1));
                                } else if delta > px(0.) {
                                    menu.selected = menu.selected.saturating_sub(1);
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }))
                        })
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .children(
                            self.completion
                                .suggestions
                                .iter()
                                .enumerate()
                                .skip(start)
                                .take(n)
                                .map(|(i, row)| self.suggestion_row(i, row, t.kind, cx)),
                        )
                })
            })
    }
}
impl Murmur {
    pub fn invoke(
        &mut self,
        text: String,
        target: Option<murmur_core::Post>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let slot = self.slot();
        if self
            .state
            .files
            .get(&slot)
            .is_some_and(|files| !files.is_empty())
        {
            self.notice = "Remove attachments before running a command";
        } else if text.trim() == "/leave"
            && self
                .browser
                .members
                .get(&self.channel)
                .is_some_and(murmur_core::Membership::direct)
        {
            self.close_shortcut(w, cx);
        } else {
            self.completion.clear_failure(&slot);
            self.completion.replies.remove(&slot);
            self.completion.clear();
            self.save(cx);
            let job = Invocation {
                channel: self.channel.clone(),
                root: self.reply.clone(),
                team: self.team.clone(),
                text,
            };
            if !job.hold(&mut self.state) {
                return;
            }
            *self.completion.running.entry(slot.clone()).or_default() += 1;
            self.persist();
            self.reset_composer(String::new(), w, cx);
            self.request(if let Some(p) = target {
                Command::ReactTo(Box::new(p), job)
            } else {
                Command::Invoke(job)
            });
        }
        cx.notify();
    }
    pub fn executed(
        &mut self,
        job: &Invocation,
        result: Result<CommandReply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let slot = job.slot();
        if let Some(count) = self.completion.running.get_mut(&slot) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.completion.running.remove(&slot);
            }
        }
        let restored = job.finish(&mut self.state, result.is_ok());
        if restored && self.slot() == slot {
            self.restore_draft_text(w, cx);
        }
        self.persist();
        match result {
            Ok(reply) => {
                if self.team == job.team {
                    self.authorize_dialog(&reply.trigger, &job.channel, w, cx);
                }
                if let Some((name, true)) = murmur_core::reaction_expression(&job.text) {
                    self.state.reactions.record(name);
                }
                if !reply.redirect.is_empty() || !reply.message.is_empty() {
                    self.completion.clear_failure(&slot);
                    self.completion.replies.insert(slot.clone(), reply);
                }
                self.delay_drafts(cx);
                if slot == self.slot() {
                    self.notice = "";
                    self.refresh_history();
                }
            }
            Err(reason) => {
                self.completion.clear_failure(&slot);
                let message = if restored && self.slot() == slot && reason == Invocation::UNKNOWN {
                    self.completion.literal = Some((slot.clone(), job.text.clone()));
                    "Unknown command. Send again to post this text to the conversation.".into()
                } else {
                    format!("Command failed. {reason}")
                };
                self.completion.rejected.insert(slot.clone());
                self.completion.replies.insert(
                    slot,
                    CommandReply {
                        message,
                        ..CommandReply::default()
                    },
                );
            }
        }
    }
    fn unconfirmed_controls(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::component::button::{Button, ButtonVariants};
        h_flex()
            .flex_wrap()
            .gap_1()
            .px_2()
            .text_sm()
            .child(
                div()
                    .flex_1()
                    .child("Command unconfirmed • check before retry"),
            )
            .child(
                Button::new("recover-command")
                    .small()
                    .label("Restore")
                    .on_click(self.listen(cx, |v, _, w, cx| {
                        let slot = v.slot();
                        if v.state.resolve_command(&slot, true) {
                            v.draft_changed(&slot, cx);
                            v.restore_draft_text(w, cx);
                            v.composer.read(cx).focus_handle(cx).focus(w, cx);
                        } else {
                            v.notice = "Finish your current draft before restoring this command";
                        }
                        cx.notify();
                    })),
            )
            .child(
                icon("copy-command", I::Copy, "Copy command")
                    .small()
                    .on_click(self.listen(cx, |v, _, _, cx| {
                        if let Some(command) = v.state.unconfirmed_command(&v.slot()) {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                command.to_owned(),
                            ));
                        }
                    })),
            )
            .child(
                Button::new("dismiss-command")
                    .ghost()
                    .small()
                    .label("Discard")
                    .on_click(self.listen(cx, |v, _, _, cx| {
                        let _ = v.state.resolve_command(&v.slot(), false);
                        v.persist();
                        cx.notify();
                    })),
            )
    }
    pub fn command_result(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::component::button::Button;
        let slot = self.slot();
        let literal = self
            .completion
            .as_literal(&slot, &self.composer.read(cx).value());
        v_flex()
            .when(self.completion.running.contains_key(&slot), |d| {
                d.text_sm().px_2().child("Running command…")
            })
            .when(
                !self.completion.running.contains_key(&slot)
                    && self.state.unconfirmed_command(&slot).is_some(),
                |d| d.child(self.unconfirmed_controls(cx)),
            )
            .when_some(self.completion.replies.get(&slot), |d, reply| {
                let url = reply.redirect.clone();
                d.child(
                    h_flex()
                        .gap_1()
                        .items_start()
                        .px_2()
                        .child(
                            v_flex()
                                .id("reply-card")
                                .flex_1()
                                .min_w_0()
                                .overflow_y_scroll()
                                .max_h(px(144.))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Only visible to you"),
                                )
                                .child(self.markdown("command-reply", &reply.message, cx))
                                .when(!url.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .id("command-redirect")
                                            .cursor_pointer()
                                            .text_color(cx.theme().link)
                                            .child(url.clone())
                                            .on_click(self.listen(cx, move |_, _, _, cx| {
                                                cx.open_url(&url);
                                            })),
                                    )
                                }),
                        )
                        .when(literal, |d| {
                            d.child(
                                Button::new("post-as-text")
                                    .small()
                                    .label("Send as message")
                                    .on_click(self.listen(cx, |v, _, w, cx| {
                                        if v.completion
                                            .as_literal(&v.slot(), &v.composer.read(cx).value())
                                        {
                                            v.submit(w, cx);
                                            v.composer.read(cx).focus_handle(cx).focus(w, cx);
                                        }
                                    })),
                            )
                        })
                        .child(
                            icon("close-response", I::X, "Dismiss response")
                                .small()
                                .on_click(self.listen(cx, move |v, _, _, cx| {
                                    v.completion.clear_failure(&slot);
                                    v.completion.replies.remove(&slot);
                                    cx.notify();
                                })),
                        ),
                )
            })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_command_confirmation_expires_on_edit_or_navigation() {
        let mut c = Completion {
            literal: Some(("room".into(), "/murmur".into())),
            rejected: HashSet::from(["room".into()]),
            ..Completion::default()
        };
        assert!(c.as_literal("room", "/murmur"));
        assert!(!c.as_literal("other", "/murmur"));
        assert!(!c.as_literal("room", "/private"));
        c.clear();
        assert!(c.as_literal("room", "/murmur"));
        c.disarm();
        assert!(!c.as_literal("room", "/murmur"));
        assert!(c.rejected.is_empty());
    }
    #[test]
    fn stale_results_cannot_replace_the_active_prefix() {
        let mut c = Completion {
            token: Token::at("@a", 2),
            ..Completion::default()
        };
        let rows = || {
            vec![Suggestion {
                value: "alice".into(),
                origin: Origin::Member,
                id: "1".into(),
                detail: "Alice".into(),
            }]
        };
        c.accept(0, rows());
        assert_eq!(c.suggestions.len(), 1);
        c.clear();
        c.token = Token::at("~other", 6);
        c.accept(0, rows());
        assert!(c.suggestions.is_empty());
    }
    #[test]
    fn group_matches_preserve_manual_selection_and_expire_on_role_changes() {
        let row = |name: &str, origin| Suggestion {
            origin,
            value: name.into(),
            ..Suggestion::default()
        };
        let mut c = Completion {
            token: Token::at("@ops", 4),
            ..Completion::default()
        };
        c.accept(
            0,
            vec![
                row("ops-east", Origin::Member),
                row("ops-self", Origin::Outside),
            ],
        );
        c.selected = 1;
        c.moved = true;
        c.accept(
            0,
            vec![row("ops", Origin::Group), row("ops-east", Origin::Member)],
        );
        assert_eq!(c.suggestions.len(), 3);
        assert_eq!(c.suggestions[0].value, "ops");
        assert_eq!(c.suggestions[c.selected].value, "ops-self");
        c.invalidate_members();
        c.accept(0, vec![row("ops", Origin::Group)]);
        assert!(c.suggestions.is_empty());
    }
    #[test]
    fn local_prefix_suggestions_are_bounded() -> Result<(), &'static str> {
        let options = local(&Token::at(":wa", 3).ok_or("token")?);
        assert!(options.iter().any(|entry| entry.value == "wave"));
        assert!(options.len() <= 8);
        assert!(local(&Token::at("@ch", 3).ok_or("channel")?).is_empty());
        Ok(())
    }
}
