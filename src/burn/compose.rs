use super::{Murmur, view::duration};
use crate::theme::icon;
use gpui_kit::{
    Entity, Focusable, FontWeight, KeystrokeEvent, PathPromptOptions, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Command, Feature, Selection,
    burn::{Letter, Reply, Request},
    transfer::{Control, Id, Progress, Update},
};
use std::path::PathBuf;

pub struct Form {
    channel: String,
    text: Entity<TextareaState>,
    paths: Vec<PathBuf>,
    sending: Option<(Control, Progress)>,
    error: &'static str,
}

impl Drop for Form {
    fn drop(&mut self) {
        if let Some((c, _)) = &self.sending {
            let _ = c.cancel();
        }
    }
}

impl Form {
    pub(super) fn waiting(&self, id: Id) -> bool {
        self.sending.as_ref().is_some_and(|(c, _)| c.id() == id)
    }
    pub fn progress(&mut self, update: &Update) {
        if let Update::Progress(id, progress) = update
            && let Some((c, p)) = &mut self.sending
            && *id == c.id()
        {
            *p = *progress;
        }
    }
    fn status(&self) -> String {
        match self.sending.as_ref().map(|(_, p)| p) {
            Some(Progress::Bytes {
                index, count, sent, ..
            }) => format!("Uploading {} of {count} · {} KiB", index + 1, sent / 1024),
            Some(Progress::Finishing) => "Sending…".into(),
            Some(Progress::Queued | Progress::Connecting) => "Checking permissions…".into(),
            None => String::new(),
        }
    }
}

impl Murmur {
    pub fn can_burn(&self) -> bool {
        self.config.enabled(Feature::Burn)
            && !self.channel.is_empty()
            && self.reply.is_empty()
            && !self.panes.scoped
            && self.voice.is_none()
            && self.tools.edit.is_none()
            && self.browser.members.contains_key(&self.channel)
    }

    pub fn compose_burn(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_burn() {
            return;
        }
        self.save(cx);
        self.leave_typing();
        self.picker = None;
        self.completion.clear();
        let text = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(4, 9)
                .submit_on_enter(false)
                .placeholder("Write a disappearing message…")
        });
        text.read(cx).focus_handle(cx).focus(w, cx);
        self.burn.cover();
        self.burn.form = Some(Form {
            channel: self.channel.clone(),
            text,
            paths: vec![],
            sending: None,
            error: "",
        });
        cx.notify();
    }

    fn add_burn_file(&self, w: &Window, cx: &Context<Self>) {
        let Some(form) = self.burn.form.as_ref() else {
            return;
        };
        let identity = form.text.entity_id();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach to disappearing message".into()),
        });
        cx.spawn_in(w, async move |this, cx| {
            let reply = prompt.await;
            let _ = this.update_in(cx, |v, _, cx| {
                let Some(form) = v
                    .burn
                    .form
                    .as_mut()
                    .filter(|f| f.text.entity_id() == identity && f.sending.is_none())
                else {
                    return;
                };
                match reply {
                    Ok(Ok(Some(files))) if form.paths.len() + files.len() <= Selection::LIMIT => {
                        form.paths.extend(files);
                        form.error = "";
                    }
                    Ok(Ok(Some(_))) => form.error = Selection::TOO_MANY,
                    Ok(Ok(None)) => {}
                    _ => form.error = "Could not open the file picker",
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn send_burn(&mut self, cx: &mut Context<Self>) {
        if !self.can_burn() {
            return;
        }
        let Some(form) = self
            .burn
            .form
            .as_mut()
            .filter(|f| f.sending.is_none() && f.channel == self.channel)
        else {
            return;
        };
        let text = form.text.read(cx).value().to_string();
        if text.trim().is_empty() && form.paths.is_empty() {
            form.error = "Write a message or attach a file";
        } else if !self.config.fits(&text) {
            form.error = "Message exceeds the server limit";
        } else {
            let letter = Letter::new(form.channel.clone(), &self.me, text, form.paths.clone());
            let control = Control::default();
            form.sending = Some((control.clone(), Progress::Queued));
            form.error = "";
            self.request(Command::Burn(Request::Send(letter), control));
        }
        cx.notify();
    }

    fn close_burn(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((c, _)) = self.burn.form.as_ref().and_then(|f| f.sending.as_ref()) {
            let _ = c.cancel();
        } else {
            self.burn.form = None;
            if self.foreground.get() {
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn sent_burn(
        &mut self,
        reply: Result<Reply, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.burn.form.as_mut() else {
            return;
        };
        form.sending = None;
        match reply {
            Ok(Reply::Sent(p))
                if p.post.channel == self.channel && p.post.channel == form.channel =>
            {
                self.merge(&p.post.channel, vec![(*p.post).clone()]);
                if self.foreground.get() {
                    let id = p.post.id.clone();
                    self.burn.entries.entry(id).or_default().open = Some(p);
                }
                self.close_burn(w, cx);
                self.notice = "Disappearing message sent";
            }
            Err(msg) => form.error = msg,
            _ => form.error = "The conversation changed. Check delivery before retrying.",
        }
    }

    pub fn burn_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if self.burn.form.is_some() {
            match key {
                "escape" => self.close_burn(w, cx),
                "s" if m.control || m.alt => self.send_burn(cx),
                _ => {}
            }
            return true;
        }
        if self.burn.prompt.is_some() && key == "escape" {
            self.burn.prompt = None;
            self.scroll.invalidate();
            cx.notify();
            return true;
        }
        false
    }
}

impl Form {
    fn actions(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = self.sending.is_some();
        h_flex()
            .flex_wrap()
            .gap_2()
            .when(app.config.enabled(Feature::Uploads), |d| {
                d.child(
                    Button::new("attach-private")
                        .ghost()
                        .icon(I::Paperclip)
                        .label("Attach")
                        .disabled(busy || self.paths.len() >= Selection::LIMIT)
                        .on_click(cx.listener(|v, _, w, cx| v.add_burn_file(w, cx))),
                )
            })
            .child(div().flex_1())
            .child(
                Button::new("quit-private")
                    .ghost()
                    .label(if busy { "Cancel" } else { "Discard" })
                    .disabled(self.sending.as_ref().is_some_and(|(c, _)| !c.active()))
                    .on_click(cx.listener(|v, _, w, cx| v.close_burn(w, cx))),
            )
            .child(
                Button::new("send-private")
                    .primary()
                    .icon(I::Flame)
                    .label("Send")
                    .tooltip("Send disappearing message (Ctrl+S)")
                    .disabled(busy || !app.can_burn())
                    .on_click(cx.listener(|v, _, _, cx| v.send_burn(cx))),
            )
    }

    pub fn render(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let title = app
            .channels
            .iter()
            .find(|r| r.id == self.channel)
            .map_or_else(|| "Conversation".into(), |r| app.room_title(r));
        let duration = duration(app.config.burn_seconds.saturating_mul(1000));
        let busy = self.sending.is_some();
        v_flex().size_full().p_3().items_center().justify_center()
            .child(v_flex().w_full().max_w(px(580.)).max_h_full().id("disappearing-message")
                .overflow_y_scroll().rounded_lg().border_1().border_color(cx.theme().border)
                .bg(cx.theme().muted).p_5().gap_3()
                .child(h_flex().gap_2().text_lg().font_weight(FontWeight::SEMIBOLD)
                    .child(div().text_color(cx.theme().warning).child(Icon::new(I::Flame).size(px(21.))))
                    .child("Burn on read"))
                .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_sm().text_color(cx.theme().muted_foreground)
                    .child(format!("Each recipient has {duration} to read this message after opening it. Closing this editor discards the text and leaves your regular draft intact.")))
                .child(Textarea::new(&self.text).disabled(busy).aria_label("Disappearing message"))
                .children(self.paths.iter().enumerate().map(|(i,path)|{
                    h_flex().gap_2().text_sm().child(Icon::new(I::Paperclip).small())
                        .child(div().flex_1().min_w_0().truncate().child(path.file_name().unwrap_or_default().to_string_lossy().into_owned()))
                        .child(icon(("detach-private",i),I::X,"Remove attachment").disabled(busy)
                            .on_click(cx.listener(move |v,_,_,cx|{
                                if let Some(f)=v.burn.form.as_mut().filter(|f|f.sending.is_none()&&i<f.paths.len()){
                                    f.paths.remove(i);
                                }
                                cx.notify();
                            })))
                }))
                .when(busy,|d|d.child(div().text_sm().child(self.status())))
                .when(!self.error.is_empty(),|d|d.child(div().text_sm().text_color(cx.theme().danger).child(self.error)))
                .child(self.actions(app,cx)))
    }
}
