use super::{
    Field, Murmur, Panel, Reply, Request,
    view::{hint, label, rows::date},
};
use crate::signin::field;
use gpui_kit::{
    AppContext, Context, Entity, Focusable, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    prelude::*,
    px,
};
use murmur_core::security::Identity;

pub(super) struct Editor {
    kind: Field,
    current: Entity<InputState>,
    value: Entity<InputState>,
    repeat: Entity<InputState>,
}
impl Editor {
    fn new(kind: Field, value: &str, w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let secret = kind == Field::Password;
        let mut input = |hint: &'static str, mask: bool| {
            cx.new(|cx| InputState::new(w, cx).masked(mask).placeholder(hint))
        };
        let current = input("Current password", true);
        let next = input(
            match kind {
                Field::Username => "Username",
                Field::Email => "New email address",
                Field::Password => "New password",
            },
            secret,
        );
        let repeat = input(
            if secret {
                "Repeat new password"
            } else {
                "Repeat email address"
            },
            secret,
        );
        if !secret && !value.is_empty() {
            next.update(cx, |v, cx| v.set_value(value.to_owned(), w, cx));
        }
        let editor = Self {
            kind,
            current,
            value: next,
            repeat,
        };
        for field in [&editor.current, &editor.value, &editor.repeat] {
            cx.subscribe_in(field, w, |v, source, e: &InputEvent, w, cx| {
                let Some(f) = v.security.as_mut().filter(|f| !f.writing()) else {
                    return;
                };
                let Some(form) = &f.edit else {
                    return;
                };
                if ![&form.value, &form.current, &form.repeat].contains(&source) {
                    return;
                }
                match e {
                    InputEvent::PressEnter { .. } => {
                        if form.kind != Field::Username && *source == form.value {
                            form.repeat.read(cx).focus_handle(cx).focus(w, cx);
                        } else if form.kind == Field::Email && *source == form.repeat {
                            form.current.read(cx).focus_handle(cx).focus(w, cx);
                        } else if form.kind == Field::Password && *source == form.current {
                            form.value.read(cx).focus_handle(cx).focus(w, cx);
                        } else {
                            v.save_signin(w, cx);
                        }
                    }
                    InputEvent::Change => {
                        f.issue = None;
                        cx.notify();
                    }
                    _ => {}
                }
            })
            .detach();
        }
        editor
    }
    pub(super) fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        let first = if self.kind == Field::Password {
            &self.current
        } else {
            &self.value
        };
        first.read(cx).focus_handle(cx).focus(w, cx);
    }
    fn request(&self, info: &Identity, cx: &Context<Murmur>) -> Result<Request, &'static str> {
        info.change(
            self.kind,
            &self.value.read(cx).value(),
            &self.repeat.read(cx).value(),
            &self.current.read(cx).value(),
        )
    }
    fn form(&self, info: &Identity, busy: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let next = Input::new(&self.value).disabled(busy);
        let repeat = Input::new(&self.repeat).disabled(busy);
        let current = Input::new(&self.current).disabled(busy).mask_toggle();
        let d = v_flex().gap_3().w_full().max_w(px(580.));
        let username_hint = "Use 3 to 22 lowercase letters, digits, periods, hyphens or underscores. Start with a letter.";
        let body = match self.kind {
            Field::Username => d
                .child(label("Change username"))
                .child(hint(username_hint, cx))
                .child(field(
                    "Username",
                    next.tab_index(1).prefix(Icon::new(I::AtSign).small()),
                )),
            Field::Email => d
                .child(label("Change email address"))
                .child(hint(format!("Current address  {}", info.email), cx))
                .when(info.verify_email, |d| {
                    d.child(hint(
                        "Follow the verification link sent to the new address.",
                        cx,
                    ))
                })
                .child(field("New email address", next.tab_index(1)))
                .child(field("Confirm email address", repeat.tab_index(2)))
                .child(field("Current password", current.tab_index(3))),
            Field::Password => d
                .child(label("Change password"))
                .child(hint(info.password_hint(), cx))
                .child(field("Current password", current.tab_index(1)))
                .child(field("New password", next.mask_toggle().tab_index(2)))
                .child(field("Confirm password", repeat.mask_toggle().tab_index(3))),
        };
        body.child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("auth-edit-cancel")
                        .ghost()
                        .label("Cancel")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, w, cx| v.access_back(w, cx))),
                )
                .child(
                    Button::new("auth-edit-save")
                        .primary()
                        .label("Save changes")
                        .tab_index(4)
                        .disabled(busy)
                        .tooltip("Save changes (Ctrl+S)")
                        .on_click(cx.listener(|v, _, w, cx| v.save_signin(w, cx))),
                ),
        )
    }
}

impl Panel {
    pub(super) fn signin_view(&self, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .id("signin-settings")
            .min_h_0()
            .overflow_y_scroll()
            .p_4()
            .gap_3()
            .map(|body| {
                let Some(Reply::Identity(info)) = &self.rows else {
                    return body;
                };
                if let Some(form) = &self.enroll {
                    return body
                        .items_center()
                        .child(form.render(false, self.writing(), cx));
                }
                if let Some(editor) = &self.edit {
                    return body
                        .items_center()
                        .child(editor.form(info, self.writing(), cx));
                }
                let rows = [
                    (
                        Field::Username,
                        I::AtSign,
                        "Username",
                        format!("@{}", info.username),
                        "Edit username (Ctrl+U)",
                    ),
                    (
                        Field::Email,
                        I::Mail,
                        "Email",
                        info.email.clone(),
                        "Edit email address (Ctrl+E)",
                    ),
                    (
                        Field::Password,
                        I::LockKeyhole,
                        "Password",
                        if info.last_password > 0 {
                            format!("Last changed  {}", date(info.last_password))
                        } else {
                            "No change date available".to_owned()
                        },
                        "Change password (Ctrl+P)",
                    ),
                ];
                body.when(!info.provider.is_empty(), |d| {
                    d.child(hint(
                        format!("Your sign-in details are managed by {}.", info.provider),
                        cx,
                    ))
                })
                .children(rows.into_iter().map(|(kind, i, title, value, tip)| {
                    h_flex()
                        .gap_3()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .flex_shrink_0()
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(Icon::new(i).text_color(cx.theme().primary))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(label(title))
                                .child(hint(value, cx)),
                        )
                        .map(|row| {
                            if info.editable(kind) {
                                row.child(
                                    Button::new(("signin-edit", kind as usize))
                                        .label("Edit")
                                        .tooltip(tip)
                                        .accessibility_label(tip)
                                        .small()
                                        .disabled(self.pending.is_some())
                                        .on_click(cx.listener(move |v, _, w, cx| {
                                            v.edit_signin(kind, w, cx);
                                        })),
                                )
                            } else {
                                row.child(hint("Managed", cx))
                            }
                        })
                }))
                .when_some(info.factor.as_ref(), |d, f| d.child(self.factor_row(f, cx)))
            })
    }
}
impl Murmur {
    pub(super) fn edit_signin(&mut self, kind: Field, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self
            .security
            .as_mut()
            .filter(|f| f.pending.is_none() && f.edit.is_none())
        else {
            return;
        };
        let Some(Reply::Identity(info)) = &f.rows else {
            return;
        };
        if !info.editable(kind) {
            return;
        }
        let initial = if kind == Field::Username {
            &info.username
        } else {
            ""
        };
        let edit = Editor::new(kind, initial, w, cx);
        edit.focus(w, cx);
        f.edit = Some(edit);
        f.issue = None;
        f.note = None;
        cx.notify();
    }
    pub(super) fn save_signin(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.security.as_mut().filter(|f| f.pending.is_none()) else {
            return;
        };
        let (Some(editor), Some(Reply::Identity(info))) = (&f.edit, &f.rows) else {
            return;
        };
        match editor.request(info, cx) {
            Err(e) => {
                f.issue = Some(e);
                cx.notify();
            }
            Ok(request) => {
                // Release the password controls including undo state as soon
                // as the validated request owns the data it needs.
                let value = if editor.kind == Field::Password {
                    String::new()
                } else {
                    editor.value.read(cx).value().to_string()
                };
                f.edit = Some(Editor::new(editor.kind, &value, w, cx));
                f.focus.focus(w, cx);
                self.access_run(request, cx);
            }
        }
    }
}
