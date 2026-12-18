use super::{Murmur, Surface};
use crate::theme::icon;
use gpui_kit::{
    EntityId, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::ButtonVariants,
        h_flex,
        resizable::{ResizableState, h_resizable, resizable_panel},
        v_flex,
    },
    div,
    prelude::*,
    px,
};

impl Murmur {
    pub fn surface_controls(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let place = self.thread_place(&self.channel, self.reply.clone());
        let docked = self.panes.scoped;
        let follow = self.state.tabs.contextual();
        let detached = self.in_window();
        let pop = place.clone();
        h_flex()
            .child(
                icon(
                    "pop-thread",
                    if detached {
                        I::PanelRightOpen
                    } else {
                        I::Maximize
                    },
                    if detached {
                        "Dock thread in main window"
                    } else {
                        "Open thread in a separate window"
                    },
                )
                .small()
                .on_click(cx.listener(move |v, _, w, cx| {
                    if detached {
                        v.move_from_window(&pop, Surface::Dock, cx);
                    } else {
                        v.present_thread(&pop, Surface::Window, w, cx);
                    }
                })),
            )
            .gap_1()
            .when(docked && !detached, |d| {
                d.child(
                    icon(
                        "contextual-thread",
                        I::Link2,
                        "Keep the thread pane in the current conversation",
                    )
                    .small()
                    .when(follow, ButtonVariants::primary)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.state.tabs.set_contextual(!follow);
                        v.persist();
                        cx.notify();
                    })),
                )
            })
            .child(
                icon(
                    "move-thread",
                    if docked {
                        I::PanelsTopLeft
                    } else {
                        I::PanelRightOpen
                    },
                    if docked {
                        "Move thread to a tab"
                    } else {
                        "Dock thread on the right"
                    },
                )
                .small()
                .on_click(cx.listener(move |v, _, w, cx| {
                    if detached {
                        v.move_from_window(&place, Surface::Tab, cx);
                    } else {
                        v.present_thread(
                            &place,
                            if docked { Surface::Tab } else { Surface::Dock },
                            w,
                            cx,
                        );
                    }
                })),
            )
    }
    pub fn thread_exit(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let place = self.thread_place(&self.channel, self.reply.clone());
        let docked = self.panes.scoped;
        icon(
            "close-thread",
            if docked { I::X } else { I::ArrowLeft },
            if docked { "Close thread (Esc)" } else { "Back" },
        )
        .small()
        .on_click(cx.listener(move |v, _, w, cx| {
            if docked {
                v.dismiss_pane(&place, w, cx);
            } else {
                v.leave_thread(w, cx);
            }
            cx.notify();
        }))
    }

    pub(super) fn pane_view(
        &mut self,
        id: EntityId,
        width: f32,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        self.in_chat(id, |v| {
            v.scroll.sync(&v.timeline.rows);
            v.observe_reads(w, cx);
            let max = v.gallery.available;
            v.gallery.available = (width - 116.).clamp(48., 648.);
            let frame = v.frame;
            v.frame.pane = width;
            let content = v.chat(true, false, cx);
            v.frame = frame;
            v.gallery.available = max;
            v_flex()
                .id(("thread-pane", id))
                .size_full()
                .overflow_hidden()
                .bg(cx.theme().background)
                .border_l_1()
                .border_color(cx.theme().border)
                .when(!v.frame.standard, Styled::pt_2)
                .capture_any_mouse_down(cx.listener(move |v, _, _, _| v.panes.focused = Some(id)))
                .child(content)
                .into_any()
        })
        .unwrap_or_else(|| div().into_any())
    }

    pub fn split_view(
        &mut self,
        center: gpui_kit::AnyElement,
        width: f32,
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(id) = self.dock_id().filter(|_| self.chat_visible(w)) else {
            return center;
        };
        if width < 632. {
            return self.pane_view(id, width, w, cx);
        }
        let space = u16::try_from(u32::from(px(width))).unwrap_or(u16::MAX);
        let right = f32::from(
            self.state
                .tabs
                .dock_width(space, if self.frame.standard { 460 } else { 480 }),
        );
        h_resizable(("thread-split", id))
            .child(
                resizable_panel()
                    .size_range(px(300.)..px(32768.))
                    .child(center),
            )
            .child(
                resizable_panel()
                    .size(px(right))
                    .size_range(px(300.)..px(32768.))
                    .child(self.pane_view(id, right, w, cx)),
            )
            .on_resize(
                cx.listener(|v, state: &gpui_kit::Entity<ResizableState>, _, cx| {
                    if let Some(width) = state.read(cx).sizes().get(1)
                        && let Ok(value) = u16::try_from(u32::from(*width))
                    {
                        v.state.tabs.resize(value);
                        v.scroll.invalidate();
                        v.for_panes(|p| p.scroll.invalidate());
                        v.persist();
                        cx.notify();
                    }
                }),
            )
            .into_any_element()
    }
}
