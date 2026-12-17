use crate::{Murmur, input};
use gpui_kit::{
    Entity, SharedString, Window,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{Collection, Command, Event, SavedSearch};

pub struct SearchPanel {
    name: Entity<InputState>,
    open: bool,
    scope: Option<String>,
}

impl SearchPanel {
    pub fn new(w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        Self {
            name: input("Name this search", w, cx),
            open: false,
            scope: None,
        }
    }
}
impl Murmur {
    pub fn sync_preferences(&self) {
        for cmd in self.state.searches.retry() {
            self.request(cmd);
        }
        self.request(Command::Preferences);
    }
    pub fn preference_event(&mut self, event: Event) {
        match event {
            Event::Preferences(data) => {
                self.tools.saved = self.state.searches.refresh(data);
                self.persist();
            }
            Event::PreferencesChanged => self.request(Command::Preferences),
            Event::SearchWritten(change) => {
                self.state.searches.acknowledge(change);
                self.persist();
                self.notice = "Searches synced";
            }
            _ => {}
        }
    }
    fn scope(&self) -> &str {
        self.panel.scope.as_deref().unwrap_or(&self.team)
    }
    pub fn search(&mut self, cx: &mut Context<Self>) {
        let terms = self.search.read(cx).value().trim().to_owned();
        if terms.is_empty() {
            self.panel.open = true;
        } else {
            self.panel.open = false;
            self.notice = "";
            self.collect(Collection::Search(self.scope().into(), terms));
        }
        cx.notify();
    }
    fn save_search(&mut self, cx: &mut Context<Self>) {
        let entry = SavedSearch {
            team: self.scope().into(),
            terms: self.search.read(cx).value().to_string(),
            name: self.panel.name.read(cx).value().to_string(),
        };
        match self.state.searches.save(entry) {
            Ok(Some(write)) => {
                self.persist();
                self.request(write);
                self.notice = "Saving search…";
            }
            Ok(None) => self.notice = "Search already saved",
            Err(msg) => self.notice = msg,
        }
        cx.notify();
    }
    fn bookmark(&self, entry: &SavedSearch, cx: &Context<Self>) -> impl IntoElement + use<> {
        let row = entry.clone();
        let remove = row.clone();
        let scope = self.teams.iter().find(|t| t.id == row.team).map_or(
            if row.team.is_empty() {
                "All teams"
            } else {
                "Other team"
            },
            |t| t.name.as_str(),
        );
        h_flex()
            .gap_1()
            .child(
                Button::new(SharedString::from(format!("run-{}", row.id())))
                    .ghost()
                    .small()
                    .label(row.name.clone())
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.panel.scope = Some(row.team.clone());
                        this.panel
                            .name
                            .update(cx, |field, cx| field.set_value(row.name.clone(), w, cx));
                        this.search
                            .update(cx, |field, cx| field.set_value(row.terms.clone(), w, cx));
                        this.search(cx);
                    })),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{scope} · {}", entry.terms)),
            )
            .child(
                Button::new(SharedString::from(format!("remove-{}", entry.id())))
                    .ghost()
                    .small()
                    .label("Remove")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(cmd) = this.state.searches.remove(&remove) {
                            this.persist();
                            this.request(cmd);
                            cx.notify();
                        }
                    })),
            )
    }
    pub fn search_panel(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .child(Input::new(&self.search))
                    .child(
                        Button::new("search")
                            .small()
                            .label("Find")
                            .on_click(cx.listener(|this, _, _, cx| this.search(cx))),
                    )
                    .child(
                        Button::new("queries")
                            .small()
                            .label("Queries")
                            .when(self.panel.open, ButtonVariants::primary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.panel.open = !this.panel.open;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("saved")
                            .small()
                            .label("Saved")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.panel.open = false;
                                this.collect(Collection::Saved);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("pins")
                            .small()
                            .label("Pins")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.panel.open = false;
                                this.collect(Collection::Pinned(this.channel.clone()));
                                cx.notify();
                            })),
                    ),
            )
            .when(self.panel.open, |d| d.child(self.query_picker(cx)))
    }
    fn query_picker(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .id("search-panel")
            .overflow_y_scroll()
            .max_h(px(240.))
            .p_2()
            .rounded_md()
            .bg(cx.theme().muted)
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .child("Try from:alex  in:design  after:2026-01-01  or \"exact phrase\""),
            )
            .child(
                h_flex().id("scope").overflow_x_scroll().gap_1().children(
                    std::iter::once((String::new(), "All teams".to_string()))
                        .chain(self.teams.iter().map(|t| (t.id.clone(), t.name.clone())))
                        .enumerate()
                        .map(|(i, (key, name))| {
                            Button::new(("scope", i))
                                .small()
                                .label(name)
                                .when(self.scope() == key, ButtonVariants::primary)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.panel.scope = Some(key.clone());
                                    cx.notify();
                                }))
                        }),
                ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(Input::new(&self.panel.name))
                    .child(
                        Button::new("save-search")
                            .small()
                            .label("Save query")
                            .on_click(cx.listener(|this, _, _, cx| this.save_search(cx))),
                    )
                    .child(
                        Button::new("sync-search")
                            .small()
                            .label("Sync")
                            .on_click(cx.listener(|this, _, _, _| this.sync_preferences())),
                    ),
            )
            .children(
                self.state
                    .searches
                    .entries()
                    .iter()
                    .map(|e| self.bookmark(e, cx)),
            )
    }
}
