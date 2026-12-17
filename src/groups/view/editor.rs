use super::{
    Button, ButtonVariants, Confirm, Disableable, I, Icon, Input, Mode, Murmur, Panel, Sizable,
    h_flex, hint, label, v_flex,
};
use gpui_kit::{FontWeight, component::ActiveTheme, div, prelude::*};

impl Panel {
    pub(super) fn confirmation(
        &self,
        action: &Confirm,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let name = self.group().map_or("", |g| &g.display);
        let (question, description, label) = match action {
            Confirm::Discard => (
                "Discard changes?".to_owned(),
                "Your unsaved changes and member selections will be lost.",
                "Discard",
            ),
            Confirm::Remove(_, user) => (
                format!("Remove @{user} from {name}?"),
                "They’ll stop receiving notifications for this group.",
                "Remove",
            ),
            Confirm::Leave => (
                format!("Leave {name}?"),
                "You’ll stop receiving notifications for this group.",
                "Leave",
            ),
            Confirm::Archive => (
                format!("Archive {name}?"),
                "Mentions will stop working. The group can be restored later.",
                "Archive",
            ),
            Confirm::Restore => (
                format!("Restore {name}?"),
                "The group will be available for mentions again.",
                "Restore",
            ),
        };
        v_flex()
            .p_5()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(question),
            )
            .child(hint(description, cx))
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("cancel-group-action")
                            .label("Cancel")
                            .on_click(cx.listener(|v, _, w, cx| v.group_back(w, cx))),
                    )
                    .child(
                        Button::new("confirm-group-action")
                            .label(label)
                            .map(|b| {
                                if matches!(action, Confirm::Restore) {
                                    b.primary()
                                } else {
                                    b.danger()
                                }
                            })
                            .on_click(cx.listener(|v, _, w, cx| v.group_confirm(w, cx))),
                    ),
            )
    }
    pub(super) fn editor(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = self.writing();
        v_flex()
            .gap_3()
            .when(self.mode == Mode::Add, |d| {
                d.when_some(self.group(), |d, g| d.child(super::identity(g, cx)))
            })
            .when(self.mode != Mode::Add, |d| {
                d.child(label("Group name"))
                    .child(
                        Input::new(&self.title)
                            .aria_label("Group name")
                            .disabled(busy),
                    )
                    .child(label("Mention"))
                    .child(
                        Input::new(&self.handle)
                            .aria_label("Group mention")
                            .prefix(Icon::new(I::AtSign).small())
                            .disabled(busy),
                    )
                    .child(hint(
                        "Use lowercase letters, numbers, dots, underscores or hyphens.",
                        cx,
                    ))
                    .child(label("Description (optional)"))
                    .child(
                        Input::new(&self.description)
                            .aria_label("Description")
                            .disabled(busy),
                    )
            })
            .when(self.mode != Mode::Edit, |d| {
                d.child(label(format!(
                    "Members  ·  {} selected",
                    self.selected.len()
                )))
                .when(!self.selected.is_empty(), |d| {
                    d.child(h_flex().gap_1().flex_wrap().children(
                        self.selected.iter().enumerate().map(|(i, (id, name))| {
                            let id = id.clone();
                            let name = name.clone();
                            Button::new(("unselect-group-member", i))
                                .small()
                                .icon(I::X)
                                .label(if id == app.me {
                                    "You".into()
                                } else {
                                    format!("@{name}")
                                })
                                .accessibility_label(format!("Deselect @{name}"))
                                .disabled(busy)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.group_pick(id.clone(), name.clone(), cx);
                                }))
                        }),
                    ))
                })
                .child(self.search_field())
                .child(self.people_list(app, cx))
            })
    }
    pub(super) fn footer(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = self.writing();
        let text = match self.mode {
            Mode::Create => "Create group".to_owned(),
            Mode::Add => format!("Add selected ({})", self.selected.len()),
            _ => "Save changes".to_owned(),
        };
        h_flex()
            .gap_2()
            .px_4()
            .py_3()
            .justify_end()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("cancel-group-edit")
                    .label("Cancel")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, w, cx| v.group_back(w, cx))),
            )
            .child(
                Button::new("save-group")
                    .label(if busy { "Saving…".into() } else { text })
                    .tooltip("Save changes (Ctrl+S)")
                    .primary()
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, _, cx| v.group_save(cx))),
            )
    }
}
