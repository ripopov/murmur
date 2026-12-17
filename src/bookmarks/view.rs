use super::{Action, Bookmark, Murmur, Target};
use crate::theme::icon;
use gpui_kit::{
    AppContext, FontWeight, MouseButton, Window,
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
use murmur_core::{Feature, bookmarks::LIMIT};
use unicode_width::UnicodeWidthStr;

fn cell_width(name: &str) -> u16 {
    let chars = u16::try_from(name.width().min(20)).unwrap_or_default();
    44 + chars.max(3) * 8
}
fn count(width: u32, rows: &[Bookmark]) -> usize {
    let mut left = width.saturating_sub(40);
    for (i, b) in rows.iter().enumerate() {
        let w = u32::from(cell_width(&b.name)) + 4;
        if w > left || (i + 1 < rows.len() && w + 52 > left) {
            return i;
        }
        left -= w;
    }
    rows.len()
}
struct Drag {
    owner: gpui_kit::EntityId,
    index: usize,
    item: Bookmark,
}
struct Preview(String);
impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded_md()
            .py_2()
            .px_3()
            .bg(cx.theme().accent)
            .child(self.0.clone())
    }
}
impl Murmur {
    fn bookmark_icon(&self, row: &Bookmark, cx: &Context<Self>) -> gpui_kit::Div {
        if !row.emoji.is_empty() && !matches!(row.target, Target::Unavailable) {
            return div()
                .w(px(20.))
                .overflow_hidden()
                .child(self.glyph(row.emoji.trim_matches(':'), 18.));
        }
        let icon = match &row.target {
            Target::Link(_) => I::Link,
            Target::File(_) => I::Paperclip,
            Target::Board(_) => I::PanelsTopLeft,
            Target::Unavailable => I::LockKeyhole,
        };
        div().child(
            Icon::new(icon)
                .small()
                .text_color(cx.theme().muted_foreground),
        )
    }
    pub fn bookmark_button(cx: &Context<Self>) -> Button {
        Button::new("bookmark-menu")
            .label("Bookmarks")
            .small()
            .icon(I::Bookmark)
            .tooltip("Channel bookmarks (Ctrl+Alt+B)")
            .on_click(cx.listener(|v, _, w, cx| v.show_bookmarks(0, w, cx)))
    }
    pub fn has_bookmarks(&self) -> bool {
        self.bookmarks_available() && !self.bookmarks.rows.is_empty()
    }
    pub fn bookmark_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let width = self.bookmarks.width;
        let shown = count(width, &self.bookmarks.rows);
        let hidden = self.bookmarks.rows.len() - shown;
        let weak = cx.weak_entity();
        h_flex()
            .relative()
            .flex_shrink_0()
            .mx_4()
            .gap_1()
            .overflow_hidden()
            .h(px(28.))
            .child(
                gpui_kit::canvas(
                    |_, _, _| (),
                    move |bounds, (), w, _| {
                        let now = u32::from(bounds.size.width);
                        if now != width {
                            w.on_next_frame(move |_, cx| {
                                let _ = weak.update(cx, |v, cx| {
                                    v.bookmarks.width = now;
                                    cx.notify();
                                });
                            });
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(
                self.bookmarks
                    .rows
                    .iter()
                    .take(shown)
                    .enumerate()
                    .map(|(i, b)| {
                        let info = match &b.target {
                            Target::Link(url) | Target::Board(url) => url.clone(),
                            Target::File(file) => file.name.clone(),
                            Target::Unavailable => "Unavailable".into(),
                        };
                        h_flex()
                            .id(("channel-bookmark", i))
                            .w(px(f32::from(cell_width(&b.name))))
                            .flex_shrink_0()
                            .child(
                                Button::new(("open-bookmark", i))
                                    .small()
                                    .w_full()
                                    .ghost()
                                    .tooltip(format!("{} · {info}", b.name))
                                    .accessibility_label(format!("Open {}", b.name))
                                    .disabled(matches!(b.target, Target::Unavailable))
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .min_w_0()
                                            .w_full()
                                            .child(self.bookmark_icon(b, cx))
                                            .child(
                                                div().min_w_0().truncate().child(b.name.clone()),
                                            ),
                                    )
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        v.activate_bookmark(i, w, cx);
                                    })),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |v, _, w, cx| v.show_bookmarks(i, w, cx)),
                            )
                    }),
            )
            .when(hidden > 0, |d| {
                d.child(
                    Button::new("overflow-bookmarks")
                        .small()
                        .label(format!("+{hidden}"))
                        .accessibility_label(format!("Show {hidden} more bookmarks"))
                        .tooltip(format!("{hidden} more bookmarks"))
                        .on_click(cx.listener(move |v, _, w, cx| v.show_bookmarks(shown, w, cx))),
                )
            })
            .child(
                icon(
                    "all-bookmarks",
                    I::Ellipsis,
                    "Manage bookmarks (Ctrl+Alt+B)",
                )
                .small()
                .on_click(cx.listener(|v, _, w, cx| v.show_bookmarks(0, w, cx))),
            )
    }
    fn bookmark_row(&self, i: usize, b: &Bookmark, cx: &Context<Self>) -> impl IntoElement + use<> {
        let bar = &self.bookmarks;
        let selected = bar.cursor == i;
        let moving = bar.moving.is_some();
        let info = match &b.target {
            Target::Link(url) | Target::Board(url) => url.clone(),
            Target::File(file) => file.name.clone(),
            Target::Unavailable => "Unavailable".into(),
        };
        h_flex()
            .id(("bookmark", i))
            .gap_2()
            .rounded_md()
            .py_2()
            .px_3()
            .cursor_pointer()
            .border_1()
            .border_color(cx.theme().muted)
            .hover(|d| d.bg(cx.theme().accent))
            .when(selected, |d| {
                d.bg(cx.theme().accent).border_color(cx.theme().primary)
            })
            .when(bar.moving == Some(i), |d| {
                d.border_color(cx.theme().primary).border_dashed()
            })
            .child(self.bookmark_icon(b, cx))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(b.name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(info),
                    ),
            )
            .when(!moving, |d| {
                d.child(
                    icon(("activate", i), I::ExternalLink, "Open bookmark")
                        .small()
                        .disabled(matches!(b.target, Target::Unavailable) || bar.writing.is_some())
                        .on_click(cx.listener(move |v, _, w, cx| {
                            cx.stop_propagation();
                            v.activate_bookmark(i, w, cx);
                        })),
                )
            })
            .on_click(cx.listener(move |v, ev: &gpui_kit::ClickEvent, w, cx| {
                v.bookmarks.select(i);
                if !moving && ev.click_count() == 2 {
                    v.activate_bookmark(i, w, cx);
                }
                cx.notify();
            }))
            .when(
                !moving && bar.can(Action::Order) && bar.rows.len() > 1,
                |d| {
                    d.on_drag(
                        Drag {
                            owner: cx.entity_id(),
                            index: i,
                            item: b.clone(),
                        },
                        |s, _, _, cx| cx.new(|_| Preview(s.item.name.clone())),
                    )
                    .drag_over::<Drag>(|d, _, _, cx| {
                        d.border_color(cx.theme().primary).bg(cx.theme().accent)
                    })
                    .on_drop(cx.listener(move |v, s: &Drag, _, cx| {
                        if s.owner == cx.entity_id()
                            && v.bookmarks.rows.get(s.index) == Some(&s.item)
                        {
                            v.move_bookmark(s.index, i);
                            cx.notify();
                        }
                    }))
                },
            )
    }
    fn bookmark_actions(&self, b: &Bookmark, cx: &Context<Self>) -> impl IntoElement + use<> {
        let bar = &self.bookmarks;
        let moving = bar.moving.is_some();
        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .when(!moving && !matches!(b.target, Target::Unavailable), |d| {
                d.child(
                    Button::new("copy-bookmark")
                        .small()
                        .label("Copy link")
                        .icon(I::Copy)
                        .on_click(cx.listener(|v, _, _, cx| v.copy_bookmark(cx))),
                )
            })
            .when(
                !moving
                    && !b.managed()
                    && !matches!(b.target, Target::Unavailable)
                    && bar.can(Action::Edit),
                |d| {
                    d.child(
                        Button::new("edit-bookmark")
                            .small()
                            .label("Edit")
                            .icon(I::Pencil)
                            .on_click(
                                cx.listener(|v, _, w, cx| v.edit_bookmark(true, false, w, cx)),
                            ),
                    )
                },
            )
            .when(bar.can(Action::Order) && bar.rows.len() > 1, |d| {
                d.child(
                    Button::new("move-bookmark")
                        .small()
                        .label(if moving { "Move here" } else { "Reorder" })
                        .icon(I::ArrowUpDown)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.toggle_move();
                            cx.notify();
                        })),
                )
            })
            .when(!moving && !b.managed() && bar.can(Action::Delete), |d| {
                d.child(
                    icon("remove-bookmark", I::Trash, "Delete bookmark")
                        .small()
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.bookmarks.removing = v.bookmarks.current().cloned();
                            cx.notify();
                        })),
                )
            });
        v_flex()
            .gap_2()
            .when(!moving, |d| {
                if let Target::File(f) = &b.target {
                    d.child(self.attachment(f, &format!("bookmark-{}", b.id), cx))
                } else {
                    d
                }
            })
            .child(actions)
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if moving {
                        "Use arrow keys to choose a position. Space confirms and Esc cancels."
                    } else if bar.can(Action::Order) && bar.rows.len() > 1 {
                        "Arrow keys select  ·  Enter opens  ·  Drag or press Space to reorder"
                    } else {
                        "Arrow keys select  ·  Enter opens"
                    }),
            )
    }
}

impl Murmur {
    fn bookmark_list(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let bar = &self.bookmarks;
        let allowed = bar.can(Action::Add) && bar.moving.is_none();
        let limit = bar.rows.len() >= LIMIT;
        let status = if bar.checking.is_some() {
            "Checking permissions…"
        } else if limit {
            "50 bookmarks · Channel limit reached"
        } else if allowed {
            "Add a link or file for everyone in this conversation"
        } else if bar.rights.is_empty() {
            "View only"
        } else {
            "Channel bookmarks"
        };
        v_flex()
            .min_h_0()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .when(allowed && !limit, |d| {
                        d.child(
                            Button::new("new-link")
                                .small()
                                .primary()
                                .icon(I::Link)
                                .label("Add link")
                                .tooltip("New link (N)")
                                .on_click(
                                    cx.listener(|v, _, w, cx| v.edit_bookmark(false, false, w, cx)),
                                ),
                        )
                        .when(self.config.enabled(Feature::Uploads), |d| {
                            d.child(
                                Button::new("new-file")
                                    .small()
                                    .icon(I::Paperclip)
                                    .label("Add file")
                                    .tooltip("New file (U)")
                                    .on_click(cx.listener(|v, _, w, cx| {
                                        v.edit_bookmark(false, true, w, cx);
                                    })),
                            )
                        })
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(status),
                    ),
            )
            .when(bar.rows.is_empty(), |d| {
                d.child(div().py_6().text_center().child(if bar.loading.is_some() {
                    "Loading bookmarks…"
                } else {
                    "No bookmarks yet"
                }))
            })
            .when(!bar.rows.is_empty(), |d| {
                d.child(
                    v_flex()
                        .min_h_0()
                        .max_h(px(345.))
                        .id("bookmark-items")
                        .overflow_y_scroll()
                        .track_scroll(&bar.scroll)
                        .children(
                            bar.rows
                                .iter()
                                .enumerate()
                                .map(|(i, row)| self.bookmark_row(i, row, cx)),
                        ),
                )
            })
            .when_some(bar.current(), |d, row| {
                d.child(self.bookmark_actions(row, cx))
            })
    }
    fn confirm_bookmark(&self, row: &Bookmark, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .gap_3()
            .child(div().text_lg().child(format!("Delete “{}”?", row.name)))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("This removes the bookmark for everyone in the conversation."),
            )
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("keep-bookmark")
                            .label("Cancel")
                            .on_click(cx.listener(|v, _, w, cx| v.close_bookmarks(w, cx))),
                    )
                    .child(
                        Button::new("delete-bookmark")
                            .danger()
                            .label("Delete")
                            .disabled(!self.bookmarks.can(Action::Delete))
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.delete_bookmark();
                                cx.notify();
                            })),
                    ),
            )
    }
    pub fn bookmark_panel(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let b = &self.bookmarks;
        let title = self
            .channels
            .iter()
            .find(|r| r.id == self.channel)
            .map_or_else(
                || "Channel bookmarks".into(),
                |r| format!("Bookmarks  ·  {}", self.room_title(r)),
            );
        v_flex()
            .size_full()
            .p_3()
            .items_center()
            .justify_center()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(660.))
                    .max_h_full()
                    .id("channel-bookmarks")
                    .overflow_y_scroll()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().muted)
                    .p_5()
                    .gap_3()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(Icon::new(I::Bookmark).text_color(cx.theme().primary))
                            .child(
                                div()
                                    .truncate()
                                    .flex_1()
                                    .font_weight(FontWeight::BOLD)
                                    .text_lg()
                                    .child(title),
                            )
                            .when(b.editor.is_none() && b.removing.is_none(), |d| {
                                d.child(
                                    icon(
                                        "reload-bookmarks",
                                        I::RefreshCw,
                                        "Refresh bookmarks (F5)",
                                    )
                                    .disabled(b.writing.is_some() || b.loading.is_some())
                                    .on_click(cx.listener(
                                        |v, _, _, cx| {
                                            v.bookmarks.error = "";
                                            v.load_bookmarks();
                                            v.check_bookmarks();
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .child(
                                icon("close-bookmarks", I::X, "Back (Esc)")
                                    .on_click(cx.listener(|v, _, w, cx| v.close_bookmarks(w, cx))),
                            ),
                    )
                    .map(|d| {
                        if let Some(editor) = &b.editor {
                            d.child(editor.render(self, cx))
                        } else if let Some(row) = &b.removing {
                            d.child(self.confirm_bookmark(row, cx))
                        } else {
                            d.child(self.bookmark_list(cx))
                        }
                    })
                    .when(!b.error.is_empty(), |d| {
                        d.child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().primary)
                                .child(b.error),
                        )
                    }),
            )
    }
}
