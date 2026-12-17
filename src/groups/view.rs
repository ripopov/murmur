use super::{Confirm, Details, Feature, Filter, Group, Mode, Murmur, Panel, Request};
use crate::theme::icon;
use gpui_kit::{
    ClipboardItem, FontWeight,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Input,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::groups::Change;
mod editor;
mod members;

fn hint<S: Into<String>>(s: S, cx: &Context<Murmur>) -> impl IntoElement + use<S> {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
}
fn label<S: Into<String>>(s: S) -> impl IntoElement + use<S> {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(s.into())
}
pub fn identity(g: &Group, cx: &Context<Murmur>) -> impl IntoElement + use<> {
    let mut meta = vec![format!("@{}", g.name)];
    if let Some(n) = g.count {
        meta.push(format!("{n} {}", if n == 1 { "member" } else { "members" }));
    }
    if g.archived {
        meta.push("Archived".into());
    }
    if !g.custom() {
        meta.push("Directory".into());
    }
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_3()
        .child(
            h_flex()
                .size(px(38.))
                .justify_center()
                .rounded_lg()
                .bg(cx.theme().sidebar_accent)
                .text_color(cx.theme().sidebar_accent_foreground)
                .child(Icon::new(I::Users)),
        )
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(g.display.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(meta.join("  ·  ")),
                ),
        )
}
impl Panel {
    fn search_field(&self) -> Input {
        Input::new(&self.search)
            .cleanable(true)
            .disabled(self.writing())
            .aria_label(match self.mode {
                Mode::Browse => "Search user groups",
                Mode::View => "Find group members",
                _ => "Find people to add",
            })
            .prefix(Icon::new(I::Search).small())
    }
    fn pages(&self, more: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let page = self.page;
        let busy = self.pending.is_some();
        h_flex()
            .gap_2()
            .justify_center()
            .child(
                icon("previous-group-page", I::ChevronLeft, "Previous page")
                    .disabled(page == 0 || busy)
                    .on_click(
                        cx.listener(move |v, _, _, cx| v.group_page(page.saturating_sub(1), cx)),
                    ),
            )
            .child(hint(format!("Page {}", page.saturating_add(1)), cx))
            .child(
                icon("next-group-page", I::ChevronRight, "Next page")
                    .disabled(!more || busy)
                    .on_click(
                        cx.listener(move |v, _, _, cx| v.group_page(page.saturating_add(1), cx)),
                    ),
            )
    }
    fn directory(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let tabs = [
            (Filter::Active, "All groups"),
            (Filter::Mine, "My groups"),
            (Filter::Archived, "Archived"),
        ];
        v_flex()
            .gap_3()
            .child(
                h_flex().gap_1().flex_wrap().children(
                    tabs.into_iter()
                        .filter(|(mode, _)| {
                            *mode != Filter::Archived || app.config.enabled(Feature::CustomGroups)
                        })
                        .map(|(filter, text)| {
                            Button::new(text)
                                .label(text)
                                .small()
                                .ghost()
                                .when(self.filter == filter, ButtonVariants::primary)
                                .on_click(
                                    cx.listener(move |v, _, w, cx| v.browse_groups(filter, w, cx)),
                                )
                        }),
                ),
            )
            .child(self.search_field())
            .when(
                self.groups.rows.is_empty() && self.pending.is_none() && self.issue.is_none(),
                |e| {
                    e.child(hint(
                        if self.search.read(cx).value().trim().is_empty() {
                            match self.filter {
                                Filter::Active => "No active groups yet.",
                                Filter::Mine => "You haven’t joined a group yet.",
                                Filter::Archived => "No archived groups.",
                            }
                        } else {
                            "No groups match that search."
                        },
                        cx,
                    ))
                },
            )
            .children(self.groups.rows.iter().enumerate().map(|(i, g)| {
                let id = g.id.clone();
                h_flex()
                    .gap_2()
                    .pb_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(identity(g, cx))
                    .child(
                        Button::new(("inspect-group", i))
                            .label("View")
                            .accessibility_label(format!("View {}", g.display))
                            .on_click(
                                cx.listener(move |v, _, w, cx| v.visit_group(id.clone(), w, cx)),
                            ),
                    )
            }))
            .when(self.page != 0 || self.groups.more, |d| {
                d.child(self.pages(self.groups.more, cx))
            })
    }
    fn heading(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let browse = self.mode == Mode::Browse;
        h_flex()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                icon(
                    "back-groups",
                    if browse { I::X } else { I::ArrowLeft },
                    if browse {
                        "Close groups (Esc)"
                    } else {
                        "Go back (Esc)"
                    },
                )
                .disabled(self.writing())
                .on_click(cx.listener(|v, _, w, cx| v.group_back(w, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(match self.mode {
                        Mode::Browse => "User groups",
                        Mode::View => "Group details",
                        Mode::Edit => "Edit group",
                        Mode::Create => "Create a group",
                        Mode::Add => "Add members",
                    }),
            )
            .when(
                matches!(self.mode, Mode::View | Mode::Browse) && self.confirm.is_none(),
                |d| {
                    d.child(
                        icon("refresh-groups", I::RefreshCw, "Refresh (F5)")
                            .disabled(self.pending.is_some())
                            .on_click(cx.listener(|v, _, _, cx| v.group_refresh(cx))),
                    )
                },
            )
            .when(browse && self.groups.rights.create(), |d| {
                d.child(
                    Button::new("create-group")
                        .primary()
                        .icon(I::Plus)
                        .label("New group")
                        .tooltip("Create a group (Ctrl+N)")
                        .on_click(cx.listener(|v, _, w, cx| v.group_editor(Mode::Create, w, cx))),
                )
            })
    }
    pub fn render(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let editing = matches!(self.mode, Mode::Edit | Mode::Create | Mode::Add);
        v_flex()
            .size_full()
            .items_center()
            .bg(cx.theme().sidebar)
            .when(!compact, Styled::p_5)
            .child(
                v_flex()
                    .max_w(px(724.))
                    .max_h_full()
                    .w_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(self.heading(cx))
                    .map(|outer| {
                        if let Some(action) = &self.confirm {
                            return outer.child(self.confirmation(action, cx));
                        }
                        outer
                            .child(
                                v_flex()
                                    .id(("group-content", self.mode as usize))
                                    .overflow_y_scroll()
                                    .min_h_0()
                                    .p_4()
                                    .gap_3()
                                    .map(|d| match self.mode {
                                        Mode::Browse => d.child(self.directory(app, cx)),
                                        Mode::View => d
                                            .when_some(self.details.as_ref(), |d, info| {
                                                d.child(self.details_view(info, app, cx))
                                            }),
                                        Mode::Create | Mode::Edit | Mode::Add => {
                                            d.child(self.editor(app, cx))
                                        }
                                    })
                                    .when(self.pending.is_some() && !self.writing(), |d| {
                                        d.child(hint("Loading…", cx))
                                    }),
                            )
                            .when_some(self.issue.or(self.note), |d, msg| {
                                d.child(
                                    div()
                                        .px_4()
                                        .pb_3()
                                        .text_sm()
                                        .text_color(cx.theme().primary)
                                        .child(msg),
                                )
                            })
                            .when(editing, |d| d.child(self.footer(cx)))
                            .when(!editing && self.writing(), |d| {
                                d.child(div().px_4().pb_3().child(hint("Saving…", cx)))
                            })
                    }),
            )
    }
}
