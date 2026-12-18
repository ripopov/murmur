//! Multiline edits use their own text buffer. Keep the ordinary draft intact.
use crate::{Murmur, markup::Markup, theme::icon};
use gpui_kit::{
    Entity, Focusable, KeystrokeEvent, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputEvent, Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{Attachment, Command, Post, Revision, RevisionResult};

pub struct Editor {
    post: Post,
    files: Vec<Attachment>,
    pub(crate) field: Entity<TextareaState>,
    pub(crate) link: Option<crate::composer::Link>,
    pub ticket: u64,
    conflict: Option<Post>,
    pub(crate) saving: bool,
    preview: bool,
    confirm: bool,
    error: &'static str,
}

impl Murmur {
    pub fn edit_post(&mut self, post: &Post, w: &mut Window, cx: &mut Context<Self>) {
        if self.tools.edit.is_some() {
            self.notice = "Finish or cancel the current edit first";
            cx.notify();
            return;
        }
        let field = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(1, 6)
                .submit_on_enter(true)
        });
        field.update(cx, |v, cx| {
            v.set_value(post.body.clone(), w, cx);
            let end = post.body.len();
            v.set_selected_range(end..end, cx);
            v.focus_handle(cx).focus(w, cx);
        });
        let id = self.composer.entity_id();
        cx.subscribe_in(&field, w, move |v, s, event: &InputEvent, w, cx| {
            v.in_chat(id, |v| {
                if v.tools.edit.as_ref().is_none_or(|e| e.field != *s) {
                    return;
                }
                if matches!(event, InputEvent::Change)
                    && let Some(editor) = &mut v.tools.edit
                {
                    editor.confirm = false;
                    editor.error = "";
                }
                if v.message_enter(true, event, w, cx) {
                    v.save_revision(false, w, cx);
                }
                cx.notify();
            });
        })
        .detach();
        self.tools.menu.clear();
        self.tools.ticket = self.tools.ticket.wrapping_add(1);
        self.tools.edit = Some(Editor {
            post: post.clone(),
            files: post.files.clone(),
            field,
            ticket: self.tools.ticket,
            conflict: None,
            saving: false,
            link: None,
            preview: false,
            confirm: false,
            error: "",
        });
        self.completion.clear();
        self.scroll.invalidate();
        cx.notify();
    }
    pub fn cancel_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tools.edit.as_ref().is_some_and(|e| e.saving) {
            return;
        }
        self.tools.edit = None;
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }
    fn save_revision(&mut self, confirmed: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.pasting(true) {
            self.notice = "Wait for the paste to finish";
            cx.notify();
            return;
        }
        let Some(e) = &mut self.tools.edit else {
            return;
        };
        if e.conflict.is_some() || e.saving {
            return;
        }
        let text = e.field.read(cx).value().to_string();
        let change = Revision::new(&e.post, &text, &e.files);
        if !change.changed() {
            self.cancel_edit(w, cx);
        } else if !self.config.fits(&e.post.wire(&text)) {
            e.error = "Edit exceeds the server limit";
        } else if text.trim().is_empty() && e.files.is_empty() && !confirmed {
            e.confirm = true;
        } else {
            e.error = "";
            let change = if confirmed && e.confirm {
                change.confirm_delete()
            } else {
                change
            };
            e.confirm = false;
            e.saving = true;
            e.field.update(cx, |s, cx| s.set_disabled(true, cx));
            let ticket = e.ticket;
            self.request(Command::Revise(ticket, change));
        }
        cx.notify();
    }
    pub fn revised(
        &mut self,
        ticket: u64,
        result: Result<RevisionResult, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editing = self.tools.edit.as_mut().filter(|e| e.ticket == ticket);
        if let Some(e) = editing {
            e.saving = false;
            e.field.update(cx, |s, cx| s.set_disabled(false, cx));
            match &result {
                Ok(RevisionResult::Saved(_) | RevisionResult::Deleted(_)) => {
                    self.cancel_edit(w, cx);
                }
                Ok(RevisionResult::Conflict(p)) => e.conflict = Some(p.clone()),
                Err(msg) => e.error = msg,
            }
        }
        if let Ok(RevisionResult::Deleted(post)) = result {
            self.post_update(crate::Event::Deleted(post));
            return;
        }
        if let Ok(RevisionResult::Saved(p) | RevisionResult::Conflict(p)) = result {
            for row in &mut self.tools.feed.rows {
                if row.id == p.id {
                    row.clone_from(&p);
                }
            }
            if self.channel == p.channel {
                self.route_post(p);
                self.scroll.invalidate();
            }
        }
    }
    fn rebase(&mut self, discard: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.tools.edit
            && let Some(remote) = e.conflict.take()
        {
            e.files.clone_from(&remote.files);
            e.post = remote;
            e.field.update(cx, |s, cx| {
                if discard {
                    s.set_value(e.post.body.clone(), w, cx);
                }
                s.focus_handle(cx).focus(w, cx);
            });
            cx.notify();
        }
    }
    pub fn edit_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(editor) = &mut self.tools.edit else {
            return false;
        };
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if m.alt && !m.control && !m.shift && !m.platform && !editor.saving {
            match key {
                "k" | "l" if editor.conflict.is_some() => {
                    self.rebase(key == "l", w, cx);
                    return true;
                }
                "s" if editor.conflict.is_none() && !editor.confirm => {
                    self.save_revision(false, w, cx);
                    return true;
                }
                _ => {}
            }
        }
        if !editor.field.read(cx).focus_handle(cx).is_focused(w) {
            return false;
        }
        if key == "escape" && editor.confirm {
            editor.confirm = false;
        } else if key == "escape" {
            self.cancel_edit(w, cx);
        } else if m.control && m.shift && key == "p" {
            editor.preview = !editor.preview;
        } else if m.control
            && let Some(mark) = Markup::shortcut(key, m.shift, m.alt)
        {
            editor.field.update(cx, |s, cx| {
                if let Some(edit) = mark.edit(&s.value(), s.selected_range()) {
                    s.set_selected_range(edit.remove, cx);
                    s.replace(edit.text, w, cx);
                    s.set_selected_range(edit.select, cx);
                }
            });
        } else {
            return false;
        }
        true
    }
}
impl Editor {
    pub fn targets(&self, id: &str) -> bool {
        self.post.id == id
    }
    fn conflict(app: &Murmur, remote: &Post, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        v_flex()
            .p_2()
            .rounded_md()
            .gap_1()
            .bg(cx.theme().background)
            .child("Another client edited this message. Review the latest version before saving.")
            .child(
                div()
                    .max_h(px(100.))
                    .id("remote-body")
                    .overflow_y_scroll()
                    .child(remote.body.clone()),
            )
            .child(
                h_flex().gap_2().flex_wrap().children(
                    [(true, "Load latest"), (false, "Keep my text")]
                        .into_iter()
                        .map(|(discard, label)| {
                            Button::new(label)
                                .small()
                                .label(label)
                                .tooltip(if discard {
                                    "Load latest (Alt+L)"
                                } else {
                                    "Keep my text (Alt+K)"
                                })
                                .on_click(
                                    app.listen(cx, move |v, _, w, cx| v.rebase(discard, w, cx)),
                                )
                        }),
                ),
            )
    }
    fn attachments(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .flex_wrap()
            .children(self.files.iter().enumerate().map(|(i, f)| {
                let key = f.id.clone();
                Button::new(("remove-file", i))
                    .small()
                    .icon(I::X)
                    .label(f.name.clone())
                    .tooltip("Remove from message")
                    .on_click(app.listen(cx, move |v, _, _, cx| {
                        if let Some(e) = &mut v.tools.edit
                            && !e.saving
                        {
                            e.files.retain(|f| f.id != key);
                            cx.notify();
                        }
                    }))
            }))
    }
    pub fn render(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let preview = self.preview;
        let confirm = self.confirm;
        let text = self.field.read(cx).value();
        v_flex()
            .p_2()
            .gap_1()
            .text_sm()
            .rounded_lg()
            .bg(cx.theme().muted)
            .border_1()
            .border_color(cx.theme().primary)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        icon("preview-edit", I::Eye, "Preview (Ctrl+Shift+P)")
                            .small()
                            .when(preview, ButtonVariants::primary)
                            .on_click(app.listen(cx, |v, _, _, cx| {
                                if let Some(e) = &mut v.tools.edit {
                                    e.preview = !e.preview;
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        icon("edit-link", I::Link, "Edit or insert link (Ctrl+Alt+K)")
                            .small()
                            .on_click(app.listen(cx, |v, _, w, cx| {
                                v.prompt_link(true, true, w, cx);
                            })),
                    )
                    .child(div().flex_1().truncate().child(if confirm {
                        "Delete this message?"
                    } else {
                        "Editing message"
                    }))
                    .child(
                        Button::new("discard")
                            .small()
                            .ghost()
                            .label("Cancel")
                            .on_click(app.listen(cx, |v, _, w, cx| v.cancel_edit(w, cx))),
                    )
                    .child(
                        Button::new("apply")
                            .small()
                            .when(!confirm, |b| b.tooltip("Save changes (Alt+S)"))
                            .when_else(confirm, ButtonVariants::danger, ButtonVariants::primary)
                            .label(if confirm {
                                "Delete"
                            } else if self.saving {
                                "Saving…"
                            } else {
                                "Save"
                            })
                            .on_click(
                                app.listen(cx, move |v, _, w, cx| v.save_revision(confirm, w, cx)),
                            ),
                    ),
            )
            .when_some(self.conflict.as_ref(), |d, r| {
                d.child(Self::conflict(app, r, cx))
            })
            .when(preview, |d| {
                d.child(
                    div()
                        .id("edit-md")
                        .max_h(px(115.))
                        .overflow_y_scroll()
                        .child(app.markdown("edit-preview", &text, cx)),
                )
            })
            .when_some(self.link.as_ref(), |d, f| {
                d.child(app.link_form(f, true, cx))
            })
            .child(
                div()
                    .capture_action(
                        app.listen(cx, |v, _: &gpui_kit::base::input::Paste, w, cx| {
                            cx.stop_propagation();
                            v.paste_selection(true, false, w, cx);
                        }),
                    )
                    .child(Textarea::new(&self.field).aria_label("Edit message")),
            )
            .when(!self.files.is_empty(), |d| {
                d.child(self.attachments(app, cx))
            })
            .when(!self.error.is_empty(), |d| {
                d.child(div().text_color(cx.theme().danger).child(self.error))
            })
    }
}
impl Murmur {
    pub fn last_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let field = self.composer.read(cx);
        if !field.focus_handle(cx).is_focused(w) || self.tools.edit.is_some() {
            return false;
        }
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        // Linux reports the shifted symbol itself and drops Shift.
        let react = m.control
            && (matches!(key, "|" | "bar") || m.shift && matches!(key, "\\" | "backslash"));
        let empty = !self.state.quotes.contains_key(&self.slot())
            && field.value().is_empty()
            && self.state.files.get(&self.slot()).is_none_or(Vec::is_empty);
        let arrow = empty && !m.control && !m.alt && key == "up";
        if !react && !arrow {
            return false;
        }
        let own = (!m.shift && !react).then_some(self.me.as_str());
        if let Some(post) = self
            .timeline
            .last_message(&self.channel, &self.reply, own)
            .cloned()
        {
            if react {
                self.open_picker(Some(post.id), w, cx);
            } else if m.shift {
                if self.reply.is_empty() {
                    let root = if post.root.is_empty() {
                        post.id
                    } else {
                        post.root
                    };
                    self.open_thread(root, w, cx);
                } else {
                    return false;
                }
            } else {
                self.edit_post(&post, w, cx);
            }
            return true;
        }
        false
    }
}
