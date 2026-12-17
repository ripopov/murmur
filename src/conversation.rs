use super::{Murmur, Post};
use gpui_kit::{
    SharedString,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::{Action, Collection, Command};
use std::collections::HashSet;

#[derive(Default)]
pub struct Tools {
    pub menu: String,
    pub forward: Option<crate::forward::Form>,
    pub link: Option<u64>,
    pub selection: Option<(String, String)>,
    pub drag: String,
    pub saved: HashSet<String>,
    pub query: Option<Collection>,
    pub results: Vec<Post>,
    pub edit: Option<crate::edit::Editor>,
    pub ticket: u64,
    pub deleting: String,
}

impl Murmur {
    pub fn collect(&mut self, query: Collection) {
        self.inbox.open = false;
        self.picker = None;
        self.tools.results.clear();
        self.tools.query = Some(query.clone());
        self.request(Command::Collection(query));
    }
    pub fn body(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = SharedString::from(format!("body-{}", p.key()));
        self.markdown(id, p.display_body(), cx)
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
    fn mark_unread(p: &Post, cx: &Context<Self>) -> Button {
        let unread = p.clone();
        Button::new("mark-unread")
            .small()
            .label("Mark unread")
            .on_click(cx.listener(move |v, _, _, cx| {
                v.tools.menu.clear();
                let command = v.scroll.reading.mark_unread(&unread);
                v.request(command);
                v.scroll.invalidate();
                cx.notify();
            }))
    }
    fn copy_tools(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::assets::IconName as I;
        let body = (!p.body.is_empty()).then(|| p.body.clone());
        let url = self.teams.iter().find(|t| t.id == self.team).and_then(|t| {
            murmur_core::forward::permalink(&self.config.site_url, &t.slug, &p.id)
                .or_else(|| p.permalink(&self.host, &t.slug))
        });
        h_flex().gap_1().children(
            [
                ("Copy text", I::Copy, body),
                ("Copy link", I::Link, p.redirect(&self.host)),
                ("Copy team permalink", I::Link2, url),
            ]
            .into_iter()
            .filter_map(|(label, mark, text)| {
                let value = text?;
                Some(
                    crate::theme::icon(label, mark, label)
                        .small()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                value.clone(),
                            ));
                            v.tools.menu.clear();
                            v.scroll.invalidate();
                            cx.notify();
                        })),
                )
            }),
        )
    }
    fn quick(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut buttons = h_flex().gap_1();
        for (i, key) in self.state.reactions.top().take(3).enumerate() {
            let item = p.clone();
            let name = key.to_owned();
            let selected = p.reactions.iter().any(|(s, u)| *u == self.me && s == key);
            buttons = buttons.child(
                Button::new(("quick-emoji", i))
                    .small()
                    .child(self.glyph(key, 18.))
                    .tooltip(format!(":{name}:"))
                    .when(selected, ButtonVariants::primary)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.react(&item, &name);
                        cx.notify();
                    })),
            );
        }
        let target = p.id.clone();
        buttons = buttons.child(
            crate::theme::icon(
                "more-emoji",
                gpui_kit::assets::IconName::FaceGrinning,
                "More reactions",
            )
            .small()
            .on_click(cx.listener(move |v, _, w, cx| v.open_picker(Some(target.clone()), w, cx))),
        );
        buttons
    }
    pub fn options(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let root = if p.root.is_empty() {
            p.id.clone()
        } else {
            p.root.clone()
        };
        let saved = self.tools.saved.contains(&p.id);
        let mut buttons = h_flex()
            .flex_wrap()
            .gap_1()
            .child(Self::mark_unread(p, cx))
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
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.open_thread(root.clone(), w, cx);
                        cx.notify();
                    })),
            )
            .when(p.ordinary(), |d| {
                d.child(Self::quote_button(p, None, cx))
                    .child(Self::forward_button(p, cx))
            });
        buttons = buttons
            .child(self.copy_tools(p, cx))
            .child(self.quick(p, cx));
        if p.author == self.me && p.ordinary() {
            let post = p.clone();
            let id = p.id.clone();
            buttons = buttons.child(
                Button::new("edit")
                    .small()
                    .label("Edit")
                    .on_click(cx.listener(move |v, _, w, cx| v.edit_post(&post, w, cx))),
            );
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
                        let author = self.contacts.people.username(&p.author);
                        v_flex()
                            .rounded_md()
                            .bg(cx.theme().muted)
                            .p_3()
                            .gap_2()
                            .child(div().text_sm().child(format!("{channel}   ·   {author}")))
                            .child(self.body(p, cx))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(
                                        Button::new(("open", i))
                                            .small()
                                            .label("Show in context")
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.save(cx);
                                                this.reveal(&post, w, cx);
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
                    this.load_history(murmur_core::Direction::Before(post.id.clone()));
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
