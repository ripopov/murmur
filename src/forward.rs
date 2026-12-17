//! Keep the destination and note separate from both channel drafts.
use crate::{Murmur, input, theme::icon};
use gpui_kit::{
    Entity, Focusable, FontWeight, KeystrokeEvent, SharedString, Task, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Command, Embed, Feature, Item, Post, Profile,
    forward::{self, Delivery, Destination, Reply, Request, Target},
    quote::excerpt,
};
use std::collections::HashSet;

struct Attempt {
    target: Target,
    pending: String,
    comment: String,
    link: bool,
}
pub struct Form {
    post: Post,
    kind: String,
    ticket: u64,
    field: Entity<InputState>,
    comment: Entity<TextareaState>,
    channels: Vec<Destination>,
    people: Vec<Item>,
    results: Vec<Destination>,
    selected: usize,
    choice: Option<Destination>,
    link: bool,
    busy: bool,
    timer: Option<Task<()>>,
    attempt: Option<Attempt>,
    error: &'static str,
}

impl Form {
    pub fn source_channel(&self) -> &str {
        &self.post.channel
    }
    fn filter(&mut self, me: &str, cx: &Context<Murmur>) {
        let term = search(&self.field.read(cx).value());
        let mut existing = HashSet::new();
        self.results.clear();
        for row in &self.channels {
            if !row.peer.is_empty() {
                existing.insert(&row.peer);
            }
            if forward::allowed(&self.kind, &self.post.channel, &row.target)
                && (term.is_empty()
                    || row.label.to_lowercase().contains(&term)
                    || row.slug.to_lowercase().contains(&term))
            {
                self.results.push(row.clone());
            }
        }
        if self.kind == "O" && !term.is_empty() {
            for person in &self.people {
                if person.id != me && existing.insert(&person.id) {
                    self.results.push(Destination {
                        target: Target::Person(person.id.clone()),
                        kind: "D".into(),
                        label: format!("@{} · New direct message", person.name),
                        peer: person.id.clone(),
                        slug: person.slug.clone(),
                        team: String::new(),
                    });
                }
            }
        }
        self.selected = 0;
    }
    fn choose(&mut self, index: usize, w: &mut Window, cx: &mut Context<Murmur>) {
        if let Some(row) = self.results.get(index) {
            self.choice = Some(row.clone());
            self.error = "";
            self.comment.read(cx).focus_handle(cx).focus(w, cx);
            cx.notify();
        }
    }
    fn problem(&self, app: &Murmur) -> Option<&'static str> {
        if self.link {
            if !app.config.enabled(Feature::Permalinks) {
                return Some("Permalink previews are disabled on this server.");
            }
            if app.config.site_url.is_empty() {
                return Some(
                    "No Site URL configured. Choose Text copy to send the content instead.",
                );
            }
        } else if !self.post.files.is_empty() {
            return Some("Attachments require a permalink.");
        }
        None
    }
    fn delivery(&mut self, me: &str, team: &str, cx: &Context<Murmur>) -> Option<Delivery> {
        let target = self.choice.as_ref()?.target.clone();
        let link = self.link;
        let comment = self.comment.read(cx).value().to_string();
        let pending = self
            .attempt
            .as_ref()
            .filter(|a| a.target == target && a.link == link && a.comment == comment)
            .map_or_else(|| murmur_core::pending_id(me), |a| a.pending.clone());
        self.attempt = Some(Attempt {
            target: target.clone(),
            comment: comment.clone(),
            link,
            pending: pending.clone(),
        });
        self.busy = true;
        self.error = "";
        Some(Delivery {
            target,
            team: team.into(),
            post: self.post.clone(),
            comment,
            permalink: link,
            pending,
        })
    }
}
fn search(text: &str) -> String {
    text.trim().trim_start_matches(['#', '@']).to_lowercase()
}

impl Murmur {
    pub fn forward_button(p: &Post, cx: &Context<Self>) -> Button {
        let post = p.clone();
        Button::new("forward-post")
            .small()
            .label("Forward")
            .on_click(cx.listener(move |v, _, w, cx| v.start_forward(&post, w, cx)))
    }
    fn start_forward(&mut self, p: &Post, w: &mut Window, cx: &mut Context<Self>) {
        let Some(member) = self.browser.members.get(&p.channel) else {
            return;
        };
        let kind = member.kind.clone();
        let field = input("Find a channel or person", w, cx);
        let comment = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(2, 5)
                .placeholder("Add a comment (optional)")
                .submit_on_enter(false)
        });
        self.tools.ticket = self.tools.ticket.wrapping_add(1);
        let ticket = self.tools.ticket;
        cx.subscribe_in(&field, w, move |v, s, event: &InputEvent, w, cx| {
            let Some(f) = v.tools.forward.as_mut().filter(|f| f.ticket == ticket) else {
                return;
            };
            match event {
                InputEvent::Change => {
                    let term = search(&s.read(cx).value());
                    f.timer = None;
                    f.people.clear();
                    f.error = "";
                    f.filter(&v.me, cx);
                    if !term.is_empty() && f.kind == "O" {
                        f.timer = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(170))
                                .await;
                            let _ = this.update(cx, |v, _| {
                                v.request(Command::Forward(ticket, Request::People(term)));
                            });
                        }));
                    }
                }
                InputEvent::PressEnter { .. } => f.choose(f.selected, w, cx),
                _ => {}
            }
            cx.notify();
        })
        .detach();
        field.read(cx).focus_handle(cx).focus(w, cx);
        self.tools.menu.clear();
        self.scroll.invalidate();
        self.tools.forward = Some(Form {
            post: p.clone(),
            kind,
            ticket,
            field,
            comment,
            channels: vec![],
            people: vec![],
            results: vec![],
            selected: 0,
            choice: None,
            link: self.state.forward_link.unwrap_or(true),
            busy: false,
            timer: None,
            attempt: None,
            error: "",
        });
        self.request(Command::Forward(ticket, Request::Channels));
        cx.notify();
    }
    fn close_forward(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tools.forward.as_ref().is_some_and(|f| f.busy) {
            return;
        }
        self.tools.forward = None;
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }
    fn send_forward(&mut self, cx: &mut Context<Self>) {
        if self
            .tools
            .forward
            .as_ref()
            .is_none_or(|f| f.busy || f.problem(self).is_some())
        {
            return;
        }
        if let Some(f) = &mut self.tools.forward
            && let Some(delivery) = f.delivery(&self.me, &self.team, cx)
        {
            f.comment
                .update(cx, |field, cx| field.set_disabled(true, cx));
            let ticket = f.ticket;
            self.request(Command::Forward(
                ticket,
                Request::Deliver(Box::new(delivery)),
            ));
            cx.notify();
        }
    }
    pub fn forward_reply(
        &mut self,
        ticket: u64,
        reply: Reply,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self.tools.forward.as_mut().filter(|f| f.ticket == ticket) else {
            return;
        };
        match reply {
            Reply::Channels(Ok(mut rows)) => {
                for row in &mut rows {
                    if let Some(team) = self.teams.iter().find(|t| t.id == row.team) {
                        row.label = format!("{} · {}", row.label, team.name);
                    }
                }
                f.channels = rows;
                f.filter(&self.me, cx);
            }
            Reply::Channels(Err(msg)) => f.error = msg,
            Reply::People(term, result)
                if term == search(&f.field.read(cx).value()) && f.choice.is_none() =>
            {
                match result {
                    Ok(people) => {
                        f.people = people;
                        f.filter(&self.me, cx);
                    }
                    Err(msg) => f.error = msg,
                }
            }
            Reply::Posted(result) => {
                f.busy = false;
                match result {
                    Ok(p) => {
                        let channel = p.channel.clone();
                        self.close_forward(w, cx);
                        self.merge(&channel, vec![*p]);
                        if !self.browser.members.contains_key(&channel) {
                            self.request(Command::Channels(
                                self.access_revision,
                                self.team.clone(),
                            ));
                        }
                        self.notice = "Message forwarded";
                    }
                    Err(msg) => {
                        f.error = msg;
                        f.comment.update(cx, |s, cx| s.set_disabled(false, cx));
                        f.comment.read(cx).focus_handle(cx).focus(w, cx);
                    }
                }
            }
            Reply::People(..) => {}
        }
        cx.notify();
    }
    pub fn forward_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &mut self.tools.forward else {
            return;
        };
        match e.keystroke.key.as_str() {
            "escape" => self.close_forward(w, cx),
            "enter" | "return" if e.keystroke.modifiers.control => self.send_forward(cx),
            "up" | "down" if f.choice.is_none() && !f.results.is_empty() => {
                let n = f.results.len();
                f.selected = if e.keystroke.key == "up" {
                    (f.selected + n - 1) % n
                } else {
                    (f.selected + 1) % n
                };
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }
}

use gpui_kit::component::Disableable;

fn symbol(kind: &str) -> I {
    match kind {
        "P" => I::LockKeyhole,
        "D" => I::User,
        "G" => I::Users,
        _ => I::Hash,
    }
}
impl Form {
    fn choices(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let start = self.selected / 7 * 7;
        v_flex()
            .gap_1()
            .child(Input::new(&self.field).aria_label("Destination"))
            .when(self.kind != "O", |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Private messages can only be forwarded within this conversation."),
                )
            })
            .when(self.results.is_empty(), |d| {
                d.child(div().py_2().text_sm().child("No matching conversations"))
            })
            .children(
                self.results
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(7)
                    .map(|(index, row)| {
                        let selected = index == self.selected;
                        h_flex()
                            .id(("destination", index))
                            .gap_2()
                            .p_2()
                            .rounded_md()
                            .cursor_pointer()
                            .when(selected, |d| {
                                d.bg(cx.theme().sidebar_accent)
                                    .text_color(cx.theme().primary)
                            })
                            .hover(|d| d.bg(cx.theme().accent))
                            .child(Icon::new(symbol(&row.kind)).small())
                            .child(div().truncate().child(row.label.clone()))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                if let Some(f) = &mut v.tools.forward {
                                    f.choose(index, w, cx);
                                }
                            }))
                    }),
            )
            .when(self.results.len() > 7, |d| {
                let count = self.results.len();
                d.child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().text_sm().child(format!(
                            "{}–{} of {count}",
                            start + 1,
                            (start + 7).min(count)
                        )))
                        .children(
                            [
                                (true, I::ChevronLeft, "Previous"),
                                (false, I::ChevronRight, "Next"),
                            ]
                            .map(|(previous, mark, label)| {
                                icon(label, mark, label).small().on_click(cx.listener(
                                    move |v, _, _, cx| {
                                        if let Some(f) = &mut v.tools.forward {
                                            f.selected = if previous {
                                                start.saturating_sub(7)
                                            } else if start + 7 >= count {
                                                0
                                            } else {
                                                start + 7
                                            };
                                            cx.notify();
                                        }
                                    },
                                ))
                            }),
                        ),
                )
            })
    }
    fn compose(
        &self,
        choice: &Destination,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let error = self.problem(app);
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(symbol(&choice.kind)).small())
                    .child(div().flex_1().truncate().child(choice.label.clone()))
                    .child(
                        Button::new("pick-again")
                            .label("Change")
                            .small()
                            .disabled(self.busy)
                            .on_click(cx.listener(|v, _, w, cx| {
                                if let Some(f) = &mut v.tools.forward {
                                    f.choice = None;
                                    f.error = "";
                                    f.field.read(cx).focus_handle(cx).focus(w, cx);
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(Textarea::new(&self.comment).aria_label("Forwarding comment"))
            .child(
                h_flex()
                    .gap_1()
                    .children(
                        [(true, "Permalink"), (false, "Text copy")].map(|(link, label)| {
                            Button::new(label)
                                .label(label)
                                .small()
                                .disabled(self.busy)
                                .when(self.link == link, ButtonVariants::primary)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if let Some(f) = &mut v.tools.forward {
                                        f.link = link;
                                        f.error = "";
                                        v.state.forward_link = Some(link);
                                        v.persist();
                                        cx.notify();
                                    }
                                }))
                        }),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(if error.is_some() {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(error.unwrap_or(if self.link {
                        "People need access to the original message to see its preview."
                    } else {
                        "Everyone here will receive a separate copy of the message text."
                    })),
            )
            .child(
                h_flex().justify_end().child(
                    Button::new("send-forward")
                        .label(if self.busy { "Sending…" } else { "Forward" })
                        .icon(I::Send)
                        .primary()
                        .disabled(self.busy || error.is_some())
                        .tooltip("Forward (Ctrl+Enter)")
                        .on_click(cx.listener(|v, _, _, cx| v.send_forward(cx))),
                ),
            )
    }
    pub fn render(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let author = app
            .contacts
            .people
            .get(&self.post.author)
            .map_or_else(|| "Message".into(), Profile::display);
        v_flex()
            .size_full()
            .items_center()
            .p_3()
            .when(!compact, Styled::justify_center)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(560.))
                    .max_h_full()
                    .id("forward-message")
                    .overflow_y_scroll()
                    .gap_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .p_4()
                    .bg(cx.theme().muted)
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_lg()
                                    .child("Forward message"),
                            )
                            .child(
                                icon("close-forward", I::X, "Cancel")
                                    .disabled(self.busy)
                                    .on_click(cx.listener(|v, _, w, cx| v.close_forward(w, cx))),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .border_l_2()
                            .border_color(cx.theme().primary)
                            .px_3()
                            .child(div().text_sm().text_color(cx.theme().primary).child(author))
                            .child(div().text_sm().child(excerpt(
                                &self.post.body,
                                !self.post.files.is_empty(),
                                155,
                            ))),
                    )
                    .when(!self.error.is_empty(), |d| {
                        d.child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().danger)
                                .child(self.error),
                        )
                    })
                    .map(|d| {
                        if let Some(chosen) = &self.choice {
                            d.child(self.compose(chosen, app, cx))
                        } else {
                            d.child(self.choices(cx))
                        }
                    }),
            )
    }
}

impl Murmur {
    pub fn embed_card(
        &self,
        key: &str,
        embed: &Embed,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = embed.id.clone();
        let name = self
            .contacts
            .people
            .get(&embed.author)
            .map_or_else(|| "Message".into(), Profile::display);
        let label = if embed.channel.is_empty() {
            name
        } else {
            format!("{name}  ·  {}", embed.channel)
        };
        let body = excerpt(&embed.message, !embed.files.is_empty(), 500);
        let element = SharedString::from(format!("permalink-{key}-{id}"));
        let text = SharedString::from(format!("excerpt-{key}-{id}"));
        v_flex()
            .min_w_0()
            .my_1()
            .p_3()
            .gap_1()
            .rounded_md()
            .border_l_2()
            .border_color(cx.theme().primary)
            .bg(cx.theme().sidebar_accent.opacity(0.52))
            .child(
                h_flex()
                    .id(element)
                    .cursor_pointer()
                    .gap_2()
                    .text_sm()
                    .text_color(cx.theme().primary)
                    .child(Icon::new(I::ExternalLink).small())
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.locate(&id, cx))),
            )
            .child(self.markdown(text, &body, cx))
            .children(
                embed
                    .files
                    .iter()
                    .map(|file| self.attachment(file, &embed.id, cx)),
            )
    }
    pub fn attribution(&self, post: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let Some(original) = &post.original else {
            return div().into_any_element();
        };
        let author = self
            .contacts
            .people
            .get(&original.author)
            .map(Profile::display);
        let id = original.id.clone();
        let label = author.map_or_else(
            || "Forwarded".into(),
            |name| format!("Forwarded from {name}"),
        );
        h_flex()
            .gap_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(I::Forward).xsmall())
            .child(label)
            .when(!id.is_empty(), |d| {
                d.child(
                    icon(
                        SharedString::from(format!("original-{}", post.id)),
                        I::ExternalLink,
                        "Show original",
                    )
                    .xsmall()
                    .on_click(cx.listener(move |v, _, _, cx| v.locate(&id, cx))),
                )
            })
            .into_any_element()
    }
}
