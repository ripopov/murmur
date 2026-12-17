//! This view is outside all account content. Only a response to the current
//! server requirement is accepted by the login worker.
use super::{
    Murmur,
    factor::Enrollment,
    view::{hint, label},
};
use gpui_kit::{
    Context, FocusHandle, KeystrokeEvent, ScrollHandle, Window,
    component::{
        ActiveTheme, Disableable,
        button::{Button, ButtonVariants},
        h_flex,
        text::TextView,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Command,
    security::{Requirement, Terms},
};
use std::sync::Arc;

enum Step {
    Factor(Enrollment),
    Review(Terms),
}
pub struct Gate {
    step: Step,
    busy: bool,
    issue: Option<&'static str>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl Gate {
    pub fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        match &self.step {
            Step::Factor(form) => form.focus(w, cx),
            Step::Review(_) => self.focus.focus(w, cx),
        }
    }
    pub(super) const fn enrollment(&mut self) -> Option<&mut Enrollment> {
        if self.busy {
            return None;
        }
        if let Step::Factor(f) = &mut self.step {
            Some(f)
        } else {
            None
        }
    }
    pub(super) const fn sending(&mut self) {
        self.busy = true;
        self.issue = None;
    }
    fn scroll_by(&self, delta: f32) {
        let mut offset = self.scroll.offset();
        offset.y = (offset.y + px(delta)).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(offset);
    }
    fn terms(&self, doc: &Terms, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .min_h_0()
            .gap_4()
            .child(label("Review the terms of service"))
            .child(
                div()
                    .id("current-terms")
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .p_3()
                    .child(
                        TextView::markdown("published-terms", doc.text.clone())
                            .selectable(true)
                            .image_source(|_| gpui_kit::ImageSource::Custom(Arc::new(|_, _| None)))
                            .on_link_click(|url, _, _, cx| {
                                if url.starts_with("https://") || url.starts_with("http://") {
                                    cx.open_url(url);
                                }
                            }),
                    ),
            )
            .child(
                h_flex()
                    .justify_end()
                    .flex_wrap()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        Button::new("decline-terms")
                            .ghost()
                            .label("Decline and sign out")
                            .disabled(self.busy)
                            .tooltip("Decline and sign out (Alt+D)")
                            .on_click(cx.listener(|v, _, _, cx| v.decide(false, cx))),
                    )
                    .child(
                        Button::new("accept-terms")
                            .primary()
                            .label("Accept and continue")
                            .disabled(self.busy)
                            .tooltip("Accept and continue (Ctrl+Enter)")
                            .on_click(cx.listener(|v, _, _, cx| v.decide(true, cx))),
                    ),
            )
    }
    pub fn render(
        &self,
        app: &Murmur,
        compact: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .bg(cx.theme().sidebar)
            .items_center()
            .justify_center()
            .when(!compact, Styled::p_5)
            .child(
                v_flex()
                    .max_h_full()
                    .w_full()
                    .max_w(px(680.))
                    .rounded_lg()
                    .p_5()
                    .bg(cx.theme().background)
                    .gap_4()
                    .child(hint(app.host.clone(), cx))
                    .map(|r| match &self.step {
                        Step::Factor(form) => r.child(
                            v_flex()
                                .id("mandatory-setup")
                                .min_h_0()
                                .items_center()
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .child(form.render(true, self.busy, cx)),
                        ),
                        Step::Review(terms) => r.child(self.terms(terms, cx)),
                    })
                    .when_some(self.issue, |d, msg| {
                        d.child(div().text_sm().text_color(cx.theme().danger).child(msg))
                    })
                    .when(self.busy, |d| {
                        d.child(hint("Checking with the server…", cx))
                    }),
            )
    }
}
impl Murmur {
    pub fn require(&mut self, required: Requirement, w: &mut Window, cx: &mut Context<Self>) {
        self.auth.clear_secrets(w, cx);
        let focus = cx.focus_handle();
        let changed = matches!(
            self.admission.as_ref().map(|g| &g.step),
            Some(Step::Review(_))
        );
        let step = match required {
            Requirement::Enroll(setup) => {
                Step::Factor(Enrollment::new(setup, self.foreground.get(), w, cx))
            }
            Requirement::Review(terms) => {
                if self.foreground.get() {
                    focus.focus(w, cx);
                }
                Step::Review(terms)
            }
        };
        self.admission = Some(Gate {
            step,
            busy: false,
            issue: changed.then_some("These terms have changed. Please review the latest version."),
            focus,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
    }
    pub fn setup_error(&mut self, msg: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(gate) = &mut self.admission {
            gate.issue = Some(msg);
            gate.busy = false;
            if let Some(form) = gate.enrollment() {
                form.clear(w, cx);
                if self.foreground.get() {
                    form.focus(w, cx);
                }
            }
            cx.notify();
        }
    }
    fn decide(&mut self, agree: bool, cx: &mut Context<Self>) {
        let Some(g) = self.admission.as_mut().filter(|g| !g.busy) else {
            return;
        };
        let Step::Review(doc) = &g.step else {
            return;
        };
        let answer = doc.decide(agree);
        g.sending();
        self.request(Command::Answer(answer));
        cx.notify();
    }
    pub fn setup_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(gate) = self.admission.as_ref().filter(|g| !g.busy) else {
            return;
        };
        let mods = e.keystroke.modifiers;
        let review = matches!(gate.step, Step::Review(_));
        match e.keystroke.key.as_str() {
            "escape" => self.cancel_login(w, cx),
            "enter" | "return" if mods.control && review => self.decide(true, cx),
            "d" if mods.alt && review => self.decide(false, cx),
            "pageup" => gate.scroll_by(320.),
            "pagedown" => gate.scroll_by(-320.),
            "up" if review => gate.scroll_by(34.),
            "down" if review => gate.scroll_by(-34.),
            "k" if mods.control && !review => self.toggle_key(cx),
            "s" if mods.control && !review => self.submit_code(w, cx),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
