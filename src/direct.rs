use crate::Murmur;
use gpui_kit::{Context, Window};
use murmur_core::{Directory, direct::Write};

impl Murmur {
    pub fn sort_directs(&mut self) {
        self.directs.arrange(&self.me, &mut self.browser.members);
    }
    pub fn hide_direct(&mut self, id: &str) {
        if let Some(member) = self.browser.members.get(id)
            && let Some(request) = self.directs.close(&self.me, id, member)
        {
            self.request(request);
        }
    }
    pub fn show_direct(&mut self, id: &str, activity: Option<i64>) {
        if let Some(member) = self.browser.members.get(id)
            && member.direct()
            && member.peer != self.me
            && activity.is_none_or(|t| t > member.last_post)
        {
            let time = activity.unwrap_or_else(|| jiff::Timestamp::now().as_millisecond());
            if let Some(request) = self.directs.reveal(&self.me, id, member, time) {
                self.request(request);
            }
            self.sort_directs();
        }
    }
    pub fn direct_changed(
        &mut self,
        write: &Write,
        result: Result<(), &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (closed, reopen) = self.directs.finish(write, result.is_ok());
        self.sort_directs();
        if let Some(request) = reopen {
            self.request(request);
        } else if let Err(message) = result {
            self.notice = message;
        } else if closed {
            if self
                .browser
                .members
                .get(&write.channel)
                .is_some_and(|m| m.favorite)
            {
                self.directory(Directory::Favorite(write.channel.clone(), false, true));
            }
            if self.channel == write.channel
                && let Some(room) = self
                    .channels
                    .iter()
                    .filter(|r| self.browser.members.get(&r.id).is_some_and(|m| !m.direct()))
                    .min_by_key(|r| r.slug != "town-square")
                    .cloned()
            {
                self.navigate(&room, false, w, cx);
            }
        }
        cx.notify();
    }
    pub fn close_shortcut(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self
            .browser
            .members
            .get(&self.channel)
            .is_some_and(|m| m.direct() && m.peer != self.me)
        {
            if self.reply.is_empty() {
                self.hide_direct(&self.channel.clone());
                self.completion.clear();
                self.composer
                    .update(cx, |field, cx| field.set_value("", w, cx));
                self.save(cx);
            } else {
                self.notice = "Close the conversation from its main view";
            }
        }
    }
}
