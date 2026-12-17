use super::{
    Confirm, Context, Fields, Filter, Focusable, KeystrokeEvent, Mode, Murmur, Request, Window,
};
use murmur_core::groups::Change;

impl Murmur {
    pub(super) fn group_back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.groups.as_mut().filter(|f| !f.writing()) else {
            return;
        };
        if f.confirm.take().is_some() {
            f.focus(w, cx);
        } else if f.dirty {
            self.group_ask(Confirm::Discard, w, cx);
        } else {
            match f.mode {
                Mode::Browse => {
                    self.groups = None;
                    w.blur(cx);
                    if !self.channel.is_empty() {
                        self.composer.read(cx).focus_handle(cx).focus(w, cx);
                    }
                }
                Mode::View | Mode::Create => {
                    let filter = f.filter;
                    self.browse_groups(filter, w, cx);
                }
                Mode::Add | Mode::Edit => {
                    let id = f.target.clone();
                    self.visit_group(id, w, cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn group_editor(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self
            .groups
            .as_mut()
            .filter(|f| !f.writing() && f.confirm.is_none())
        else {
            return;
        };
        let fields = match mode {
            Mode::Create if f.mode == Mode::Browse && f.groups.rights.create() => Fields::default(),
            Mode::Add | Mode::Edit if f.mode == Mode::View => {
                let Some(info) = &f.details else {
                    return;
                };
                let change = if mode == Mode::Edit {
                    Change::Edit
                } else {
                    Change::Members
                };
                if !info.rights.allowed(&info.group, change) {
                    return;
                }
                Fields::from_group(&info.group)
            }
            _ => return,
        };
        f.reset(mode, w, cx);
        if mode == Mode::Create {
            f.selected.insert(
                self.me.clone(),
                self.contacts.people.username(&self.me).to_owned(),
            );
        }
        for (field, value) in [
            (&f.title, fields.display),
            (&f.handle, fields.name),
            (&f.description, fields.description),
        ] {
            field.update(cx, |v, cx| v.set_value(value, w, cx));
        }
        f.focus(w, cx);
        cx.notify();
    }
    pub(super) fn group_pick(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let Some(f) = self
            .groups
            .as_mut()
            .filter(|f| !f.writing() && matches!(f.mode, Mode::Add | Mode::Create))
        else {
            return;
        };
        if f.selected.remove(&id).is_none() {
            f.selected.insert(id, name);
        }
        f.issue = None;
        f.dirty = true;
        cx.notify();
    }
    pub(super) fn group_save(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self
            .groups
            .as_mut()
            .filter(|f| !f.writing() && f.confirm.is_none())
        else {
            return;
        };
        let data = f.input(cx);
        if matches!(f.mode, Mode::Edit | Mode::Create)
            && let Err(issue) = data.validate()
        {
            f.issue = Some(issue);
            cx.notify();
            return;
        }
        if matches!(f.mode, Mode::Create | Mode::Add) && f.selected.is_empty() {
            f.issue = Some("Choose at least one member");
            cx.notify();
            return;
        }
        let ids = || f.selected.keys().cloned().collect();
        let job = match f.mode {
            Mode::Create => Request::Create(data, ids()),
            Mode::Edit => {
                let Some(group) = f.group() else {
                    return;
                };
                Request::Update(Box::new(group.clone()), data)
            }
            Mode::Add => Request::Add(f.target.clone(), ids()),
            _ => return,
        };
        self.group_send(job, cx);
    }
    pub(super) fn group_ask(&mut self, action: Confirm, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.groups.as_mut().filter(|f| !f.writing()) {
            f.debounce = None;
            f.pending = None;
            f.confirm = Some(action);
            w.blur(cx);
            cx.notify();
        }
    }
    pub(super) fn group_confirm(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.groups.as_mut().filter(|f| !f.writing()) else {
            return;
        };
        let Some(action) = f.confirm.take() else {
            return;
        };
        if matches!(action, Confirm::Discard) {
            f.dirty = false;
            self.group_back(w, cx);
            return;
        }
        let Some(group) = f.group() else {
            return;
        };
        let job = match action {
            Confirm::Archive => Request::Archive(Box::new(group.clone())),
            Confirm::Restore => Request::Restore(Box::new(group.clone())),
            Confirm::Leave => Request::Remove(group.id.clone(), self.me.clone()),
            Confirm::Remove(id, _) => Request::Remove(group.id.clone(), id),
            Confirm::Discard => return,
        };
        self.group_send(job, cx);
    }

    pub fn group_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.groups.as_ref().filter(|f| !f.writing()) else {
            return;
        };
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        let browse = f.mode == Mode::Browse;
        match key {
            "escape" => self.group_back(w, cx),
            "enter" if f.confirm.is_some() => self.group_confirm(w, cx),
            _ if f.confirm.is_some() => return,
            "1" if m.alt && browse => self.browse_groups(Filter::Active, w, cx),
            "2" if m.alt && browse => self.browse_groups(Filter::Mine, w, cx),
            "3" if m.alt && browse && self.config.enabled(murmur_core::Feature::CustomGroups) => {
                self.browse_groups(Filter::Archived, w, cx);
            }
            "n" if m.control && browse => self.group_editor(Mode::Create, w, cx),
            "e" if m.control && f.mode == Mode::View => self.group_editor(Mode::Edit, w, cx),
            "s" if m.control => self.group_save(cx),
            "f" if m.control && f.mode != Mode::Edit => {
                f.search.read(cx).focus_handle(cx).focus(w, cx);
            }
            "f5" if matches!(f.mode, Mode::View | Mode::Browse) => self.group_refresh(cx),
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }
}
