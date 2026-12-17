//! GPUI Kit select with a local list and an optional account-scoped lookup.
use super::Murmur;
use gpui_kit::{
    App, EntityId, SharedString, Task, WeakEntity, Window,
    component::{
        IndexPath, Sizable,
        select::{SearchableVec, Select, SelectDelegate, SelectEvent, SelectItem, SelectState},
    },
    prelude::*,
    px,
};
use murmur_core::{
    Command, Item,
    integration::{Action, Choice, Lookup, Source},
    transfer::Id,
};
use std::{
    cell::Cell,
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    time::Duration,
};

#[derive(Clone)]
pub(super) struct OptionRow {
    text: SharedString,
    value: String,
}
impl From<Choice> for OptionRow {
    fn from(entry: Choice) -> Self {
        Self {
            text: entry.text.into(),
            value: entry.value,
        }
    }
}
impl SelectItem for OptionRow {
    type Value = String;
    fn title(&self) -> SharedString {
        self.text.clone()
    }
    fn value(&self) -> &String {
        &self.value
    }
}

pub(super) struct Choices {
    rows: SearchableVec<OptionRow>,
    remote: Option<Remote>,
}
pub(super) type Field = SelectState<Choices>;

#[derive(Clone)]
struct Remote {
    generation: Rc<Cell<Id>>,
    team: String,
    original: Rc<[OptionRow]>,
    owner: WeakEntity<Murmur>,
    select: WeakEntity<Field>,
    kind: Lookup,
}
pub(super) struct Search {
    ticket: Id,
    remote: Remote,
    query: String,
}
impl Search {
    pub(super) fn receive(self, rows: Vec<Item>, w: &mut Window, cx: &mut Context<Murmur>) {
        let remote = self.remote;
        if self.ticket != remote.generation.get() {
            return;
        }
        let Some(select) = remote.select.upgrade() else {
            return;
        };
        let prefix = match remote.kind {
            Lookup::Users => "@",
            Lookup::Channels => "#",
        };
        let mut seen = HashSet::new();
        let data = remote
            .original
            .iter()
            .filter(|o| o.matches(&self.query))
            .cloned()
            .chain(rows.into_iter().map(|row| OptionRow {
                text: format!("{prefix}{}", row.name).into(),
                value: row.id,
            }))
            .filter(|o| seen.insert(o.value.clone()))
            .collect::<Vec<_>>();
        let choices = Choices {
            rows: SearchableVec::new(data),
            remote: Some(remote),
        };
        select.update(cx, |field, cx| field.set_items(choices, w, cx));
    }
}

impl SelectDelegate for Choices {
    type Item = OptionRow;
    fn items_count(&self, section: usize) -> usize {
        self.rows.items_count(section)
    }
    fn item(&self, index: IndexPath) -> Option<&OptionRow> {
        self.rows.item(index)
    }
    fn position<V>(&self, value: &V) -> Option<IndexPath>
    where
        OptionRow: SelectItem<Value = V>,
        V: PartialEq,
    {
        self.rows.position(value)
    }
    fn perform_search(&mut self, query: &str, w: &mut Window, cx: &mut App) -> Task<()> {
        let Some(remote) = self.remote.clone() else {
            return self.rows.perform_search(query, w, cx);
        };
        let ticket = Id::new_v4();
        remote.generation.set(ticket);
        self.rows = SearchableVec::new(remote.original.to_vec());
        let local = self.rows.perform_search(query, w, cx);
        if query.trim().is_empty() {
            return local;
        }
        let query = query.to_owned();
        cx.spawn(async move |cx| {
            local.await;
            cx.background_executor()
                .timer(Duration::from_millis(170))
                .await;
            if remote.generation.get() != ticket || remote.select.upgrade().is_none() {
                return;
            }
            let owner = remote.owner.clone();
            let _ = owner.update(cx, |v, _| {
                if v.team != remote.team {
                    return;
                }
                v.request(Command::Choices(
                    ticket,
                    remote.team.clone(),
                    remote.kind,
                    query.clone(),
                ));
                v.integrations.search = Some(Search {
                    ticket,
                    remote,
                    query,
                });
            });
        })
    }
}

impl Murmur {
    pub fn choices_result(
        &mut self,
        ticket: Id,
        reply: Result<Vec<Item>, &'static str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .integrations
            .search
            .as_ref()
            .is_some_and(|s| s.ticket == ticket)
            && let Some(s) = self.integrations.search.take()
            && s.remote.generation.get() == ticket
            && s.remote.team == self.team
        {
            match reply {
                Ok(items) => s.receive(items, w, cx),
                Err(message) => self.notice = message,
            }
        }
    }

    pub(super) fn choices(&self, source: &Source, owner: WeakEntity<Self>) -> Menu {
        let (mut items, lookup): (Vec<_>, _) = match source {
            Source::Button => (vec![], None),
            Source::Static(options) => {
                (options.iter().cloned().map(OptionRow::from).collect(), None)
            }
            Source::Users => (
                self.contacts
                    .people
                    .values()
                    .filter(|p| p.active && !p.username.is_empty())
                    .map(|p| OptionRow {
                        text: format!("{}  @{}", p.display(), p.username).into(),
                        value: p.id.clone(),
                    })
                    .collect(),
                Some(Lookup::Users),
            ),
            Source::Channels => (
                self.channels
                    .iter()
                    .filter(|r| {
                        !self
                            .browser
                            .members
                            .get(&r.id)
                            .is_some_and(murmur_core::Membership::direct)
                    })
                    .map(|r| OptionRow {
                        text: format!("#{}", self.room_title(r)).into(),
                        value: r.id.clone(),
                    })
                    .collect(),
                Some(Lookup::Channels),
            ),
        };
        if lookup.is_some() {
            items.sort_by_cached_key(|i| i.text.to_lowercase());
        }
        Menu {
            items,
            lookup,
            team: self.team.clone(),
            owner,
        }
    }
}
pub(super) struct Menu {
    items: Vec<OptionRow>,
    lookup: Option<Lookup>,
    team: String,
    owner: WeakEntity<Murmur>,
}
impl Menu {
    pub(super) fn build(mut self, value: &str, w: &mut Window, cx: &mut Context<Field>) -> Field {
        if self.lookup.is_some()
            && !value.is_empty()
            && !self.items.iter().any(|row| row.value == value)
        {
            self.items.insert(
                0,
                OptionRow {
                    text: value.to_owned().into(),
                    value: value.into(),
                },
            );
        }
        let selected = self
            .items
            .iter()
            .position(|row| row.value == value)
            .map(|i| IndexPath::default().row(i));
        let remote = self.lookup.map(|kind| Remote {
            original: self.items.clone().into(),
            generation: Rc::new(Cell::new(Id::nil())),
            team: self.team,
            owner: self.owner,
            select: cx.weak_entity(),
            kind,
        });
        let searchable = remote.is_some() || self.items.len() > 6;
        SelectState::new(
            Choices {
                rows: SearchableVec::new(self.items),
                remote,
            },
            selected,
            w,
            cx,
        )
        .searchable(searchable)
    }
}

#[derive(gpui_kit::IntoElement)]
pub(super) struct Pick {
    pub key: SharedString,
    pub pane: EntityId,
    pub action: Action,
    pub owner: gpui_kit::Entity<Murmur>,
    pub disabled: bool,
}
impl RenderOnce for Pick {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let caption = self.action.name.clone();
        let owner = self.owner.downgrade();
        let value = self.action.default.clone();
        let action = self.action;
        let mut hasher = DefaultHasher::new();
        action.hash(&mut hasher);
        let key = SharedString::from(format!("{}-{}", self.key, hasher.finish()));
        let field = w.use_keyed_state(key, cx, move |w, cx: &mut Context<Field>| {
            let menu = self.owner.read(cx).choices(&action.source, owner.clone());
            cx.subscribe_in(
                &cx.entity(),
                w,
                move |_, menu, event: &SelectEvent<Choices>, _, cx| {
                    if let SelectEvent::Confirm(Some(choice)) = event {
                        let _ = owner.update(cx, |v, cx| {
                            v.in_chat(self.pane, |v| {
                                v.click_post_action(&action, choice, Some(menu.downgrade()), cx);
                            })
                        });
                    }
                },
            )
            .detach();
            menu.build(&value, w, cx)
        });
        gpui_kit::div().w(px(180.)).max_w_full().child(
            Select::new(&field)
                .small()
                .w_full()
                .menu_width(px(240.))
                .menu_max_h(px(94.))
                .disabled(self.disabled)
                .accessibility_label(caption.clone())
                .placeholder(caption),
        )
    }
}
