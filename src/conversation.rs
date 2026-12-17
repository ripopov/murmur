use super::{Murmur, Post, input};
use gpui_kit::{
    Entity, SharedString,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        text::TextView,
        v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::{Action, Collection, Command};
use std::collections::HashSet;

#[derive(Default)]
pub struct Tools {
    pub menu: String,
    pub saved: HashSet<String>,
    pub query: Option<Collection>,
    pub results: Vec<Post>,
    pub edit: Option<(Post, Entity<InputState>)>,
    pub deleting: String,
}

impl Murmur {
    pub fn collect(&mut self, query: Collection) {
        self.tools.results.clear();
        self.tools.query = Some(query.clone());
        self.request(Command::Collection(query));
    }
    pub fn search(&mut self, cx: &mut Context<Self>) {
        let terms = self.search.read(cx).value().trim().to_owned();
        if !terms.is_empty() {
            self.collect(Collection::Search(self.team.clone(), terms));
            cx.notify();
        }
    }
    pub fn body(p: &Post) -> impl IntoElement + use<> {
        let id = SharedString::from(format!("body-{}", p.key()));
        TextView::markdown(id, p.body.clone())
            .selectable(true)
            .on_link_click(|url, _, _, cx| {
                if url.starts_with("https://") || url.starts_with("http://") {
                    cx.open_url(url);
                }
            })
    }
    fn act(p: &Post, label: &'static str, action: Action, cx: &Context<Self>) -> Button {
        let post = p.clone();
        Button::new(SharedString::from(format!("{}-{label}", p.id)))
            .small()
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tools.menu.clear();
                this.tools.deleting.clear();
                this.request(Command::Action(post.clone(), action.clone()));
                cx.notify();
            }))
    }
    pub fn options(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let post = p.clone();
        let root = if p.root.is_empty() {
            p.id.clone()
        } else {
            p.root.clone()
        };
        let saved = self.tools.saved.contains(&p.id);
        let mut buttons = h_flex()
            .flex_wrap()
            .gap_1()
            .child(Self::act(
                p,
                if p.pinned { "Unpin" } else { "Pin" },
                Action::Pin(!p.pinned),
                cx,
            ))
            .child(Self::act(
                p,
                if saved { "Unsave" } else { "Save" },
                Action::Save(!saved),
                cx,
            ))
            .child(
                Button::new("thread")
                    .small()
                    .label("Thread")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.collect(Collection::Thread(root.clone()));
                        cx.notify();
                    })),
            )
            .child(
                Button::new("quote")
                    .small()
                    .label("Quote")
                    .on_click(cx.listener(move |this, _, w, cx| {
                        let quote = post
                            .body
                            .lines()
                            .map(|line| format!("> {line}"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        let draft = this.composer.read(cx).value();
                        this.composer.update(cx, |v, cx| {
                            v.set_value(format!("{quote}\n\n{draft}"), w, cx);
                        });
                        this.tools.menu.clear();
                        cx.notify();
                    })),
            );
        for (emoji, label, undo) in [
            ("+1", "👍", "− 👍"),
            ("heart", "❤️", "− ❤️"),
            ("smile", "😄", "− 😄"),
        ] {
            let add = !p.reactions.iter().any(|(e, u)| e == emoji && u == &self.me);
            buttons = buttons.child(Self::act(
                p,
                if add { label } else { undo },
                Action::React(emoji.into(), add),
                cx,
            ));
        }
        if p.author == self.me {
            let post = p.clone();
            let id = p.id.clone();
            buttons = buttons.child(Button::new("edit").small().label("Edit").on_click(
                cx.listener(move |this, _, w, cx| {
                    let editor = input("Edit message", w, cx);
                    editor.update(cx, |v, cx| v.set_value(post.body.clone(), w, cx));
                    this.tools.edit = Some((post.clone(), editor));
                    this.tools.menu.clear();
                    cx.notify();
                }),
            ));
            buttons =
                if self.tools.deleting == p.id {
                    buttons.child(Self::act(p, "Confirm delete", Action::Delete, cx))
                } else {
                    buttons.child(Button::new("delete").small().label("Delete").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.tools.deleting.clone_from(&id);
                            cx.notify();
                        }),
                    ))
                };
        }
        buttons
    }
    pub fn editor(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut row = h_flex().gap_1();
        if let Some((_, editor)) = &self.tools.edit {
            row = row
                .child(Input::new(editor))
                .child(
                    Button::new("apply")
                        .primary()
                        .label("Update")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some((post, editor)) = &this.tools.edit {
                                let text = editor.read(cx).value().to_string();
                                if !text.trim().is_empty() {
                                    this.request(Command::Action(post.clone(), Action::Edit(text)));
                                }
                            }
                        })),
                )
                .child(Button::new("discard").label("Cancel").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.tools.edit = None;
                        cx.notify();
                    },
                )));
        }
        row
    }
    pub fn toolbar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .child(Input::new(&self.search))
            .child(
                Button::new("search")
                    .small()
                    .label("Find")
                    .on_click(cx.listener(|this, _, _, cx| this.search(cx))),
            )
            .child(
                Button::new("saved")
                    .small()
                    .label("Saved")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.collect(Collection::Saved);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("pins")
                    .small()
                    .label("Pins")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.collect(Collection::Pinned(this.channel.clone()));
                        cx.notify();
                    })),
            )
    }
    pub fn results(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let title = match self.tools.query {
            Some(Collection::Pinned(_)) => "Pinned",
            Some(Collection::Saved) => "Saved",
            Some(Collection::Thread(_)) => "Thread",
            _ => "Search results",
        };
        v_flex()
            .flex_1()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .child(format!("{title} · {}", self.tools.results.len()))
                    .child(Button::new("close").label("Back").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.tools.query = None;
                            cx.notify();
                        },
                    ))),
            )
            .child(
                v_flex()
                    .id("results")
                    .overflow_y_scroll()
                    .flex_1()
                    .gap_2()
                    .children(self.tools.results.iter().enumerate().map(|(i, p)| {
                        let post = p.clone();
                        let channel = self
                            .channels
                            .iter()
                            .find(|r| r.id == p.channel)
                            .map_or("Channel", |r| r.name.as_str());
                        let author = self.names.get(&p.author).map_or("…", String::as_str);
                        v_flex()
                            .rounded_md()
                            .bg(cx.theme().muted)
                            .p_3()
                            .gap_2()
                            .child(div().text_sm().child(format!("{channel}   ·   {author}")))
                            .child(Self::body(p))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(
                                        Button::new(("open", i))
                                            .small()
                                            .label("Open channel")
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.save(cx);
                                                this.channel(post.channel.clone(), w, cx);
                                                this.timeline.merge(post.clone());
                                                cx.notify();
                                            })),
                                    )
                                    .when(
                                        matches!(self.tools.query, Some(Collection::Saved)),
                                        |d| {
                                            d.child(Self::act(p, "Unsave", Action::Save(false), cx))
                                        },
                                    ),
                            )
                    })),
            )
    }
    pub fn load_older(cx: &Context<Self>) -> impl IntoElement + use<> {
        Button::new("older")
            .ghost()
            .small()
            .label("Load earlier messages")
            .on_click(cx.listener(|this, _, _, _| {
                if let Some(post) = this.timeline.rows.iter().find(|p| !p.id.is_empty()) {
                    this.scroll.pause();
                    this.request(Command::Before(this.channel.clone(), post.id.clone()));
                }
            }))
    }
    pub fn toggle_menu(&mut self, id: &str) {
        self.scroll.invalidate();
        self.tools.deleting.clear();
        if self.tools.menu == id {
            self.tools.menu.clear();
        } else {
            id.clone_into(&mut self.tools.menu);
        }
    }
}
