use super::{
    Confirm, Murmur, Panel, Reply, Request,
    view::{hint, label},
};
use gpui_kit::{
    AppContext, Context, Entity, Focusable, Image, ObjectFit, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, img,
    prelude::*,
    px,
};
use murmur_core::{
    Command,
    security::{Activation, Answer, Factor, Setup},
};
use std::sync::Arc;

pub(super) struct Enrollment {
    setup: Setup,
    code: Entity<InputState>,
    qr: Option<Entity<Arc<Image>>>,
    manual: bool,
}
impl Enrollment {
    pub(super) fn new(
        mut setup: Setup,
        foreground: bool,
        w: &mut Window,
        cx: &mut Context<Murmur>,
    ) -> Self {
        let qr = setup.qr.take().map(|r| crate::gallery::temporary(r, cx));
        let code = cx.new(|cx| {
            InputState::new(w, cx)
                .masked(true)
                .placeholder("Six-digit code")
        });
        cx.subscribe_in(&code, w, |app, source, e: &InputEvent, w, cx| {
            if matches!(e, InputEvent::PressEnter { .. })
                && app.enrollment().is_some_and(|form| form.code == *source)
            {
                app.submit_code(w, cx);
            }
        })
        .detach();
        if foreground {
            code.read(cx).focus_handle(cx).focus(w, cx);
        }
        Self {
            setup,
            code,
            manual: qr.is_none(),
            qr,
        }
    }
    pub(super) fn clear(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        self.code.update(cx, |v, cx| v.set_value("", w, cx));
    }
    pub(super) fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        self.code.read(cx).focus_handle(cx).focus(w, cx);
    }
    fn answer(&self, cx: &Context<Murmur>) -> Result<Activation, &'static str> {
        self.setup.code(&self.code.read(cx).value())
    }
    pub(super) fn render(
        &self,
        required: bool,
        busy: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let explanation = if self.manual {
            "Enter this setup key in your authenticator app. Keep the key private."
        } else {
            "Scan this QR code with your authenticator app. Keep the code and setup key private."
        };
        v_flex()
            .gap_3()
            .w_full()
            .max_w(px(480.))
            .flex_shrink_0()
            .child(label("Connect an authenticator"))
            .child(hint(explanation, cx))
            .child(
                v_flex()
                    .items_center()
                    .gap_2()
                    .when(self.manual, |r| {
                        r.child(
                            div()
                                .rounded_md()
                                .p_3()
                                .bg(cx.theme().muted)
                                .text_sm()
                                .child(self.setup.secret().to_owned()),
                        )
                    })
                    .when_some(self.qr.as_ref(), |d, qr| {
                        d.when(!self.manual, |r| {
                            r.child(
                                div()
                                    .rounded_md()
                                    .bg(gpui_kit::rgb(0x00ff_ffff))
                                    .p_2()
                                    .child(
                                        img(qr.read(cx).clone())
                                            .size(px(224.))
                                            .object_fit(ObjectFit::Contain),
                                    ),
                            )
                        })
                        .child(
                            Button::new("auth-key-toggle")
                                .link()
                                .small()
                                .label(if self.manual {
                                    "Show QR code"
                                } else {
                                    "Show setup key"
                                })
                                .tooltip("Switch between QR code and setup key (Ctrl+K)")
                                .disabled(busy)
                                .on_click(cx.listener(|v, _, _, cx| v.toggle_key(cx))),
                        )
                    }),
            )
            .child(hint("For your next sign-in, wait for a new code.", cx))
            .child(crate::signin::field(
                "Authenticator code",
                Input::new(&self.code)
                    .mask_toggle()
                    .tab_index(1)
                    .disabled(busy),
            ))
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("auth-code-cancel")
                            .ghost()
                            .label(if required { "Cancel sign-in" } else { "Cancel" })
                            .disabled(busy)
                            .on_click(cx.listener(move |v, _, w, cx| {
                                if required {
                                    v.cancel_login(w, cx);
                                } else {
                                    v.access_back(w, cx);
                                }
                            })),
                    )
                    .child(
                        Button::new("auth-code-accept")
                            .primary()
                            .label("Verify code")
                            .tab_index(2)
                            .disabled(busy)
                            .on_click(cx.listener(|v, _, w, cx| v.submit_code(w, cx))),
                    ),
            )
    }
}
impl Panel {
    pub(super) fn factor_row(&self, f: &Factor, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let (status, action) = match (f.active(), f.required()) {
            (true, true) => ("Required by this server", "Reset"),
            (true, false) => ("Authenticator connected", "Remove"),
            (false, _) => ("Add a code to your sign-in", "Set up"),
        };
        h_flex()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_md()
            .flex_shrink_0()
            .border_1()
            .border_color(cx.theme().border)
            .child(Icon::new(I::ShieldCheck).text_color(cx.theme().primary))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(label("Two-factor authentication"))
                    .child(hint(status, cx)),
            )
            .child(
                Button::new("authentication-factor")
                    .small()
                    .label(action)
                    .tooltip("Manage two-factor authentication (Ctrl+M)")
                    .disabled(self.pending.is_some())
                    .on_click(cx.listener(|v, _, _, cx| v.factor_action(cx))),
            )
    }
}
impl Murmur {
    pub(super) fn factor_action(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.security.as_mut().filter(|p| p.pending.is_none()) else {
            return;
        };
        let Some(Reply::Identity(info)) = &p.rows else {
            return;
        };
        let Some(f) = info.factor.clone() else {
            return;
        };
        if f.active() {
            p.confirm = Some(Confirm::Remove(f));
            cx.notify();
        } else {
            self.access_run(Request::Setup(f), cx);
        }
    }
    fn enrollment(&mut self) -> Option<&mut Enrollment> {
        if let Some(gate) = &mut self.admission {
            return gate.enrollment();
        }
        self.security
            .as_mut()
            .filter(|p| p.pending.is_none())?
            .enroll
            .as_mut()
    }
    pub(super) fn toggle_key(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.enrollment().filter(|f| f.qr.is_some()) {
            f.manual = !f.manual;
            cx.notify();
        }
    }
    pub(super) fn submit_code(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.enrollment() else {
            return;
        };
        let result = form.answer(cx);
        if let Some(g) = &mut self.admission {
            match result {
                Ok(code) => {
                    g.sending();
                    self.request(Command::Answer(Answer::Activate(code)));
                }
                Err(e) => self.setup_error(e, w, cx),
            }
        } else if let Some(p) = &mut self.security {
            match result {
                Ok(code) => self.access_run(Request::Activate(code), cx),
                Err(e) => p.issue = Some(e),
            }
        }
        cx.notify();
    }
}
