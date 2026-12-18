use super::{
    AccountEvent, Action, Address, Context, Murmur, Node, Projection, Toggle, TreeAction, Visit,
};
use crate::theme::Navigation::Sidebar as Menu;
use gpui_kit::{
    AnyElement, FontWeight, MouseButton, SharedString,
    assets::IconName as I,
    component::{ActiveTheme, Icon, Sizable, h_flex, menu::ContextMenuExt, v_flex},
    div,
    prelude::*,
    px, uniform_list,
};
use murmur_core::workspaces::tree::Branch;

impl Projection {
    fn header_style<T: Styled>(view: T, selected: bool, category: bool, cx: &Context<Murmur>) -> T {
        if selected && crate::theme::navigation_colors(cx).is_some() {
            return crate::theme::Navigation::selected(view, cx);
        }
        let fallback = if selected {
            cx.theme().primary
        } else if category {
            cx.theme().muted_foreground
        } else {
            cx.theme().foreground
        };
        view.text_color(Menu.foreground(cx, fallback))
    }

    fn header(
        &self,
        branch: &Branch,
        name: &str,
        active: &Murmur,
        cx: &Context<Murmur>,
    ) -> AnyElement {
        let collapsed = self.sidebar.folded(branch)
            && active.filter.read(cx).value().trim().is_empty()
            && !active.browser.unread;
        let selected = matches!(branch, Branch::Account(id) if id==active.account_key());
        let category = matches!(branch, Branch::Category { .. });
        let account = if let Branch::Account(key) = branch {
            self.sessions.get(key).copied()
        } else {
            None
        };
        let view = self.view.clone();
        let fold = branch.clone();
        h_flex()
            .h_full()
            .items_center()
            .child(
                h_flex()
                    .id(SharedString::from(format!(
                        "branch-{}-{branch:?}",
                        self.view
                    )))
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .gap_1()
                    .rounded_md()
                    .p_1()
                    .when(category, Styled::pl_3)
                    .hover(|d| Menu.hover(d, cx))
                    .map(|d| Self::header_style(d, selected, category, cx))
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        Icon::new(if collapsed {
                            I::ChevronRight
                        } else {
                            I::ChevronDown
                        })
                        .with_size(px(14.)),
                    )
                    .child(div().min_w_0().flex_1().truncate().child(name.to_owned()))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(AccountEvent::Tree(TreeAction {
                            view: view.clone(),
                            op: Action::Toggle(Toggle::Fold(fold.clone())),
                        }));
                    })),
            )
            .when_some(account.filter(|_| !selected), |d, id| {
                let view = self.view.clone();
                d.child(
                    Menu.icon(
                        cx,
                        ("activate-account", id.as_u64()),
                        I::ArrowRight,
                        "Switch to this account",
                    )
                    .small()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(AccountEvent::Tree(TreeAction {
                            view: view.clone(),
                            op: Action::Focus(id),
                        }));
                    })),
                )
            })
            .when(matches!(branch, Branch::Direct), |d| {
                let alphabetical = self.sidebar.alphabetical();
                let view = self.view.clone();
                let caption = if alphabetical {
                    "Sort by recent activity"
                } else {
                    "Sort by name"
                };
                d.child(
                    Menu.icon(
                        cx,
                        "change-order",
                        if alphabetical { I::Clock } else { I::ArrowDown },
                        caption,
                    )
                    .small()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(AccountEvent::Tree(TreeAction {
                            view: view.clone(),
                            op: Action::Toggle(Toggle::Alphabetical),
                        }));
                    })),
                )
            })
            .into_any_element()
    }

    fn room(
        &self,
        address: &Address,
        label: &str,
        active: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> Option<AnyElement> {
        let id = *self.sessions.get(address.account.as_ref())?;
        let owner = active.owner.upgrade()?.read(cx);
        let tab = owner.tabs.iter().find(|t| t.entity_id() == id)?;
        let current = id == cx.entity_id();
        let account = if current { active } else { tab.read(cx) };
        if account.account_key() != address.account.as_ref()
            || account.team != address.team.as_ref()
        {
            return None;
        }
        let row = account.channels.iter().find(|r| r.id == address.channel)?;
        let m = account.browser.members.get(&address.channel)?;
        let sender = cx.weak_entity();
        let view = self.view.clone();
        let target = address.clone();
        let command = move |visit| {
            AccountEvent::Tree(TreeAction {
                view: view.clone(),
                op: Action::Go(id, target.clone(), visit),
            })
        };
        let (open, other) = (command.clone(), command.clone());
        Some(
            account
                .room_tile(row, compact, current, label, cx)
                .on_click(cx.listener(move |v, e: &gpui_kit::ClickEvent, _, cx| {
                    cx.emit(open(Visit::Open(
                        e.modifiers().control || v.tab_view.picking,
                    )));
                }))
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |_, _, _, cx| cx.emit(other(Visit::Open(true)))),
                )
                .context_menu(Murmur::channel_menu(row, m, move |visit, _, cx| {
                    let _ = sender.update(cx, |_, cx| cx.emit(command(visit)));
                }))
                .into_any_element(),
        )
    }

    fn element(
        &self,
        node: &Node,
        active: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let content = match node {
            Node::Header(branch, name) => Some(self.header(branch, name, active, cx)),
            Node::Room(address, label) => self.room(address, label, active, compact, cx),
        };
        div()
            .w_full()
            .h(px(if compact { 48. } else { 38. }))
            .children(content)
    }
}

impl Murmur {
    pub fn combined_list(&self, compact: bool, cx: &Context<Self>) -> Option<AnyElement> {
        let query = self.filter.read(cx).value();
        let tree = self.shared_tree(&query, self.browser.unread, cx)?;
        let count = tree.rows.len();
        let queries = self.saved_queries(cx);
        let id = SharedString::from(format!(
            "combined-navigation-{}-{}",
            tree.view,
            query.is_empty()
        ));
        Some(
            v_flex()
                .flex_1()
                .min_h_0()
                .when(!queries.is_empty(), |d| {
                    d.child(
                        v_flex()
                            .id("merged-saved-queries")
                            .max_h(px(116.))
                            .overflow_y_scroll()
                            .children(
                                queries
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, row)| self.saved_row(i, row, cx)),
                            ),
                    )
                })
                .when(count == 0, |d| {
                    d.child(
                        div()
                            .text_sm()
                            .text_color(Menu.foreground(cx, cx.theme().muted_foreground))
                            .p_2()
                            .child(if self.browser.unread {
                                "You’re all caught up"
                            } else {
                                "No visible matches"
                            }),
                    )
                })
                .when(count > 0, |d| {
                    d.child(
                        uniform_list(
                            id,
                            count,
                            cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
                                range
                                    .map(|i| tree.element(&tree.rows[i], v, compact, cx))
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .flex_1()
                        .min_h_0(),
                    )
                })
                .into_any_element(),
        )
    }
}
