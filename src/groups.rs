//! User groups are account-wide. Each open directory owns its current request,
//! including the server snapshot on which an edit was based.
mod actions;
mod view;
pub use view::identity;

use crate::{Murmur, input};
use gpui_kit::{
    Context, Entity, Focusable, KeystrokeEvent, Task, Window,
    component::input::{InputEvent, InputState},
};
use murmur_core::{
    Command, Feature,
    groups::{Details, Fields, Filter, Group, Page, People, Reply, Request},
    transfer::Id,
};
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Browse,
    View,
    Edit,
    Create,
    Add,
}
#[derive(Clone)]
enum Confirm {
    Archive,
    Restore,
    Remove(String, String),
    Leave,
    Discard,
}
struct Pending {
    id: Id,
    writing: bool,
}

pub struct Panel {
    mode: Mode,
    filter: Filter,
    page: u32,
    search: Entity<InputState>,
    title: Entity<InputState>,
    handle: Entity<InputState>,
    description: Entity<InputState>,
    groups: Page,
    details: Option<Details>,
    target: String,
    people: People,
    selected: BTreeMap<String, String>,
    pending: Option<Pending>,
    debounce: Option<Task<()>>,
    confirm: Option<Confirm>,
    issue: Option<&'static str>,
    note: Option<&'static str>,
    dirty: bool,
}
impl Panel {
    fn new(w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        let search = input("Search by name or @mention", w, cx);
        let title = input("Group name", w, cx);
        let handle = input("group-name", w, cx);
        let description = input("What does this group do?", w, cx);
        for field in [&search, &title, &handle, &description] {
            cx.subscribe(field, |v, source, e: &InputEvent, cx| {
                let Some(f) = &mut v.groups else {
                    return;
                };
                if f.writing() || f.confirm.is_some() {
                    return;
                }
                if source == f.search {
                    match e {
                        InputEvent::PressEnter { .. } => v.group_page(0, cx),
                        InputEvent::Change => {
                            f.issue = None;
                            f.pending = None;
                            f.people = People::default();
                            f.groups.rows.clear();
                            f.note = None;
                            let id = source.entity_id();
                            f.debounce = Some(cx.spawn(async move |this, cx| {
                                cx.background_executor()
                                    .timer(Duration::from_millis(220))
                                    .await;
                                let _ = this.update(cx, |v, cx| {
                                    if v.groups
                                        .as_ref()
                                        .is_some_and(|p| p.search.entity_id() == id)
                                    {
                                        v.group_page(0, cx);
                                    }
                                });
                            }));
                        }
                        _ => {}
                    }
                } else if matches!(e, InputEvent::Change) {
                    f.dirty = true;
                    f.issue = None;
                }
                cx.notify();
            })
            .detach();
        }
        Self {
            mode: Mode::Browse,
            filter: Filter::Active,
            page: 0,
            search,
            title,
            handle,
            description,
            groups: Page::default(),
            details: None,
            target: String::new(),
            people: People::default(),
            selected: BTreeMap::new(),
            pending: None,
            debounce: None,
            confirm: None,
            issue: None,
            note: None,
            dirty: false,
        }
    }

    fn writing(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| p.writing)
    }
    fn group(&self) -> Option<&Group> {
        self.details.as_ref().map(|d| &d.group)
    }
    fn focus(&self, w: &mut Window, cx: &mut Context<Murmur>) {
        let field = if matches!(self.mode, Mode::Create | Mode::Edit) {
            &self.title
        } else {
            &self.search
        };
        field.read(cx).focus_handle(cx).focus(w, cx);
    }
    fn reset(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Murmur>) {
        self.pending = None;
        self.debounce = None;
        self.issue = None;
        self.note = None;
        self.confirm = None;
        self.selected.clear();
        self.people = People::default();
        self.mode = mode;
        self.page = 0;
        self.dirty = false;
        self.search.update(cx, |s, cx| {
            s.set_value("", w, cx);
            s.set_placeholder(
                match mode {
                    Mode::View => "Find a member",
                    Mode::Add | Mode::Create => "Find people by name or username",
                    _ => "Search by name or @mention",
                },
                w,
                cx,
            );
        });
    }

    fn input(&self, cx: &Context<Murmur>) -> Fields {
        let handle = self.handle.read(cx).value();
        Fields {
            display: self.title.read(cx).value().trim().to_owned(),
            name: handle
                .trim()
                .strip_prefix('@')
                .unwrap_or_else(|| handle.trim())
                .to_owned(),
            description: self.description.read(cx).value().trim().to_owned(),
        }
    }
}

impl Murmur {
    pub fn groups_enabled(&self) -> bool {
        self.config.enabled(Feature::GroupMentions)
    }
    pub fn open_groups(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.config.enabled(Feature::GroupMentions) || self.groups.is_some() {
            return;
        }
        self.leave_typing();
        self.browser.popup = crate::sidebar::Popup::None;
        let f = Panel::new(w, cx);
        f.focus(w, cx);
        self.groups = Some(f);
        self.group_page(0, cx);
    }
    fn group_send(&mut self, job: Request, cx: &mut Context<Self>) {
        let Some(form) = self.groups.as_mut().filter(|f| !f.writing()) else {
            return;
        };
        let id = Id::new_v4();
        form.pending = Some(Pending {
            id,
            writing: job.writing(),
        });
        form.issue = None;
        form.debounce = None;
        self.request(Command::Groups(id, Box::new(job)));
        cx.notify();
    }
    fn group_page(&mut self, page: u32, cx: &mut Context<Self>) {
        let Some(f) = self
            .groups
            .as_mut()
            .filter(|f| !f.writing() && f.confirm.is_none())
        else {
            return;
        };
        let term = f.search.read(cx).value().trim().to_owned();
        f.page = page;
        let request = match f.mode {
            Mode::Browse => Request::Browse(f.filter, term, page),
            Mode::View if f.group().is_some_and(|g| !g.archived) => {
                Request::Members(f.target.clone(), term, page)
            }
            Mode::Add => Request::Candidates(Some(f.target.clone()), term),
            Mode::Create => Request::Candidates(None, term),
            _ => return,
        };
        self.group_send(request, cx);
    }

    fn browse_groups(&mut self, filter: Filter, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.groups.as_mut().filter(|f| !f.writing()) else {
            return;
        };
        f.reset(Mode::Browse, w, cx);
        f.filter = filter;
        f.groups = Page::default();
        f.target.clear();
        f.details = None;
        f.focus(w, cx);
        self.group_page(0, cx);
    }
    pub fn visit_group(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.groups.as_mut().filter(|f| !f.writing()) else {
            return;
        };
        f.reset(Mode::View, w, cx);
        f.target.clone_from(&id);
        f.details = None;
        w.blur(cx);
        self.group_send(Request::Inspect(id), cx);
    }

    pub fn group_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.groups.as_mut().filter(|f| !f.writing()) else {
            return;
        };
        if f.confirm.is_some() || !matches!(f.mode, Mode::View | Mode::Browse) {
            f.note = Some("Groups changed on the server. Your selections are still here.");
        } else if f.mode == Mode::View {
            let id = f.target.clone();
            self.group_send(Request::Inspect(id), cx);
        } else {
            let page = f.page;
            self.group_page(page, cx);
        }
    }

    pub fn group_response(
        &mut self,
        id: Id,
        reply: Result<Box<Reply>, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self
            .groups
            .as_mut()
            .filter(|f| f.pending.as_ref().is_some_and(|p| p.id == id))
        else {
            return;
        };
        f.pending = None;
        match reply.map(|r| *r) {
            Err(issue) => f.issue = Some(issue),
            Ok(Reply::Groups(list)) => f.groups = list,
            Ok(Reply::Details(info)) => {
                let active = !info.group.archived;
                let first = f.details.is_none();
                f.details = Some(info);
                if active {
                    if first {
                        f.focus(w, cx);
                    }
                    let page = f.page;
                    self.group_page(page, cx);
                } else {
                    f.people = People::default();
                }
            }
            Ok(Reply::People(people)) => {
                let ids = people.rows.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
                f.people = people;
                self.load_profiles(ids, false);
            }
            Ok(Reply::Changed(group)) => {
                self.completion.invalidate_members();
                self.visit_group(group.id, w, cx);
            }
            Ok(Reply::Membership(id)) => {
                self.completion.invalidate_members();
                self.visit_group(id, w, cx);
            }
        }
        cx.notify();
    }
}
