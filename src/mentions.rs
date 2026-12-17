//! Recent mention filters are edited as a draft. The last applied query owns
//! the result list until Apply, Reset or removal of an individual chip.
use crate::{Murmur, input, theme::icon};
use gpui_kit::{
    Entity, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Collection, Command, Feature,
    forward::Destination,
    mentions::{DateRange, Filters, Kind},
};

#[derive(Default)]
pub struct Panel {
    editing: Option<(Filters, Entity<InputState>)>,
    pub rooms: Vec<Destination>,
    pending: Option<u64>,
    error: Option<&'static str>,
}

impl Panel {
    pub const fn loading(&self) -> bool {
        self.pending.is_some()
    }
    pub const fn editing(&self) -> bool {
        self.editing.is_some()
    }
    pub fn close(&mut self) {
        self.editing = None;
    }
    pub fn receive(&mut self, ticket: u64, rooms: Result<Vec<Destination>, &'static str>) {
        if self.pending != Some(ticket) {
            return;
        }
        self.pending = None;
        match rooms {
            Ok(rooms) => {
                self.rooms = rooms;
                self.error = None;
            }
            Err(error) => {
                self.rooms.clear();
                self.error = Some(error);
            }
        }
    }
    pub fn get(&self, id: &str) -> Option<&Destination> {
        self.rooms.iter().find(|r| r.channel() == Some(id))
    }
}
enum OptionKey {
    Team(String),
    Channel(String),
    Type(Kind),
    Date(DateRange),
}
fn toggle<T: Ord + Clone>(set: &mut std::collections::BTreeSet<T>, v: &T) {
    if !set.remove(v) {
        set.insert(v.clone());
    }
}
impl OptionKey {
    fn apply(&self, f: &mut Filters) {
        match self {
            Self::Team(id) => f.team(id.clone()),
            Self::Channel(id) => toggle(&mut f.channels, id),
            Self::Type(k) => toggle(&mut f.kinds, k),
            Self::Date(d) => f.date = *d,
        }
    }
}
const TYPES: [(Kind, &str); 3] = [
    (Kind::Direct, "Direct"),
    (Kind::Keyword, "Keyword"),
    (Kind::Group, "Group"),
];
const DATES: [(DateRange, &str); 3] = [
    (DateRange::Any, "Any time"),
    (DateRange::Today, "Today"),
    (DateRange::Week, "Last 7 days"),
];

impl Murmur {
    pub fn resolve_rooms(&mut self) {
        if self.mentions.pending.is_none() {
            self.tools.ticket = self.tools.ticket.wrapping_add(1);
            self.mentions.pending = Some(self.tools.ticket);
            self.mentions.error = None;
            self.request(Command::Destinations(self.tools.ticket));
        }
    }
    fn team_title(&self, id: &str) -> String {
        self.teams
            .iter()
            .find(|t| t.id == id)
            .map_or_else(|| "Team".to_owned(), |t| t.name.clone())
    }
    pub fn result_origin(&self, id: &str) -> String {
        self.mentions.get(id).map_or_else(
            || "Conversation".to_owned(),
            |r| {
                if r.team.is_empty() || r.team == self.team {
                    r.label.clone()
                } else {
                    format!("{} · {}", self.team_title(&r.team), r.label)
                }
            },
        )
    }
    const fn mention_query(&self) -> Option<&Filters> {
        if let Some(Collection::Mentions(f)) = &self.tools.feed.query {
            Some(f)
        } else {
            None
        }
    }
    pub fn mention_filter_button(&self, cx: &Context<Self>) -> Button {
        let n = self.mention_query().map_or(0, Filters::count);
        icon("mention-filters", I::ListFilter, "Filter mentions")
            .small()
            .label(if n == 0 {
                "Filters".into()
            } else {
                format!("Filters  {n}")
            })
            .when(self.mentions.editing(), ButtonVariants::primary)
            .on_click(cx.listener(|v, _, w, cx| {
                if v.mentions.editing() {
                    v.mentions.close();
                } else if let Some(q) = v.mention_query().cloned() {
                    let field = input("Find a channel", w, cx);
                    cx.subscribe(&field, |_, _, _: &InputEvent, cx| cx.notify())
                        .detach();
                    v.mentions.editing = Some((q, field));
                    if v.mentions.rooms.is_empty() {
                        v.resolve_rooms();
                    }
                }
                cx.notify();
            }))
    }
    fn edit_option(
        id: String,
        label: String,
        active: bool,
        action: OptionKey,
        cx: &Context<Self>,
    ) -> Button {
        Button::new(SharedString::from(id))
            .small()
            .label(label)
            .when(active, ButtonVariants::primary)
            .on_click(cx.listener(move |v, _, _, cx| {
                if let Some((f, _)) = &mut v.mentions.editing {
                    action.apply(f);
                }
                cx.notify();
            }))
    }
    fn mention_rooms(
        &self,
        filter: &Filters,
        field: &Entity<InputState>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let query = field.read(cx).value().trim().to_lowercase();
        let options = self
            .mentions
            .rooms
            .iter()
            .filter(|r| filter.team.is_empty() || r.team.is_empty() || filter.team == r.team)
            .filter(|r| r.label.to_lowercase().contains(&query) || r.slug.contains(&query))
            .take(80);
        v_flex()
            .gap_1()
            .child(Input::new(field).cleanable(true))
            .when_some(self.mentions.error, |d, err| {
                d.child(div().text_sm().child(err))
            })
            .child(
                h_flex()
                    .id("channel-options")
                    .overflow_y_scroll()
                    .max_h(px(92.))
                    .flex_wrap()
                    .gap_1()
                    .children(options.filter_map(|r| {
                        let id = r.channel()?;
                        let label = self.result_origin(id);
                        Some(Self::edit_option(
                            format!("option-{id}"),
                            label,
                            filter.channels.contains(id),
                            OptionKey::Channel(id.into()),
                            cx,
                        ))
                    })),
            )
    }
    fn mention_editor(
        &self,
        f: &Filters,
        field: &Entity<InputState>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let teams = std::iter::once((String::new(), "All teams".to_owned()))
            .chain(self.teams.iter().map(|t| (t.id.clone(), t.name.clone())));
        v_flex()
            .mx_4()
            .p_3()
            .gap_2()
            .rounded_md()
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .children(
                        TYPES
                            .iter()
                            .filter(|(k, _)| {
                                *k != Kind::Group || self.config.enabled(Feature::GroupMentions)
                            })
                            .map(|&(k, label)| {
                                Self::edit_option(
                                    format!("type-{label}"),
                                    label.into(),
                                    f.kinds.contains(&k),
                                    OptionKey::Type(k),
                                    cx,
                                )
                            }),
                    )
                    .child(div().flex_1())
                    .children(DATES.iter().map(|&(d, label)| {
                        Self::edit_option(
                            format!("date-{label}"),
                            label.into(),
                            d == f.date,
                            OptionKey::Date(d),
                            cx,
                        )
                    })),
            )
            .child(
                h_flex()
                    .gap_1()
                    .id("mention-teams")
                    .overflow_x_scroll()
                    .children(teams.map(|(team, label)| {
                        Self::edit_option(
                            format!("team-{team}"),
                            label,
                            f.team == team,
                            OptionKey::Team(team),
                            cx,
                        )
                    })),
            )
            .child(self.mention_rooms(f, field, cx))
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("reset-mentions")
                            .small()
                            .ghost()
                            .label("Reset")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.collect(Collection::Mentions(Filters::default()));
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("cancel-filters")
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.mentions.close();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("apply-filters")
                            .small()
                            .primary()
                            .label("Apply")
                            .on_click(cx.listener(|v, _, _, cx| {
                                if let Some((filters, _)) = v.mentions.editing.take() {
                                    v.collect(Collection::Mentions(filters));
                                }
                                cx.notify();
                            })),
                    ),
            )
    }
    fn chips(&self, f: &Filters, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut chips = vec![];
        if !f.team.is_empty() {
            chips.push((self.team_title(&f.team), OptionKey::Team(String::new())));
        }
        for id in &f.channels {
            chips.push((self.result_origin(id), OptionKey::Channel(id.clone())));
        }
        for (k, name) in TYPES {
            if f.kinds.contains(&k) {
                chips.push((name.into(), OptionKey::Type(k)));
            }
        }
        for (d, name) in DATES {
            if d != DateRange::Any && f.date == d {
                chips.push((name.into(), OptionKey::Date(DateRange::Any)));
            }
        }
        h_flex()
            .id("mention-chips")
            .mx_4()
            .gap_1()
            .overflow_x_scroll()
            .children(chips.into_iter().enumerate().map(|(i, (label, action))| {
                Button::new(("clear-filter", i))
                    .small()
                    .icon(I::X)
                    .label(label)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(mut f) = v.mention_query().cloned() {
                            action.apply(&mut f);
                            v.collect(Collection::Mentions(f));
                        }
                        cx.notify();
                    }))
            }))
    }
    pub fn mention_filters(&self, cx: &Context<Self>) -> Option<gpui_kit::AnyElement> {
        let q = self.mention_query()?;
        if let Some((f, field)) = &self.mentions.editing {
            return Some(self.mention_editor(f, field, cx).into_any_element());
        }
        (q.count() > 0).then(|| self.chips(q, cx).into_any_element())
    }
}
