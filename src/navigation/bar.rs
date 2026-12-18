use crate::{Murmur, theme::icon};
use gpui_kit::{
    AppContext, MouseButton, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable, h_flex,
        menu::{PopupMenu, PopupMenuItem},
        tab::{Tab, TabBar},
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Collection,
    navigation::{Action, Page, Place},
};

struct Drag {
    owner: gpui_kit::EntityId,
    index: usize,
    title: String,
}
struct Preview(String);
impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(cx.theme().accent)
            .text_color(cx.theme().accent_foreground)
            .max_w(px(200.))
            .truncate()
            .text_sm()
            .rounded_md()
            .p_2()
            .child(self.0.clone())
    }
}

fn label(p: &Place) -> (I, String) {
    match &p.page {
        Page::Chat if p.root.is_empty() => (I::Hash, p.title.clone()),
        Page::Threads => (I::MessagesSquare, "Threads".into()),
        Page::Drafts => (I::FilePenLine, "Drafts".into()),
        Page::Scheduled => (I::Clock, "Scheduled".into()),
        Page::Results(Collection::Search(_, term)) => (I::Search, term.clone()),
        Page::Results(Collection::Files(_, term, _)) => (I::FolderOpen, term.clone()),
        Page::Results(Collection::Saved) => (I::Bookmark, "Saved".into()),
        Page::Results(Collection::Mentions(_)) => (I::AtSign, "Mentions".into()),
        Page::Results(Collection::Pinned(_)) => (I::Pin, format!("Pins · {}", p.title)),
        Page::Chat | Page::Results(Collection::Thread(_)) => {
            (I::MessageCircle, format!("Thread · {}", p.title))
        }
    }
}

impl Murmur {
    pub fn tab_picker(cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .px_2()
            .py_1()
            .gap_2()
            .rounded_md()
            .bg(cx.theme().accent)
            .text_color(cx.theme().accent_foreground)
            .text_sm()
            .child(Icon::new(I::SquarePlus).small())
            .child(div().flex_1().child("Open in a new tab"))
            .child(
                icon("cancel-new-tab", I::X, "Cancel new tab (Esc)")
                    .xsmall()
                    .on_click(cx.listener(|v, _, w, cx| v.cancel_picker(w, cx))),
            )
    }

    pub fn tab_tools(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let icon = |id, glyph, label| {
            if self.frame.standard && !self.state.tabs.visible() {
                crate::theme::Navigation::Header.icon(cx, id, glyph, label)
            } else {
                icon(id, glyph, label)
            }
        };
        let active = self.state.tabs.active();
        let pinned = self
            .state
            .tabs
            .items()
            .get(active)
            .is_some_and(|t| t.pinned);
        h_flex()
            .gap_1()
            .child(
                icon("history-back", I::ArrowLeft, "Go back (Alt+Left)")
                    .xsmall()
                    .disabled(!self.state.tabs.can_step(false))
                    .on_click(cx.listener(|v, _, w, cx| v.tab_action(Action::Back, w, cx))),
            )
            .child(
                icon("history-forward", I::ArrowRight, "Go forward (Alt+Right)")
                    .xsmall()
                    .disabled(!self.state.tabs.can_step(true))
                    .on_click(cx.listener(|v, _, w, cx| v.tab_action(Action::Forward, w, cx))),
            )
            .when(
                !self.state.tabs.visible() && !self.state.tabs.overlay(),
                |d| {
                    d.child(
                        icon(
                            "pin-tab",
                            if pinned { I::PinOff } else { I::Pin },
                            if pinned {
                                "Unpin tab (Ctrl+Alt+P)"
                            } else {
                                "Keep this tab open (Ctrl+Alt+P)"
                            },
                        )
                        .xsmall()
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.tab_action(Action::Pin(active), w, cx);
                        })),
                    )
                },
            )
            .child(
                icon("new-tab", I::SquarePlus, "Open a new tab (Ctrl+T)")
                    .xsmall()
                    .on_click(cx.listener(|v, _, w, cx| v.pick_tab(w, cx))),
            )
    }

    fn destination_tab(
        &self,
        index: usize,
        item: &murmur_core::navigation::Tab,
        cx: &Context<Self>,
    ) -> Tab {
        let (glyph, title) = label(&item.place);
        let drag = Drag {
            owner: cx.entity_id(),
            index,
            title: title.clone(),
        };
        let pin = item.pinned;
        let glyph = if pin { I::Pin } else { glyph };
        let alert = item.place.page == Page::Chat
            && if item.place.root.is_empty() {
                self.browser
                    .members
                    .get(&item.place.channel)
                    .is_some_and(murmur_core::Membership::attention)
            } else {
                self.inbox
                    .queue
                    .find(&item.place.root)
                    .is_some_and(|thread| thread.state.attention())
            };
        let title = if alert { format!("* {title}") } else { title };
        Tab::new()
            .aria_label(if pin {
                format!("{title}, pinned")
            } else {
                title.clone()
            })
            .label(title)
            .prefix(
                Icon::new(glyph)
                    .small()
                    .when(alert, |d| d.text_color(cx.theme().primary)),
            )
            .suffix(
                icon(
                    ("close-tab", index),
                    if pin { I::PinOff } else { I::X },
                    if pin {
                        "Unpin tab"
                    } else {
                        "Close tab (Ctrl+W)"
                    },
                )
                .xsmall()
                .on_click(cx.listener(move |v, _, w, cx| {
                    cx.stop_propagation();
                    v.tab_action(
                        if pin {
                            Action::Pin(index)
                        } else {
                            Action::Close(index)
                        },
                        w,
                        cx,
                    );
                })),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |v, _, w, cx| {
                    cx.stop_propagation();
                    v.tab_action(Action::Close(index), w, cx);
                }),
            )
            .on_drag(drag, |s, _, _, cx| cx.new(|_| Preview(s.title.clone())))
            .drag_over::<Drag>(|d, _, _, cx| d.bg(cx.theme().accent))
            .on_drop(cx.listener(move |v, s: &Drag, w, cx| {
                if s.owner == cx.entity_id() {
                    v.tab_action(Action::Move(s.index, index), w, cx);
                }
            }))
    }

    pub fn tab_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        let tabs = self.state.tabs.clone();
        let count = tabs.items().len();
        TabBar::new("destinations")
            .underline()
            .small()
            .menu(true)
            .max_width(px(196.))
            .when(!tabs.overlay(), |bar| bar.selected_index(tabs.active()))
            .prefix(self.tab_tools(cx))
            .children(
                tabs.items()
                    .iter()
                    .enumerate()
                    .map(|(i, t)| self.destination_tab(i, t, cx)),
            )
            .on_click(cx.listener(|v, i: &usize, w, cx| v.tab_action(Action::Select(*i), w, cx)))
            .context_menu(move |i, menu: PopupMenu, _, _| {
                let Some(tab) = tabs.items().get(i) else {
                    return menu;
                };
                let item = |title: &'static str, image: I, action| {
                    let owner = weak.clone();
                    let place = tab.place.clone();
                    PopupMenuItem::new(title)
                        .icon(image)
                        .on_click(move |_, w, cx| {
                            let _ = owner.update(cx, |v, cx| {
                                if v.state
                                    .tabs
                                    .items()
                                    .get(i)
                                    .is_some_and(|t| t.place.same(&place))
                                {
                                    v.tab_action(action, w, cx);
                                }
                            });
                        })
                };
                menu.item(item(
                    if tab.pinned { "Unpin tab" } else { "Pin tab" },
                    I::Pin,
                    Action::Pin(i),
                ))
                .item(
                    item(
                        "Move left",
                        I::ArrowLeft,
                        Action::Move(i, i.saturating_sub(1)),
                    )
                    .disabled(i == 0),
                )
                .item(
                    item("Move right", I::ArrowRight, Action::Move(i, i + 1))
                        .disabled(i + 1 == count),
                )
                .separator()
                .item(item("Close tab", I::X, Action::Close(i)))
                .item(item(
                    "Close other tabs",
                    I::PanelsTopLeft,
                    Action::CloseOthers(i),
                ))
                .item(
                    item(
                        "Close tabs to the right",
                        I::PanelRightClose,
                        Action::CloseRight(i),
                    )
                    .disabled(i + 1 == count),
                )
                .separator()
                .item(item("Reopen closed tab", I::RotateCcw, Action::Reopen))
            })
    }
}
