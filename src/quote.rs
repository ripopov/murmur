use crate::{Murmur, theme::icon};
use gpui_kit::{
    Focusable, FontWeight, MouseButton, SharedString, Window,
    assets::IconName as I,
    base::TextSelection,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
};
use murmur_core::{Command, Post, Profile, Quote};
impl Murmur {
    pub fn draft_length(&self, text: &str) -> usize {
        text.chars().count()
            + self
                .state
                .quotes
                .get(&self.slot())
                .map_or(0, |q| q.length())
    }
    pub fn locate(&mut self, id: &str, cx: &mut Context<Self>) {
        self.lookup_link(id, false, cx);
    }
    pub fn locate_thread(&mut self, id: &str, cx: &mut Context<Self>) {
        self.lookup_link(id, true, cx);
    }
    fn lookup_link(&mut self, id: &str, thread: bool, cx: &mut Context<Self>) {
        self.tools.ticket = self.tools.ticket.wrapping_add(1);
        self.tools.link = Some((self.tools.ticket, thread));
        self.request(Command::Locate(self.tools.ticket, id.into()));
        self.notice = "Opening message…";
        cx.notify();
    }
    pub fn located(
        &mut self,
        ticket: u64,
        result: Result<Box<Post>, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((pending, thread)) = self.tools.link else {
            return;
        };
        if pending != ticket {
            return;
        }
        self.tools.link = None;
        match result {
            Ok(p) if thread && p.root.is_empty() => {
                if !self.resolve_archive_post(&p, &p.id, w, cx) {
                    self.open_conversation(p.channel.clone(), p.id.clone(), w, cx);
                }
            }
            Ok(p) => self.reveal(&p, w, cx),
            Err(msg) => self.notice = msg,
        }
    }
    pub fn quote_card(
        &self,
        q: &Quote,
        key: &str,
        draft: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = q.id.clone();
        let card = SharedString::from(format!("quoted-{key}"));
        let target = SharedString::from(format!("quoted-target-{key}"));
        h_flex()
            .id(card)
            .min_w_0()
            .my_1()
            .gap_1()
            .py_1()
            .px_2()
            .rounded_md()
            .border_l_2()
            .border_color(cx.theme().primary)
            .bg(cx.theme().sidebar_accent.opacity(0.65))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .id(target)
                    .cursor_pointer()
                    .child(
                        h_flex()
                            .gap_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().primary)
                            .child(Icon::new(I::Reply).xsmall())
                            .child(div().truncate().child(q.author.clone())),
                    )
                    .child(div().text_sm().truncate().child(q.excerpt.clone()))
                    .on_click(self.listen(cx, move |v, _, _, cx| v.locate(&id, cx))),
            )
            .when(draft, |d| {
                d.child(
                    icon("cancel-quote", I::X, "Remove quote")
                        .small()
                        .on_click(self.listen(cx, |v, _, w, cx| {
                            v.state.quotes.remove(&v.slot());
                            v.draft_changed(&v.slot(), cx);
                            v.composer.read(cx).focus_handle(cx).focus(w, cx);
                            cx.notify();
                        })),
                )
            })
    }
    pub fn quote_button(&self, p: &Post, selected: Option<String>, cx: &Context<Self>) -> Button {
        let p = p.clone();
        let partial = selected.is_some();
        Button::new(if partial { "select-quote" } else { "quote" })
            .small()
            .label(if partial { "Quote selection" } else { "Quote" })
            .when(partial, ButtonVariants::primary)
            .on_click(self.listen(cx, move |v, _, w, cx| {
                v.quote_post(&p, selected.as_deref(), w, cx);
            }))
    }
    fn quote_post(
        &mut self,
        p: &Post,
        selected: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if p.channel != self.channel {
            return;
        }
        let author = self
            .contacts
            .people
            .get(&p.author)
            .map_or_else(String::new, Profile::display);
        let Some(q) = Quote::from_post(p, &author) else {
            return;
        };
        let slot = self.slot();
        if let Some(selected) = selected {
            let field = self.composer.read(cx);
            let at = field.selected_range().end;
            let draft = field.value();
            let Some((text, cursor)) = q.selection(selected, &draft, at) else {
                return;
            };
            if self.draft_length(&draft) + text.chars().count() > self.config.post_limit {
                self.notice = "Quote exceeds the message limit";
                cx.notify();
                return;
            }
            TextSelection::clear(w, cx);
            self.composer.update(cx, |field, cx| {
                field.set_selected_range(at..at, cx);
                field.replace(text, w, cx);
                field.set_selected_range(cursor..cursor, cx);
            });
        } else {
            self.state.quotes.insert(slot, Box::new(q));
        }
        self.tools.menu.clear();
        self.tools.selection = None;
        self.scroll.invalidate();
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        self.save(cx);
        self.draft_changed(&self.slot(), cx);
        cx.notify();
    }
    pub fn selectable_body(&self, p: &Post, cx: &Context<Self>) -> impl IntoElement + use<> {
        let start = p.id.clone();
        let end = p.id.clone();
        let selection = self.tools.selection.as_ref().filter(|(id, _)| *id == p.id);
        v_flex()
            .child(div().child(self.body(p, cx)).when(p.ordinary(), |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    self.listen(cx, move |v, _, _, _| {
                        v.tools.drag.clone_from(&start);
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    self.listen(cx, move |v, _, w, cx| {
                        let source = std::mem::take(&mut v.tools.drag);
                        // GPUI appends a paragraph delimiter to a partial run.
                        let mut text = TextSelection::selected_text(w, cx);
                        if text.ends_with('\n') {
                            text.pop();
                        }
                        let item =
                            (!text.trim().is_empty() && source == end).then_some((source, text));
                        if v.tools.selection != item {
                            v.tools.selection = item;
                            v.scroll.invalidate();
                            cx.notify();
                        }
                    }),
                )
            }))
            .when_some(selection, |d, (_, text)| {
                d.child(
                    h_flex()
                        .gap_1()
                        .my_1()
                        .child(self.quote_button(p, Some(text.clone()), cx))
                        .child(
                            icon("close-selection", I::X, "Clear selection")
                                .small()
                                .on_click(self.listen(cx, |v, _, w, cx| {
                                    v.tools.selection = None;
                                    TextSelection::clear(w, cx);
                                    v.scroll.invalidate();
                                    cx.notify();
                                })),
                        ),
                )
            })
    }
}
