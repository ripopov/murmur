//! The active thread and followed list can have different cursors. In
//! particular, filtering the latter must not discard the former's membership.
use crate::{Murmur, theme::icon, timestamp};
use gpui_kit::{
    FontWeight, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{Command, Event, Membership, Post, Profile, Thread, ThreadAction, Threads};

#[derive(Default, Clone, Copy)]
enum Origin {
    #[default]
    Channel,
    Threads,
}
#[derive(Default)]
pub struct Inbox {
    pub collapsed: bool,
    pub open: bool,
    pub queue: Threads,
    pub active: Option<Thread>,
    unread_filter: bool,
    origin: Origin,
}
impl Inbox {
    pub fn reset(&mut self) {
        *self = Self {
            collapsed: self.collapsed,
            ..Self::default()
        };
    }
}

impl Murmur {
    pub fn member(&self) -> Option<&Membership> {
        if self.reply.is_empty() {
            self.browser.members.get(&self.channel)
        } else {
            self.inbox.active.as_ref().map(|t| &t.state)
        }
    }
    fn threads_request(&self, action: ThreadAction) {
        if self.inbox.collapsed && !self.team.is_empty() {
            self.request(Command::Threads(self.team.clone(), action));
        }
    }
    pub fn refresh_threads(&self) {
        self.threads_request(ThreadAction::List {
            before: String::new(),
            unread: self.inbox.unread_filter,
        });
    }
    pub fn inspect_thread(&self) {
        if !self.reply.is_empty() {
            self.threads_request(ThreadAction::Inspect(self.reply.clone()));
        }
    }
    pub fn update_parent(&self, p: &Post) {
        if !p.root.is_empty()
            && !p.id.is_empty()
            && (self.reply == p.root
                || (self.reply.is_empty() && self.timeline.rows.iter().any(|r| r.id == p.root)))
        {
            self.request(Command::Parent(p.root.clone()));
        }
    }
    pub fn route_post(&mut self, p: Post) {
        self.update_parent(&p);
        if p.root == self.reply || self.reply.is_empty() && !self.inbox.collapsed {
            self.timeline.merge(p);
        } else if p.id == self.reply && !p.id.is_empty() {
            self.timeline.parent = Some(p);
        }
    }
    pub fn thread_event(&mut self, event: Event) {
        match event {
            Event::Threads(team, rows)
                if team == self.team && rows.only_unread == self.inbox.unread_filter =>
            {
                self.load_profiles(
                    rows.rows.iter().flat_map(|t| {
                        std::iter::once(t.root.author.clone())
                            .chain(t.participants.iter().take(3).cloned())
                    }),
                    false,
                );
                self.inbox.queue.merge(rows);
            }
            Event::ThreadState(team, id, row) if team == self.team && id == self.reply => {
                let old = std::mem::replace(&mut self.inbox.active, row.map(|t| *t));
                if let Some(t) = &self.inbox.active {
                    if old.is_some_and(|p| t.state.last_viewed < p.state.last_viewed) {
                        let visible = self.scroll.edges();
                        self.scroll.reading.remote(
                            t.state.last_viewed,
                            &self.timeline.rows,
                            &visible,
                        );
                    }
                    self.scroll.reading.enter(&self.timeline.rows, &t.state);
                    self.scroll.invalidate();
                }
            }
            Event::ThreadsChanged(team) if team.is_empty() || team == self.team => {
                self.refresh_threads();
                self.inspect_thread();
            }
            Event::Followed(team, root, on) if team == self.team => {
                if root == self.reply {
                    self.notice = if on {
                        "Following thread"
                    } else {
                        "No longer following"
                    };
                    self.inspect_thread();
                }
                self.refresh_threads();
            }
            Event::Parent(p)
                if p.channel == self.channel && !self.reply.is_empty() && p.id == self.reply =>
            {
                self.timeline.parent = Some(p);
            }
            Event::Parent(p)
                if p.channel == self.channel
                    && self.reply.is_empty()
                    && self.timeline.rows.iter().any(|r| r.id == p.id) =>
            {
                self.timeline.merge(p);
                self.scroll.invalidate();
            }
            _ => {}
        }
    }
    pub fn resume_draft(
        &mut self,
        channel: String,
        thread: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inbox.origin = Origin::Channel;
        self.open_conversation(channel, thread, w, cx);
        self.navigation = false;
    }
    pub fn open_thread(&mut self, root: String, w: &mut Window, cx: &mut Context<Self>) {
        self.tools.menu.clear();
        if self.reply == root {
            gpui_kit::Focusable::focus_handle(self.composer.read(cx), cx).focus(w, cx);
        } else {
            self.inbox.origin = Origin::Channel;
            let place = self.thread_place(&self.channel, root);
            if !self.tab_view.wants_tab() && self.state.tabs.dock().is_some_and(|p| p.same(&place))
            {
                self.dismiss_pane(&place, w, cx);
            } else {
                self.show_thread(&place, w, cx);
            }
        }
    }
    pub fn leave_thread(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let list = matches!(self.inbox.origin, Origin::Threads);
        self.channel(self.channel.clone(), w, cx);
        if list {
            self.show_threads();
        }
    }
    pub fn show_threads(&mut self) {
        self.drafts.close();
        self.inbox.open = true;
        self.navigation = false;
        self.contacts.close();
        self.tools.feed.close();
        self.tools.menu.clear();
        self.refresh_threads();
    }
    pub fn threads_button(&self, cx: &Context<Self>) -> Button {
        let unread = self.inbox.queue.unread;
        crate::theme::Navigation::Sidebar
            .icon(
                cx,
                "following",
                I::MessagesSquare,
                "Followed threads (Ctrl+Shift+T)",
            )
            .small()
            .label(match unread {
                0 => "Threads".into(),
                10.. => "Threads 9+".into(),
                _ => format!("Threads {unread}"),
            })
            .when(self.inbox.open || unread > 0, ButtonVariants::primary)
            .on_click(cx.listener(|v, e, _, cx| {
                v.tab_click(e);
                v.show_threads();
                cx.notify();
            }))
    }
    pub fn reply_action(button: Button, id: String, cx: &Context<Self>) -> Button {
        let middle = id.clone();
        button
            .tooltip("Reply in thread · Ctrl-click or middle-click to open in a new tab")
            .on_mouse_down(
                gpui_kit::MouseButton::Middle,
                cx.listener(move |v, _, w, cx| {
                    v.append_tab();
                    v.open_thread(middle.clone(), w, cx);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |v, e, w, cx| {
                v.tab_click(e);
                v.open_thread(id.clone(), w, cx);
                cx.notify();
            }))
    }
    pub fn reply_link(&self, p: &Post, i: usize, cx: &Context<Self>) -> Button {
        let id = p.id.clone();
        let unread = self.inbox.queue.find(&id).map_or(0, |t| t.state.unread);
        let mut label = if p.replies == 1 {
            "1 reply".to_owned()
        } else {
            format!("{} replies", p.replies)
        };
        if unread > 0 {
            label = format!("{label} · {unread} new");
        }
        Self::reply_action(
            Button::new(("replies", i))
                .small()
                .ghost()
                .icon(I::MessageCircle)
                .label(label)
                .when(unread > 0, ButtonVariants::primary),
            id,
            cx,
        )
    }
    fn follow_button(&self, cx: &Context<Self>) -> Button {
        let followed = self.inbox.active.is_some();
        Button::new("follow")
            .small()
            .ghost()
            .icon(if followed { I::BellOff } else { I::Bell })
            .tooltip(if followed {
                "Unfollow this thread"
            } else {
                "Follow this thread"
            })
            .when(
                !self.panes.scoped || (self.frame.standard && self.frame.pane >= 420.),
                |b| b.label(if followed { "Unfollow" } else { "Follow" }),
            )
            .on_click(self.listen(cx, move |v, _, _, _| {
                v.threads_request(ThreadAction::Follow(v.reply.clone(), !followed));
            }))
    }
    fn reply_count(parent: Option<&Post>) -> String {
        parent.map_or_else(String::new, |p| {
            if p.replies == 1 {
                "1 reply".into()
            } else {
                format!("{} replies", p.replies)
            }
        })
    }
    fn parent_button(&self, cx: &Context<Self>) -> Button {
        let place = self.thread_place(&self.channel, self.reply.clone());
        let target = place.clone();
        icon(
            "parent",
            I::ExternalLink,
            "Show in channel · Middle-click for a tab",
        )
        .small()
        .on_mouse_down(
            gpui_kit::MouseButton::Middle,
            cx.listener(move |_, _, _, cx| {
                cx.emit(crate::AccountEvent::Parent(target.clone(), true));
            }),
        )
        .on_click(cx.listener(move |_, e: &gpui_kit::ClickEvent, _, cx| {
            cx.emit(crate::AccountEvent::Parent(
                place.clone(),
                e.modifiers().control,
            ));
        }))
    }

    fn thread_identity(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let user = self
            .contacts
            .people
            .get(&self.me)
            .map_or_else(String::new, |p| format!("@{}", p.username));
        let place = self.thread_place(&self.channel, self.reply.clone());
        let link = murmur_core::forward::permalink(&self.host, "_redirect", &place.root);
        h_flex()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .gap_2()
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(place.title),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(format!("{user} · {}", self.host)),
            )
            .when_some(link, |d, url| {
                d.child(
                    icon("copy-root", I::Link, "Copy thread link")
                        .xsmall()
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(url.clone()));
                        }),
                )
            })
    }

    fn thread_title(&self, count: String, cx: &Context<Self>) -> impl IntoElement + use<> {
        let standard = self.frame.standard;
        h_flex()
            .gap_2()
            .when(standard, |d| {
                d.h(px(54.))
                    .px_4()
                    .border_b_1()
                    .border_color(cx.theme().border)
            })
            .when(!standard, |d| d.child(self.thread_exit(cx)))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Thread"))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .map(|d| {
                        if standard {
                            d.border_l_1()
                                .border_color(cx.theme().border)
                                .pl_2()
                                .child(self.channel_name())
                        } else {
                            d.child(count)
                        }
                    }),
            )
            .when(standard && self.inbox.collapsed, |d| {
                d.child(self.follow_button(cx))
            })
            .child(self.surface_controls(cx))
            .when(!standard && self.inbox.collapsed, |d| {
                d.child(self.follow_button(cx))
            })
            .when(standard, |d| d.child(self.thread_exit(cx)))
    }
    pub fn thread_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let parent = self.timeline.parent.clone();
        let count = Self::reply_count(parent.as_ref());
        v_flex()
            .flex_shrink_0()
            .gap_1()
            .when(!self.frame.standard, |d| {
                d.px_3().py_2().rounded_lg().bg(cx.theme().muted)
            })
            .child(self.thread_title(count, cx))
            .when(self.in_window(), |d| d.child(self.thread_identity(cx)))
            .when_some(parent, |d, p| {
                let name = self
                    .contacts
                    .people
                    .get(&p.author)
                    .map_or_else(|| "…".into(), Profile::display);
                d.child(
                    h_flex()
                        .gap_2()
                        .when(self.frame.standard, |d| d.mx_5().my_2())
                        .child(self.avatar(
                            &p.author,
                            if self.frame.standard { 32. } else { 28. },
                            cx,
                        ))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_sm()
                                                .child(name),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(timestamp(p.time)),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .id("parent-body")
                                        .max_h(px(100.))
                                        .overflow_y_scroll()
                                        .when_some(p.quote.as_deref(), |d, q| {
                                            d.child(self.quote_card(q, p.key(), false, cx))
                                        })
                                        .child(self.body(&p, cx))
                                        .children(self.attachment_rows(&p.files, &p.id, cx)),
                                ),
                        )
                        .child(self.parent_button(cx)),
                )
            })
    }
}
impl Murmur {
    fn threads_title(compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .child(
                icon("exit-threads", I::ArrowLeft, "Back to conversations").on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.inbox.open = false;
                        v.navigation = compact;
                        cx.notify();
                    },
                )),
            )
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::BOLD)
                    .text_xl()
                    .child("Threads"),
            )
            .child(
                icon("refresh-threads", I::RefreshCw, "Refresh")
                    .on_click(cx.listener(|v, _, _, _| v.refresh_threads())),
            )
    }
    pub fn threads_view(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let unread = self.inbox.unread_filter;
        let q = &self.inbox.queue;
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_3()
            .p_4()
            .child(Self::threads_title(compact, cx))
            .child(
                h_flex()
                    .gap_2()
                    .children(
                        [
                            (false, "Following".into()),
                            (true, format!("Unread  {}", q.unread)),
                        ]
                        .into_iter()
                        .map(|(filter, name)| {
                            Button::new(if filter {
                                "unread-threads"
                            } else {
                                "all-threads"
                            })
                            .small()
                            .ghost()
                            .label(name)
                            .when(unread == filter, ButtonVariants::primary)
                            .on_click(cx.listener(
                                move |v, _, _, cx| {
                                    v.inbox.unread_filter = filter;
                                    v.refresh_threads();
                                    cx.notify();
                                },
                            ))
                        }),
                    )
                    .child(div().flex_1())
                    .when(q.unread > 0, |d| {
                        d.child(
                            icon("read-threads", I::CheckCheck, "Mark all threads read")
                                .when(!compact, |b| b.label("Mark all read"))
                                .on_click(cx.listener(|v, _, _, _| {
                                    v.threads_request(ThreadAction::ReadAll);
                                })),
                        )
                    }),
            )
            .child(
                v_flex()
                    .id("thread-list")
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .overflow_y_scroll()
                    .when(q.rows.is_empty(), |d| {
                        d.child(div().py_6().text_color(cx.theme().muted_foreground).child(
                            if unread {
                                "All caught up"
                            } else {
                                "Follow a thread to see new replies here."
                            },
                        ))
                    })
                    .children(
                        q.rows
                            .iter()
                            .enumerate()
                            .map(|(i, r)| self.thread_card(i, r, cx)),
                    )
                    .when_some(q.next(), |d, a| {
                        d.child(
                            Button::new("more-threads").label("Load more").on_click(
                                cx.listener(move |v, _, _, _| v.threads_request(a.clone())),
                            ),
                        )
                    }),
            )
    }
    fn thread_card(&self, i: usize, t: &Thread, cx: &Context<Self>) -> impl IntoElement + use<> {
        let channel = t.root.channel.clone();
        let root = t.root.id.clone();
        let middle = (channel.clone(), root.clone());
        let name = self
            .contacts
            .people
            .get(&t.root.author)
            .map_or_else(|| "…".into(), Profile::display);
        let conversation = self
            .channels
            .iter()
            .find(|r| r.id == channel)
            .map_or_else(String::new, |r| r.name.clone());
        let replies = if t.replies == 1 {
            "1 reply".into()
        } else {
            format!("{} replies", t.replies)
        };
        v_flex()
            .id(("thread-card", i))
            .rounded_lg()
            .flex_shrink_0()
            .p_3()
            .gap_2()
            .border_1()
            .bg(cx.theme().muted)
            .border_color(if t.state.attention() {
                cx.theme().primary
            } else {
                cx.theme().border
            })
            .cursor_pointer()
            .hover(|d| d.bg(cx.theme().accent))
            .child(
                h_flex()
                    .gap_2()
                    .child(self.avatar(&t.root.author, 30., cx))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(conversation),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(timestamp(t.state.last_post)),
                    ),
            )
            .child(div().truncate().child(t.root.body.clone()))
            .child(
                h_flex()
                    .gap_2()
                    .text_sm()
                    .children(
                        t.participants
                            .iter()
                            .take(3)
                            .map(|id| self.avatar(id, 20., cx)),
                    )
                    .child(replies)
                    .when(t.state.unread > 0, |d| {
                        d.child(
                            div()
                                .text_color(cx.theme().primary)
                                .child(format!("{} new", t.state.unread)),
                        )
                    })
                    .when(t.state.mentions > 0, |d| {
                        d.child(
                            div()
                                .text_color(cx.theme().primary)
                                .child(format!("@ {}", t.state.mentions)),
                        )
                    }),
            )
            .on_mouse_down(
                gpui_kit::MouseButton::Middle,
                cx.listener(move |v, _, w, cx| {
                    v.append_tab();
                    v.resume_draft(middle.0.clone(), middle.1.clone(), w, cx);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |v, e, w, cx| {
                v.tab_click(e);
                v.show_thread(&v.thread_place(&channel, root.clone()), w, cx);
                v.inbox.origin = Origin::Threads;
                v.navigation = false;
                cx.notify();
            }))
    }
}
