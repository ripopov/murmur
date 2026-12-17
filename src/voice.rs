//! A recording belongs to one empty composer. Discard its ticket before
//! changing conversations, leaving the account or losing window focus.
mod input;
mod view;

use crate::Murmur;
use gpui_kit::{Context, Focusable, Window};
use murmur_core::{Attachment, Command, Feature, transfer::Id, voice};
use std::{sync::mpsc::SyncSender, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Hold,
    Outside,
    Keyboard,
    Finalizing,
}

pub struct Recorder {
    pub slot: String,
    pub id: Id,
    stop: SyncSender<()>,
    mode: Mode,
    time: Duration,
    peaks: [u16; 16],
}
impl Murmur {
    pub fn can_record(&self, cx: &Context<Self>) -> bool {
        !self.channel.is_empty()
            && (self.in_window() || self.foreground.get())
            && self.config.enabled(Feature::Uploads)
            && !self.drafts.open
            && self.state.conflict(&self.slot()).is_none()
            && voice::offer(
                &self.composer.read(cx).value(),
                self.has_attachments(),
                self.tools.edit.is_some(),
                self.state
                    .pending(&self.channel)
                    .any(|p| p.root == self.reply && !p.failed),
            )
    }
    fn begin_recording(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        if self.voice.is_some() || !self.can_record(cx) || !w.is_window_active() {
            return;
        }
        self.stop_playback();
        let capture = match input::begin(self.config.max_file_size) {
            Ok(input) => input,
            Err(e) => {
                self.notice = e;
                cx.notify();
                return;
            }
        };
        let id = Id::new_v4();
        self.voice = Some(Recorder {
            mode,
            stop: capture.stop,
            id,
            slot: self.slot(),
            time: Duration::ZERO,
            peaks: [0; 16],
        });
        self.notice = "";
        self.completion.clear();
        w.blur(cx);
        let source = self.composer.entity_id();
        cx.spawn_in(w, async move |owner, cx| {
            while let Ok(update) = capture.updates.recv().await {
                if owner
                    .update_in(cx, |v, w, cx| {
                        v.in_chat(source, |v| v.recorded(id, update, w, cx))
                            .unwrap_or_default()
                    })
                    .ok()
                    != Some(true)
                {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }
    fn recorded(
        &mut self,
        id: Id,
        update: input::Update,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(recording) = &mut self.voice else {
            return false;
        };
        if recording.id != id {
            return false;
        }
        match update {
            input::Update::Meter(time, peak) => {
                recording.time = time;
                recording.peaks.rotate_left(1);
                recording.peaks[15] = peak;
                cx.notify();
                return true;
            }
            input::Update::Finished(Ok(clip)) if recording.mode != Mode::Outside => {
                recording.mode = Mode::Finalizing;
                self.request(Command::PrepareVoice(id, clip));
            }
            input::Update::Finished(result) => {
                self.voice = None;
                self.notice = result.err().unwrap_or("Recording discarded");
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
        }
        cx.notify();
        false
    }
    pub fn ready_recording(
        &mut self,
        id: Id,
        result: Result<Attachment, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(recording) = self.voice.take_if(|r| r.id == id) else {
            return;
        };
        if self.slot() != recording.slot || !w.is_window_active() || !self.can_record(cx) {
            self.notice = "The conversation changed. Recording discarded.";
        } else {
            self.composer.read(cx).focus_handle(cx).focus(w, cx);
            match result {
                Ok(clip) => {
                    self.state.files.insert(recording.slot, vec![clip]);
                    self.submit(w, cx);
                }
                Err(message) => self.notice = message,
            }
        }
        cx.notify();
    }
    pub fn cancel_recording(&mut self) {
        if self.voice.take().is_some() {
            self.notice = "Recording discarded";
        }
    }
    fn finish_recording(&mut self, send: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(recording) = &mut self.voice {
            if send {
                recording.mode = Mode::Finalizing;
                let _ = recording.stop.try_send(());
            } else {
                self.cancel_recording();
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
            cx.notify();
        }
    }
    pub fn voice_key(
        &mut self,
        e: &gpui_kit::KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let shortcut = key == "r" && m.control && m.shift;
        if let Some(recording) = &self.voice {
            if key == "escape" {
                self.finish_recording(false, w, cx);
            } else if recording.mode == Mode::Keyboard
                && (shortcut || matches!(key, "enter" | "return"))
            {
                self.finish_recording(true, w, cx);
            }
        } else if shortcut
            && self.composer.read(cx).focus_handle(cx).is_focused(w)
            && self.can_record(cx)
        {
            self.begin_recording(Mode::Keyboard, w, cx);
        } else {
            return false;
        }
        w.prevent_default();
        cx.stop_propagation();
        true
    }
}
