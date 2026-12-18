use super::{Murmur, Picker, input};
use gpui_kit::{
    AppContext, Entity, Focusable, FontWeight, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::discover::Creation;

pub(super) struct Editor {
    name: Entity<InputState>,
    slug: Entity<InputState>,
    purpose: Entity<TextareaState>,
    private: bool,
}
impl Editor {
    fn new(w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let name = input("For example, Product design", w, cx);
        let slug = input("Use the suggested address or enter your own", w, cx);
        let purpose = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(3, 5)
                .placeholder("What will people use this channel for?")
        });
        for field in [&name, &slug] {
            cx.subscribe(field, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
        }
        cx.subscribe(&purpose, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        name.read(cx).focus_handle(cx).focus(w, cx);
        Self {
            name,
            slug,
            purpose,
            private: false,
        }
    }
    fn fields(&self, cx: &Context<Murmur>) -> Creation {
        Creation {
            display: self.name.read(cx).value().trim().into(),
            slug: self.slug.read(cx).value().trim().into(),
            purpose: self.purpose.read(cx).value().trim().into(),
            private: self.private,
        }
    }
    fn visibility(&self, busy: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex().flex_wrap().gap_2().children(
            [(false, I::Hash, "Public"), (true, I::Lock, "Private")]
                .into_iter()
                .map(|(private, icon, label)| {
                    let selected = self.private == private;
                    Button::new(label)
                        .icon(icon)
                        .label(label)
                        .when(selected, ButtonVariants::primary)
                        .disabled(busy)
                        .tooltip("Change channel visibility (Alt+P)")
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if !selected {
                                v.channel_privacy(cx);
                            }
                        }))
                }),
        )
    }
    pub(super) fn render(&self, p: &Picker, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let fields = self.fields(cx);
        let addr = fields.address();
        let busy = p.pending.is_some();
        let muted = cx.theme().muted_foreground;
        let label = |s: &'static str| div().text_sm().font_weight(FontWeight::SEMIBOLD).child(s);
        let visibility = if self.private {
            "Only invited members can join."
        } else {
            "Anyone on this team can find and join this channel."
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .id("new-channel")
            .overflow_y_scroll()
            .gap_3()
            .p_5()
            .child(self.visibility(busy, cx))
            .child(div().text_sm().text_color(muted).child(visibility))
            .child(
                v_flex().gap_1().child(label("Display name")).child(
                    Input::new(&self.name)
                        .disabled(busy)
                        .aria_label("Channel display name"),
                ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(label("Channel address"))
                    .child(
                        Input::new(&self.slug)
                            .disabled(busy)
                            .aria_label("Channel address"),
                    )
                    .child(div().text_sm().text_color(muted).child(if addr.is_empty() {
                        "Use lowercase letters, digits, hyphens or underscores.".into()
                    } else {
                        format!("/channels/{addr}")
                    })),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .justify_between()
                            .child(label("Purpose · Optional"))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(format!("{} / 250", fields.purpose.chars().count())),
                            ),
                    )
                    .child(
                        Textarea::new(&self.purpose)
                            .disabled(busy)
                            .aria_label("Channel purpose"),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-create")
                            .ghost()
                            .disabled(busy)
                            .label("Cancel")
                            .on_click(cx.listener(|v, _, w, cx| v.close_creation(w, cx))),
                    )
                    .child(
                        Button::new("confirm-create")
                            .primary()
                            .label("Create channel")
                            .disabled(busy)
                            .tooltip("Create channel (Ctrl+Enter)")
                            .on_click(cx.listener(|v, _, _, cx| v.create_channel(cx))),
                    ),
            )
    }
}

impl Murmur {
    pub(super) fn edit_creation(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.discovery.as_mut().filter(|p| p.interactive()) {
            p.issue = None;
            p.editor = Some(Editor::new(w, cx));
            cx.notify();
        }
    }
    pub(super) fn close_creation(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.discovery.as_mut().filter(|p| p.pending.is_none()) {
            p.editor = None;
            p.issue = None;
            p.focus(w, cx);
            cx.notify();
        }
    }
    pub(super) fn channel_privacy(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self
            .discovery
            .as_mut()
            .filter(|p| p.pending.is_none())
            .and_then(|p| p.editor.as_mut())
        {
            editor.private = !editor.private;
            cx.notify();
        }
    }
    pub(super) fn create_channel(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &self.discovery
            && let Some(editor) = &p.editor
        {
            self.discover_write(p.public.create(editor.fields(cx)), cx);
        }
    }
}
