use crate::{
    Murmur,
    markup::{self, Edit, Markup, SendKey},
    theme::icon,
};
use gpui_kit::{
    Focusable, KeystrokeEvent, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputEvent, Textarea},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::Feature;

mod clipboard;
mod links;
mod standard;
pub use links::Link;
#[derive(Default)]
pub struct Formatting {
    preview: bool,
    link: Option<Link>,
    pasting: Option<(murmur_core::transfer::Id, bool)>,
}
const TOOLS: [(I, &str, Markup); 9] = [
    (I::Bold, "Bold (Ctrl+B)", Markup::Bold),
    (I::Italic, "Italic (Ctrl+I)", Markup::Italic),
    (
        I::Strikethrough,
        "Strikethrough (Ctrl+Shift+X)",
        Markup::Strike,
    ),
    (I::Heading3, "Heading", Markup::Heading),
    (I::List, "Bulleted list", Markup::Bullets),
    (I::ListOrdered, "Numbered list", Markup::Numbered),
    (I::Quote, "Quote", Markup::Quote),
    (I::Code, "Inline code (Ctrl+Alt+C)", Markup::Inline),
    (I::SquareCode, "Code block (Ctrl+Shift+C)", Markup::Fence),
];
impl Murmur {
    pub fn pasting(&self, editing: bool) -> bool {
        self.formatting
            .pasting
            .is_some_and(|(_, edit)| edit == editing)
    }

    // Kit intentionally omits InputEvent::Change on programmatic resets.
    // Recheck the new buffer without sending typing events or saving it as an edit.
    pub fn reset_composer(&mut self, text: String, w: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |field, cx| {
            let end = text.len();
            field.set_value(text, w, cx);
            field.set_selected_range(end..end, cx);
        });
        self.proofread(true, cx);
    }

    // GPUI Kit inserts Shift+Enter itself. Let ordinary Enter reach this
    // handler in every pane so changing the account setting applies at once.
    pub(crate) fn message_enter(
        &mut self,
        editing: bool,
        event: &InputEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let InputEvent::PressEnter {
            shift: false,
            secondary,
        } = event
        else {
            return false;
        };
        let Some(field) = self.message_field(editing) else {
            return false;
        };
        let s = field.read(cx);
        let text = s.value();
        let selection = s.selected_range();
        let (edit, send) = match self.state.compose.enter(&text, s.cursor(), *secondary) {
            markup::Enter::Newline => (Edit::replace(selection, "\n".into()), false),
            markup::Enter::Send => return true,
            markup::Enter::Close(end) => (Edit::replace(text.len()..text.len(), end), true),
        };
        self.apply_message_edit(editing, edit, w, cx);
        send
    }
    pub fn apply_edit(&mut self, edit: Edit, w: &mut Window, cx: &mut Context<Self>) {
        self.apply_message_edit(false, edit, w, cx);
    }

    pub(crate) fn apply_message_edit(
        &mut self,
        editing: bool,
        edit: Edit,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.message_field(editing) else {
            return;
        };
        field.update(cx, |v, cx| {
            v.set_selected_range(edit.remove, cx);
            v.replace(edit.text, w, cx);
            v.set_selected_range(edit.select, cx);
            v.focus_handle(cx).focus(w, cx);
        });
        if !editing {
            self.save(cx);
        }
        cx.notify();
    }
    fn format(&mut self, code: Markup, w: &mut Window, cx: &mut Context<Self>) {
        let field = self.composer.read(cx);
        if let Some(edit) = code.edit(&field.value(), field.selected_range()) {
            self.apply_edit(edit, w, cx);
        }
    }
    fn toolbar_visible(&mut self, show: bool) {
        self.state.compose.toolbar = show;
        if !show {
            self.formatting = Formatting::default();
        }
        self.persist();
    }
    pub fn composer_shortcut(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.in_window()
            && (self.drafts.open
                || self.inbox.open
                || self.contacts.open()
                || self.tools.feed.query.is_some())
        {
            return false;
        }
        if self.paste_key(e, w, cx)
            || self.link_key(e, w, cx)
            || self.edit_key(e, w, cx)
            || self.spelling_key(e, w, cx)
            || self.picker_key(e, w, cx)
            || self.completion_key(e, w, cx)
            || self.last_key(e, w, cx)
        {
            return true;
        }
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if key == "u"
            && m.control
            && !m.shift
            && !m.alt
            && !self.channel.is_empty()
            && self.tools.edit.is_none()
        {
            self.choose_files(cx);
            return true;
        }
        if key == "escape" && self.formatting.preview {
            self.formatting = Formatting::default();
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
            return true;
        }
        if !self.composer.read(cx).focus_handle(cx).is_focused(w) {
            return false;
        }
        if !m.control {
            return false;
        }
        if let Some(code) = Markup::shortcut(key, m.shift, m.alt) {
            self.format(code, w, cx);
        } else {
            match key {
                "up" | "down" if !m.alt => self.toolbar_visible(key == "up"),
                "p" if m.shift => self.formatting.preview = !self.formatting.preview,
                _ => return false,
            }
        }
        true
    }
    fn paste_buttons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex().gap_1().children(
            [
                (I::ClipboardPaste, "Paste with formatting (Ctrl+V)", false),
                (I::ClipboardType, "Paste as plain text (Ctrl+Shift+V)", true),
            ]
            .into_iter()
            .map(|(glyph, label, plain)| {
                icon(label, glyph, label)
                    .small()
                    .on_click(self.listen(cx, move |v, _, w, cx| {
                        v.composer.read(cx).focus_handle(cx).focus(w, cx);
                        v.paste_selection(false, plain, w, cx);
                    }))
            }),
        )
    }
    fn message_input(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex_1()
            .min_w_0()
            .capture_action(
                self.listen(cx, |v, _: &gpui_kit::base::input::Paste, w, cx| {
                    cx.stop_propagation();
                    v.paste_selection(false, false, w, cx);
                }),
            )
            .on_action(self.listen(cx, Self::spelling_action))
            .child(
                Textarea::new(&self.composer)
                    .map(|field| {
                        let (family, size) = crate::theme::fonts::chat(cx);
                        field.font_family(family).text_size(size)
                    })
                    .context_menu(self.spelling_menu(cx))
                    .appearance(false)
                    .bordered(false)
                    .aria_label(if self.reply.is_empty() {
                        "Write a message"
                    } else {
                        "Reply to thread"
                    }),
            )
    }
    fn emoji_button(&self, cx: &Context<Self>) -> Button {
        icon(
            "insert-emoji",
            I::FaceSlightlySmiling,
            "Emoji (Ctrl+Shift+E)",
        )
        .on_click(self.listen(cx, |v, _, w, cx| v.open_picker(None, w, cx)))
    }
    fn send_button(&self, cx: &Context<Self>) -> Button {
        icon(
            "send",
            I::SendHorizontal,
            match self.state.compose.send_key {
                SendKey::CtrlEnter => "Send (Ctrl+Enter)",
                SendKey::CodeBlocks => "Send (Enter, Ctrl+Enter inside code blocks)",
                SendKey::Enter => "Send (Enter)",
            },
        )
        .primary()
        .on_click(self.listen(cx, |v, _, w, cx| v.submit(w, cx)))
    }
    fn insert_link_button(&self, cx: &Context<Self>) -> Button {
        icon("link", I::Link, "Insert link (Ctrl+Alt+K)")
            .small()
            .on_click(self.listen(cx, |v, _, w, cx| {
                v.prompt_link(false, true, w, cx);
            }))
    }
    fn preview_button(&self, cx: &Context<Self>) -> Button {
        icon("preview-compose", I::Eye, "Preview (Ctrl+Shift+P)")
            .small()
            .when(self.formatting.preview, ButtonVariants::primary)
            .on_click(self.listen(cx, |v, _, _, cx| {
                v.formatting.preview = !v.formatting.preview;
                v.formatting.link = None;
                cx.notify();
            }))
    }
    fn burn_button(cx: &Context<Self>) -> Button {
        icon("disappearing", I::Flame, "Burn on read (Ctrl+Alt+R)")
            .on_click(cx.listener(|v, _, w, cx| v.compose_burn(w, cx)))
    }
    fn format_toolbar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let label = match self.state.compose.send_key {
            SendKey::CtrlEnter => "Ctrl+Enter",
            SendKey::CodeBlocks => "Code blocks",
            SendKey::Enter => "Enter",
        };
        let pinned = self.state.compose.pinned;
        h_flex()
            .gap_1()
            .flex_wrap()
            .border_b_1()
            .border_color(cx.theme().border)
            .pb_1()
            .children(
                TOOLS
                    .into_iter()
                    .enumerate()
                    .map(|(i, (glyph, name, code))| {
                        icon(("format", i), glyph, name)
                            .small()
                            .on_click(self.listen(cx, move |v, _, w, cx| v.format(code, w, cx)))
                    }),
            )
            .child(self.insert_link_button(cx))
            .child(self.preview_button(cx))
            .child(
                icon("spelling", I::SpellCheck, "Check spelling (F7)")
                    .small()
                    .on_click(self.listen(cx, |v, _, w, cx| v.open_spelling(false, w, cx))),
            )
            .child(self.paste_buttons(cx))
            .child(div().flex_1())
            .child(
                icon(
                    "ctrl-enter",
                    I::CornerDownLeft,
                    "Cycle send key: Enter, Ctrl+Enter or Ctrl+Enter only in code blocks",
                )
                .small()
                .label(label)
                .on_click(self.listen(cx, |v, _, w, cx| {
                    v.state.compose.cycle_send_key();
                    v.composer.read(cx).focus_handle(cx).focus(w, cx);
                    v.persist();
                    cx.notify();
                })),
            )
            .child(
                icon("pin-toolbar", I::Pin, "Keep toolbar open after sending")
                    .small()
                    .when(pinned, ButtonVariants::primary)
                    .on_click(self.listen(cx, |v, _, _, cx| {
                        v.state.compose.pinned = !v.state.compose.pinned;
                        v.persist();
                        cx.notify();
                    })),
            )
    }
    fn compose_line(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let recording = self.can_record(cx);
        h_flex()
            .gap_1()
            .when(self.config.enabled(Feature::Uploads), |d| {
                d.child(self.attach(cx))
            })
            .child(
                icon("formatting", I::Type, "Formatting (Ctrl+Up)")
                    .when(self.state.compose.toolbar, ButtonVariants::primary)
                    .on_click(self.listen(cx, |v, _, w, cx| {
                        v.toolbar_visible(!v.state.compose.toolbar);
                        v.composer.read(cx).focus_handle(cx).focus(w, cx);
                        cx.notify();
                    })),
            )
            .when(self.can_burn(), |d| d.child(Self::burn_button(cx)))
            .when(
                self.reply.is_empty()
                    && (self.config.enabled(Feature::Priority) || self.priority().active()),
                |d| d.child(self.priority_button(cx)),
            )
            .child(self.message_input(cx))
            .when(self.config.enabled(Feature::EmojiPicker), |d| {
                d.child(self.emoji_button(cx))
            })
            .when(self.config.enabled(Feature::Scheduled), |d| {
                d.child(self.schedule_button(cx))
            })
            .when(recording, |d| d.child(self.microphone(cx)))
            .when(!recording, |d| d.child(self.send_button(cx)))
    }
    pub fn composer_bar(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let recording = self.voice.as_ref().is_some_and(|r| r.slot == self.slot());
        let body = self.composer.read(cx).value();
        let length = self.draft_length(&body);
        let limit = self.config.post_limit;
        v_flex()
            .mx_4()
            .mb_3()
            .when(compact && !self.frame.standard, Styled::mx_2)
            .gap_1()
            .flex_shrink_0()
            .rounded_lg()
            .bg(cx.theme().muted)
            .border_1()
            .border_color(cx.theme().input)
            .p_1()
            .when(self.frame.standard, |d| {
                d.mx_4()
                    .when(self.frame.pane > 520., Styled::mx_6)
                    .rounded_md()
                    .bg(cx.theme().background)
                    .p_2()
                    .mb_0()
            })
            .when_some(self.state.quotes.get(&self.slot()), |d, q| {
                d.child(self.quote_card(q, "composing", true, cx))
            })
            .when(self.tools.priority, |d| d.child(self.priority_bar(cx)))
            .when(!self.tools.priority && self.priority().active(), |d| {
                d.child(
                    h_flex()
                        .px_1()
                        .gap_1()
                        .child(Self::priority_tag(self.priority(), cx))
                        .child(
                            icon("clear-priority", I::X, "Remove priority and notifications")
                                .xsmall()
                                .on_click(self.listen(cx, |v, _, w, cx| {
                                    v.set_priority(murmur_core::Priority::default(), true, w, cx);
                                })),
                        ),
                )
            })
            .when(self.formatting.preview, |d| {
                d.child(
                    div()
                        .id("markdown-preview")
                        .px_2()
                        .py_2()
                        .rounded_md()
                        .bg(cx.theme().background)
                        .max_h(px(if compact { 108. } else { 190. }))
                        .overflow_y_scroll()
                        .child(self.markdown("preview-text", &body, cx)),
                )
            })
            .when_some(self.formatting.link.as_ref(), |d, f| {
                d.child(self.link_form(f, false, cx))
            })
            .when(self.state.compose.toolbar, |d| {
                d.child(self.format_toolbar(cx))
            })
            .children(self.spelling_panel(cx))
            .child(self.command_result(cx))
            .child(self.completion_list(compact, cx))
            .when(recording, |d| d.child(self.recording_bar(cx)))
            .when(!recording, |d| {
                if self.frame.standard {
                    d.child(self.standard_compose(cx))
                } else {
                    d.child(self.compose_line(cx))
                }
            })
            .when(length.saturating_add(100) >= limit, |d| {
                d.child(
                    div()
                        .px_2()
                        .text_xs()
                        .text_color(if length > limit {
                            cx.theme().danger
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(format!("{length} / {limit} characters")),
                )
            })
    }
}
