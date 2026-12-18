use super::{ALL, Accounts, Edit, Editor};
use crate::theme::icon;
use gpui_kit::{
    FontWeight, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        h_flex,
        input::Input,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::workspaces::Group;

fn action(button: Button, edit: Edit, cx: &Context<Accounts>) -> Button {
    button.on_click(cx.listener(move |v, _, w, cx| v.edit_layout(edit.clone(), w, cx)))
}

impl Editor {
    fn branch(&self, row: &Group, child: bool, cx: &Context<Accounts>) -> impl IntoElement + use<> {
        let active = row.id == self.draft.current().id;
        let id = row.id.clone();
        let name = if row.name.is_empty() {
            "Untitled"
        } else {
            &row.name
        };
        h_flex()
            .id(SharedString::from(format!("workspace-{id}")))
            .h(px(38.))
            .gap_2()
            .px_2()
            .rounded_md()
            .when(child, Styled::pl_6)
            .when(!child, |d| d.font_weight(FontWeight::SEMIBOLD))
            .cursor_pointer()
            .text_sm()
            .when(active, |d| {
                d.bg(cx.theme().sidebar_accent)
                    .text_color(cx.theme().sidebar_accent_foreground)
            })
            .hover(|d| d.bg(cx.theme().accent))
            .child(Icon::new(if child { I::PanelTop } else { I::Layers }).small())
            .child(div().min_w_0().flex_1().truncate().child(name.to_owned()))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(row.accounts.len().to_string()),
            )
            .on_click(
                cx.listener(move |v, _, w, cx| v.edit_layout(Edit::Choose(id.clone()), w, cx)),
            )
    }
    fn tree(&self, compact: bool, cx: &Context<Accounts>) -> impl IntoElement + use<> {
        v_flex()
            .id("workspace-list")
            .bg(crate::theme::panel(cx))
            .when(!compact, |d| {
                d.w(px(236.)).h_full().flex_shrink_0().border_r_1()
            })
            .when(compact, |d| {
                d.w_full().h(px(138.)).flex_shrink_0().border_b_1()
            })
            .border_color(cx.theme().border)
            .p_3()
            .gap_1()
            .overflow_y_scroll()
            .children(self.draft.profiles().iter().map(|profile| {
                v_flex()
                    .gap_1()
                    .child(self.branch(&profile.group, false, cx))
                    .children(profile.views.iter().map(|v| self.branch(v, true, cx)))
            }))
    }

    fn name_tools(&self, cx: &Context<Accounts>) -> impl IntoElement + use<> {
        let group = self.draft.current();
        let profile = &self.draft.profile().group;
        let inclusive = group.id == profile.id;
        let label = if inclusive {
            "Connection profile"
        } else {
            "View"
        };
        let detail = if group.id == ALL {
            "All saved accounts connect here. Set aliases and the account order for this device."
        } else if inclusive {
            "Switching profiles disconnects accounts outside this list. Accounts shared by both profiles stay connected."
        } else {
            "Show only the selected accounts here. Other accounts in this profile stay connected and can notify you."
        };
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .when(group.id != ALL, |d| {
                        d.child(action(
                            icon("move-group-up", I::ArrowUp, "Move up").small(),
                            Edit::Move(true),
                            cx,
                        ))
                        .child(action(
                            icon("move-group-down", I::ArrowDown, "Move down").small(),
                            Edit::Move(false),
                            cx,
                        ))
                        .child(action(
                            icon("delete-group", I::Trash, "Remove from layout").small(),
                            Edit::Remove,
                            cx,
                        ))
                    }),
            )
            .child(Input::new(&self.name))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(detail),
            )
    }

    fn row(
        &self,
        i: usize,
        key: &str,
        owner: &Accounts,
        compact: bool,
        cx: &Context<Accounts>,
    ) -> impl IntoElement + use<> {
        let group = self.draft.current();
        let checked = group.contains(key);
        let source = owner
            .tabs
            .iter()
            .map(|tab| tab.read(cx))
            .find(|v| v.account_key() == key);
        let known = owner.spaces.known.get(key);
        let (name, host) = source.filter(|v| !v.me.is_empty()).map_or_else(
            || {
                known.map_or_else(
                    || ("Unavailable account".to_owned(), String::new()),
                    |a| (a.username.clone(), a.server.clone()),
                )
            },
            |v| (v.contacts.people.username(&v.me).to_owned(), v.host.clone()),
        );
        let label = format!("@{name}");
        let member = key.to_owned();
        let status = if source.is_some_and(|v| !v.me.is_empty()) {
            "Connected"
        } else if source.is_some() {
            "Sign in"
        } else {
            "Offline"
        };
        let identity = h_flex()
            .gap_2()
            .flex_1()
            .min_w_0()
            .child(
                Checkbox::new(("include-account", i))
                    .checked(checked)
                    .disabled(group.id == ALL)
                    .accessibility_label(format!("Include {label}"))
                    .tab_stop(true)
                    .on_change(cx.listener(move |v, _, w, cx| {
                        v.edit_layout(Edit::Member(member.clone()), w, cx);
                    })),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(status),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(host),
                    ),
            );
        h_flex()
            .when(compact, |d| d.flex_col().items_stretch())
            .gap_2()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(identity)
            .child(self.order_tools(i, key, compact, cx))
    }

    fn order_tools(
        &self,
        i: usize,
        key: &str,
        compact: bool,
        cx: &Context<Accounts>,
    ) -> impl IntoElement + use<> {
        let group = self.draft.current();
        let checked = group.contains(key);
        h_flex()
            .gap_1()
            .when(compact, Styled::w_full)
            .when_some(self.aliases.get(key), |d, field| {
                d.child(
                    div()
                        .w(px(150.))
                        .when(compact, Styled::flex_1)
                        .child(Input::new(field).small()),
                )
            })
            .child(action(
                icon(("move-account-up", i), I::ArrowUp, "Move account up")
                    .small()
                    .disabled(!checked || i == 0),
                Edit::Order(key.to_owned(), true),
                cx,
            ))
            .child(action(
                icon(("move-account-down", i), I::ArrowDown, "Move account down")
                    .small()
                    .disabled(!checked || i + 1 >= group.accounts.len()),
                Edit::Order(key.to_owned(), false),
                cx,
            ))
    }

    fn details(
        &self,
        owner: &Accounts,
        compact: bool,
        cx: &Context<Accounts>,
    ) -> impl IntoElement + use<> {
        let group = self.draft.current();
        let known = if group.id == self.draft.profile().group.id {
            self.draft.keys()
        } else {
            &self.draft.profile().group.accounts
        };
        let keys = group
            .accounts
            .iter()
            .chain(known.iter().filter(|k| !group.contains(k)));
        v_flex()
            .min_h_0()
            .flex_1()
            .min_w_0()
            .id(SharedString::from(format!(
                "workspace-settings-{}",
                group.id
            )))
            .overflow_y_scroll()
            .p_5()
            .gap_4()
            .child(self.name_tools(cx))
            .child(
                v_flex()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!(
                                "Accounts  ·  {} of {}",
                                group.accounts.len(),
                                known.len()
                            )),
                    )
                    .children(
                        keys.enumerate()
                            .map(|(i, id)| self.row(i, id, owner, compact, cx)),
                    ),
            )
    }

    fn footer(&self, owner: &Accounts, cx: &Context<Accounts>) -> impl IntoElement + use<> {
        let state = &owner.spaces;
        let plan = self.draft.plan(&owner.open_keys(cx));
        let status = if self.adding {
            format!("Add in All accounts · {} to connect", plan.connect.len())
        } else if plan.disconnect.is_empty() && plan.connect.is_empty() {
            format!(
                "{} connected  ·  {} visible",
                plan.keep.len(),
                self.draft.current().accounts.len()
            )
        } else {
            format!(
                "On save, disconnect {} and connect {}",
                plan.disconnect.len(),
                plan.connect.len()
            )
        };
        h_flex()
            .gap_2()
            .p_4()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .text_color(if state.issue.is_some() {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(state.issue.map_or(status, str::to_owned)),
            )
            .child(
                Button::new("cancel-workspace")
                    .label("Cancel")
                    .ghost()
                    .disabled(state.busy)
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss_editor(w, cx))),
            )
            .child(
                Button::new("save-workspace")
                    .primary()
                    .label(if state.busy {
                        "Switching…"
                    } else if self.adding || self.draft.keys().is_empty() {
                        "Save and add account"
                    } else {
                        "Save and switch"
                    })
                    .disabled(state.busy)
                    .tooltip("Save and switch (Ctrl+Enter)")
                    .on_click(cx.listener(|v, _, w, cx| v.save_editor(w, cx))),
            )
    }

    pub(super) fn render(
        &self,
        owner: &Accounts,
        compact: bool,
        cx: &Context<Accounts>,
    ) -> impl IntoElement + use<> {
        let header = h_flex()
            .gap_2()
            .px_5()
            .py_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .flex_1()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .child("Workspaces"),
            )
            .child(
                Button::new("create-account")
                    .small()
                    .icon(I::UserPlus)
                    .when(!compact, |b| b.label("Account"))
                    .tooltip("Add an account in All accounts")
                    .disabled(owner.spaces.busy)
                    .on_click(cx.listener(|v, _, w, cx| v.stage_add(w, cx))),
            )
            .child(action(
                Button::new("create-profile")
                    .disabled(self.draft.keys().is_empty())
                    .small()
                    .icon(I::Plus)
                    .label("Profile"),
                Edit::NewProfile,
                cx,
            ))
            .child(action(
                Button::new("create-view")
                    .disabled(self.draft.keys().is_empty())
                    .small()
                    .icon(I::Plus)
                    .label("View"),
                Edit::NewView,
                cx,
            ));
        v_flex()
            .size_full()
            .justify_center()
            .items_center()
            .bg(crate::theme::panel(cx))
            .when(!compact, Styled::p_5)
            .child(
                v_flex()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .overflow_hidden()
                    .border_1()
                    .border_color(cx.theme().border)
                    .w_full()
                    .max_w(px(900.))
                    .max_h_full()
                    .h(px(650.))
                    .child(header)
                    .child(
                        h_flex()
                            .items_stretch()
                            .when(compact, Styled::flex_col)
                            .min_h_0()
                            .flex_1()
                            .child(self.tree(compact, cx))
                            .child(self.details(owner, compact, cx)),
                    )
                    .child(self.footer(owner, cx)),
            )
    }
}
