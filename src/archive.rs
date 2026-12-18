//! The archive reader never replaces a live timeline, saves archive content to
//! the draft cache, marks a channel read or offers post mutation controls.
mod view;
use crate::{Murmur, history::sync_rows};
use gpui_kit::{
    Context, Focusable, FollowMode, KeystrokeEvent, ListAlignment, ListOffset, ListState, Window,
    px,
};
use murmur_core::{
    Directory, Event, Post,
    archive::{Reader, Reply, Source},
    manage::Scope,
};

#[derive(Clone, Copy)]
enum Move {
    Older,
    Newer,
    Latest,
    Reload,
}

pub struct Panel {
    reader: Reader,
    state: ListState,
    keys: Vec<String>,
    root: Option<String>,
    reposition: bool,
}
impl Panel {
    pub fn rows(&self) -> &[Post] {
        self.reader.rows()
    }
    fn sync(&mut self) {
        sync_rows(&self.state, &mut self.keys, self.reader.rows());
        self.state.remeasure();
        if self.reposition {
            if let Some(i) = self
                .reader
                .rows()
                .iter()
                .position(|p| p.id == self.reader.focus())
            {
                self.state.pause_following_tail();
                self.state.scroll_to(ListOffset {
                    item_ix: i,
                    offset_in_item: px(0.),
                });
            } else {
                self.state.set_follow_mode(FollowMode::Tail);
            }
            self.reposition = false;
        }
    }
}

impl Murmur {
    pub fn resolve_archive_post(
        &mut self,
        post: &Post,
        root: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.browser.members.contains_key(&post.channel) {
            self.dismiss_archive();
            return false;
        }
        self.archive_open(
            Source::Room(post.channel.clone()),
            post.id.clone(),
            Some(root.into()),
            w,
            cx,
        );
        true
    }
    pub fn archive_address(&mut self, slug: String, w: &mut Window, cx: &mut Context<Self>) {
        self.archive_open(
            Source::Address {
                team: self.team.clone(),
                slug,
            },
            String::new(),
            None,
            w,
            cx,
        );
    }
    pub fn read_archive(&mut self, room: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.archive_open(Source::Room(room.into()), String::new(), None, w, cx);
    }
    fn archive_open(
        &mut self,
        source: Source,
        post: String,
        root: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save(cx);
        self.stop_playback();
        self.cancel_recording();
        self.leave_typing();
        self.gallery.close();
        self.preview = None;
        self.preview_id.clear();
        self.picker = None;
        self.completion.clear();
        self.chat_picker = None;
        self.discovery = None;
        self.browser.panel = false;
        self.notice = "";
        w.blur(cx);
        let mut reader = Reader::new(source, post);
        self.request(reader.reload());
        self.archive = Some(Panel {
            reader,
            root,
            keys: vec![],
            state: ListState::new(0, ListAlignment::Bottom, px(300.)),
            reposition: true,
        });
        cx.notify();
    }
    pub fn dismiss_archive(&mut self) {
        if self.archive.take().is_some() {
            self.gallery.close();
            self.stop_playback();
            self.preview_id.clear();
            self.preview = None;
        }
    }
    fn archive_back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_archive();
        if self.manage.is_none() {
            if self.tools.feed.query.is_some() {
                self.search.read(cx).focus_handle(cx).focus(w, cx);
            } else if !self.channel.is_empty() {
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
        }
        cx.notify();
    }
    fn archive_details(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self
            .archive
            .as_ref()
            .and_then(|p| p.reader.topic())
            .map(|t| t.item.id.clone())
        {
            self.dismiss_archive();
            self.inspect_room(&id, w, cx);
        }
    }
    fn archive_move(&mut self, action: Move, cx: &mut Context<Self>) {
        let Some(p) = self.archive.as_mut().filter(|p| !p.reader.loading()) else {
            return;
        };
        let cmd = match action {
            Move::Older => p.reader.page(false),
            Move::Newer => p.reader.page(true),
            Move::Latest => Some(p.reader.latest()),
            Move::Reload => Some(p.reader.reload()),
        };
        if let Some(cmd) = cmd {
            p.reposition = matches!(action, Move::Latest | Move::Reload);
            if !p.reposition {
                p.state.pause_following_tail();
            }
            self.request(cmd);
            cx.notify();
        }
    }
    fn archive_jump(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(panel) = self.archive.as_mut() {
            panel.reposition = true;
            let cmd = panel.reader.jump(id.into());
            self.request(cmd);
            cx.notify();
        }
    }
    pub fn archive_response(&mut self, reply: Reply, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.archive.as_mut() else {
            return;
        };
        if !p.reader.accept(reply) {
            return;
        }
        if let Some(topic) = p.reader.topic().filter(|t| !t.archived) {
            let room = topic.item.clone();
            let team = topic.team.clone();
            let post = p.reader.focus().to_owned();
            let thread = p.root.clone();
            self.dismiss_archive();
            self.manage = None;
            if !self.teams.iter().any(|t| t.id == team) {
                self.notice = "This team is no longer available";
                return;
            }
            if self.team != team {
                self.team(team);
            }
            if let Some(thread) = thread {
                self.show_target(&room.id, &thread, &post, w, cx);
            } else if self.browser.members.contains_key(&room.id) {
                self.navigate(&room, false, w, cx);
            } else {
                self.offer_link(&room.slug, Directory::Browse(room.slug.clone()), w, cx);
            }
        } else {
            p.sync();
            let users = p
                .rows()
                .iter()
                .map(|r| r.author.clone())
                .collect::<Vec<_>>();
            if p.reader.failure().is_some() {
                self.gallery.clear();
                self.preview = None;
                self.preview_id.clear();
                self.stop_playback();
            } else {
                self.load_profiles(users, false);
            }
        }
        cx.notify();
    }
    pub fn archive_access(&mut self, scope: &Scope) {
        if self.archive.as_ref().is_some_and(|p| {
            if scope.team() {
                p.reader.team().is_none_or(|id| id == scope.id())
            } else {
                p.reader.room().is_none_or(|id| id == scope.id())
            }
        }) {
            self.dismiss_archive();
        }
    }
    pub fn archive_observe(&mut self, event: &Event, cx: &mut Context<Self>) {
        let Some(panel) = self.archive.as_mut() else {
            return;
        };
        match event {
            Event::SignedOut | Event::Expired(_) | Event::Disconnected(_) => self.dismiss_archive(),
            Event::Reconnected(true) => self.archive_move(Move::Reload, cx),
            Event::Preview(..) | Event::Profiles(_) | Event::Inline(..) => panel.state.remeasure(),
            Event::LiveEdit(p) | Event::Deleted(p)
                if panel.reader.changed(p, matches!(event, Event::Deleted(_))) =>
            {
                panel.sync();
            }
            _ => {}
        }
    }
    pub fn archive_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.archive.as_ref() else {
            return;
        };
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            "escape" => self.archive_back(w, cx),
            "f5" => self.archive_move(Move::Reload, cx),
            "r" if m.control => self.archive_move(Move::Reload, cx),
            "i" if m.control => self.archive_details(w, cx),
            "pageup" if m.control => self.archive_move(Move::Older, cx),
            "pagedown" if m.control => self.archive_move(Move::Newer, cx),
            "end" if m.control => self.archive_move(Move::Latest, cx),
            "pageup" => panel.state.scroll_by(px(-380.)),
            "pagedown" => panel.state.scroll_by(px(380.)),
            "up" => panel.state.scroll_by(px(-60.)),
            "down" => panel.state.scroll_by(px(60.)),
            "home" => panel.state.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            }),
            "end" => panel.state.scroll_to_end(),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}
