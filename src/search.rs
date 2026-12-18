mod hints;
mod view;
use crate::{Murmur, input};
use gpui_kit::{
    Entity, Focusable, SharedString, Window,
    assets::IconName as I,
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
use murmur_core::{Collection, Command, Event, Feature, SavedSearch, file_search::Kind};

pub struct SearchPanel {
    hints: hints::Hints,
    name: Entity<InputState>,
    files: Option<murmur_core::file_search::Kind>,
    open: bool,
    history: bool,
    scope: Option<String>,
}

impl SearchPanel {
    pub fn new(w: &mut Window, cx: &mut Context<Murmur>) -> Self {
        Self {
            hints: hints::Hints::default(),
            name: input("Name this search", w, cx),
            files: None,
            open: false,
            history: false,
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
    pub fn preference_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Preferences(mut data) => {
                self.theme_preferences(std::mem::take(&mut data.themes), cx);
                self.directs.replace(std::mem::take(&mut data.direct));
                self.sort_directs();
                self.drafts_enabled(data.sync_drafts);
                let saved = self.state.searches.refresh(data);
                if self.tools.feed.query == Some(Collection::Saved) && self.tools.saved != saved {
                    if !saved.is_subset(&self.tools.saved) || self.tools.feed.loading {
                        self.collect(Collection::Saved);
                    } else {
                        for id in self.tools.saved.difference(&saved) {
                            self.tools.feed.remove(id);
                        }
                    }
                }
                self.tools.saved = saved;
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
    pub fn file_search_enabled(&self) -> bool {
        self.config.enabled(Feature::FileSearch) && self.config.enabled(Feature::Uploads)
    }
    pub fn start_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.panel.open = false;
        self.panel.scope = None;
        self.set_search_kind(None, w, cx);
        self.search_changed(w, cx);
    }
    fn set_search_kind(&mut self, files: Option<Kind>, w: &mut Window, cx: &mut Context<Self>) {
        self.panel.dismiss_hints();
        self.panel.files = files;
        self.search.update(cx, |field, cx| {
            field.set_placeholder(
                if files.is_some() {
                    "Search files by keyword"
                } else {
                    "Search messages"
                },
                w,
                cx,
            );
            field.focus_handle(cx).focus(w, cx);
        });
    }
    pub fn channel_files_button(&self, cx: &Context<Self>) -> Button {
        crate::theme::icon(
            "channel-files",
            I::FolderOpen,
            "Channel files (Ctrl+Shift+F)",
        )
        .when(
            self.panel.files.is_some() && self.shelf == crate::chat::Shelf::Search,
            ButtonVariants::primary,
        )
        .on_click(cx.listener(|v, _, w, cx| v.channel_files(w, cx)))
    }
    pub fn channel_files(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.channel.is_empty() || !self.file_search_enabled() {
            return;
        }
        self.open_search(w, cx);
        self.set_search_kind(Some(Kind::All), w, cx);
        let room = self
            .browser
            .members
            .get(&self.channel)
            .filter(|m| !m.direct() && !m.slug.is_empty())
            .map_or(&self.channel, |m| &m.slug);
        self.search.update(cx, |field, cx| {
            let text = format!("in:{room} ");
            let end = text.len();
            field.set_value(text, w, cx);
            field.set_selected_range(end..end, cx);
        });
        self.search(cx);
    }
    pub fn search(&mut self, cx: &mut Context<Self>) {
        self.panel.dismiss_hints();
        let terms = self.search.read(cx).value().trim().to_owned();
        if terms.is_empty() {
            self.panel.open = true;
            self.panel.history = true;
        } else if self.panel.files.is_some() && !self.file_search_enabled() {
            self.notice = "File search is disabled on this server";
        } else {
            self.panel.open = false;
            self.notice = "";
            let team = self.scope().to_owned();
            let files = self.panel.files;
            self.state.searches.remember(SavedSearch {
                team: team.clone(),
                name: String::new(),
                terms: terms.clone(),
                files,
            });
            self.persist();
            self.collect(match files {
                Some(kind) => Collection::Files(team, terms, kind),
                None => Collection::Search(team, terms),
            });
        }
        cx.notify();
    }
    pub fn run_query(&mut self, row: &SavedSearch, w: &mut Window, cx: &mut Context<Self>) {
        if row.files.is_some() && !self.file_search_enabled() {
            self.notice = "File search is disabled on this server";
            cx.notify();
            return;
        }
        self.filter
            .update(cx, |field, cx| field.set_value("", w, cx));
        self.browser.panel = false;
        self.browser.popup = crate::sidebar::Popup::None;
        self.open_search(w, cx);
        self.set_search_kind(row.files, w, cx);
        self.panel.scope = Some(row.team.clone());
        self.panel
            .name
            .update(cx, |field, cx| field.set_value(row.name.clone(), w, cx));
        self.search.update(cx, |field, cx| {
            field.set_value(row.terms.clone(), w, cx);
            let end = row.terms.len();
            field.set_selected_range(end..end, cx);
        });
        self.search(cx);
    }
    fn save_search(&mut self, cx: &mut Context<Self>) {
        let entry = SavedSearch {
            files: self.panel.files,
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
                        this.run_query(&row, w, cx);
                    })),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "{} · {scope} · {}",
                        entry.files.map_or("Messages", Kind::title),
                        entry.terms
                    )),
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
    fn file_filters(kind: Kind, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_wrap()
            .gap_1()
            .children(Kind::ALL.into_iter().enumerate().map(|(i, k)| {
                Button::new(("file-type", i))
                    .small()
                    .label(k.title())
                    .when(k == kind, ButtonVariants::primary)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.panel.files = Some(k);
                        if !v.search.read(cx).value().trim().is_empty() {
                            v.search(cx);
                        }
                        cx.notify();
                    }))
            }))
    }
    fn modes(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex().gap_1().children(
            [(None, "Messages"), (Some(Kind::All), "Files")]
                .into_iter()
                .map(|(files, label)| {
                    Button::new(label)
                        .small()
                        .label(label)
                        .when(
                            self.panel.files.is_some() == files.is_some(),
                            ButtonVariants::primary,
                        )
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.set_search_kind(files, w, cx);
                            if v.tools.feed.query.is_some() {
                                v.search(cx);
                            }
                            cx.notify();
                        }))
                }),
        )
    }
    fn recent(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rows = self.state.searches.recent();
        v_flex()
            .gap_1()
            .when(rows.is_empty(), |d| {
                d.child("Your recent searches will appear here.")
            })
            .children(rows.iter().enumerate().map(|(i, r)| {
                let query = r.clone();
                let remove = r.clone();
                let scope = if r.team.is_empty() {
                    "All teams"
                } else {
                    self.teams
                        .iter()
                        .find(|t| t.id == r.team)
                        .map_or("Other team", |t| t.name.as_str())
                };
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .id(("recent-search", i))
                            .flex_1()
                            .min_w_0()
                            .cursor_pointer()
                            .rounded_md()
                            .py_1()
                            .px_2()
                            .hover(|d| d.bg(cx.theme().accent))
                            .truncate()
                            .child(format!(
                                "{}   ·   {scope}   ·   {}",
                                r.files.map_or("Messages", Kind::title),
                                r.terms
                            ))
                            .on_click(cx.listener(move |v, _, w, cx| v.run_query(&query, w, cx))),
                    )
                    .child(
                        crate::theme::icon(
                            ("recent-remove", i),
                            I::X,
                            "Remove from recent searches",
                        )
                        .small()
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.state.searches.forget_recent(&remove);
                            v.persist();
                            cx.notify();
                        })),
                    )
            }))
    }
    fn query_tabs(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .children(
                [(false, "Saved queries"), (true, "Recent")]
                    .into_iter()
                    .map(|(history, name)| {
                        Button::new(name)
                            .small()
                            .label(name)
                            .when(self.panel.history == history, ButtonVariants::primary)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.panel.history = history;
                                cx.notify();
                            }))
                    }),
            )
            .child(div().flex_1())
            .when(
                self.panel.history && !self.state.searches.recent().is_empty(),
                |d| {
                    d.child(
                        Button::new("clear-searches")
                            .small()
                            .ghost()
                            .label("Clear history")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.state.searches.clear_history();
                                v.persist();
                                cx.notify();
                            })),
                    )
                },
            )
    }
    pub fn search_panel(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .when(self.file_search_enabled(), |d| d.child(self.modes(cx)))
                    .map(|d| {
                        if self.frame.standard {
                            d.child(div().flex_1())
                        } else {
                            d.child(
                                div().min_w_0().flex_1().child(
                                    Input::new(&self.search)
                                        .aria_label("Search terms")
                                        .cleanable(true),
                                ),
                            )
                        }
                    })
                    .child(
                        crate::theme::icon(
                            "search-filters",
                            I::ListFilter,
                            "Search filters (Ctrl+Space)",
                        )
                        .small()
                        .when(self.panel.hints.help, ButtonVariants::primary)
                        .on_click(cx.listener(|v, _, w, cx| v.toggle_filters(w, cx))),
                    )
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
                                this.panel.dismiss_hints();
                                this.panel.open = !this.panel.open;
                                cx.notify();
                            })),
                    )
                    .child(
                        crate::theme::icon(
                            "close-search",
                            gpui_kit::assets::IconName::X,
                            "Close search",
                        )
                        .on_click(cx.listener(|v, _, w, cx| v.hide_shelf(w, cx))),
                    ),
            )
            .when_some(self.panel.files, |d, k| d.child(Self::file_filters(k, cx)))
            .when(self.panel.open, |d| d.child(self.query_picker(cx)))
            .when(!self.panel.open && self.panel.hints.open(), |d| {
                d.child(self.suggestions_menu(cx))
            })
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
            .child(self.query_tabs(cx))
            .when(self.panel.history, |d| d.child(self.recent(cx)))
            .when(!self.panel.history, |d| {
                d.child(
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
            })
    }
}
