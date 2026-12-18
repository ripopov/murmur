//! A bounded keyboard and touch grid shared by post and reaction pickers.
mod gifs;
mod manage;
use crate::{Murmur, input, markup::Edit, status::emoji, theme::icon};
use gpui_kit::{
    Entity, Focusable, KeystrokeEvent, MouseButton, Task, Window,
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
use manage::Mode;
use murmur_core::{
    Action, Command, Feature, Post, Workspace,
    emoji::{self as wire, Gender, Preference, Tone},
};

const CUSTOM: usize = 10;
const GROUPS: [(&str, &str, &str); 11] = [
    ("", "🕘", "Frequent"),
    ("smileys-emotion", "😀", "Smileys & emotion"),
    ("people-body", "👋", "People"),
    ("animals-nature", "🐻", "Animals & nature"),
    ("food-drink", "🍋", "Food & drink"),
    ("travel-places", "🚗", "Travel & places"),
    ("activities", "⚽", "Activities"),
    ("objects", "💡", "Objects"),
    ("symbols", "❤️", "Symbols"),
    ("flags", "🏁", "Flags"),
    ("custom", "🎨", "Server emoji"),
];
pub struct Picker {
    input: Entity<InputState>,
    post: Option<String>,
    mode: Mode,
    gifs: Option<gifs::Browser>,
    group: usize,
    items: Vec<String>,
    selected: usize,
    holding: Option<(usize, Task<()>)>,
    variants: Option<String>,
    tones: bool,
}

fn symbol(text: impl Into<gpui_kit::SharedString>) -> gpui_kit::Div {
    div().child(text.into())
}
pub fn glyph(key: &str) -> gpui_kit::Div {
    wire::lookup(key).map_or_else(|| div().truncate().child(emoji(key)), |s| symbol(s.glyph))
}
fn matches(state: &Workspace, query: &str, group: usize) -> Vec<String> {
    let q = wire::normalize(query);
    let mut list = Vec::new();
    if q.is_empty() && group == 0 {
        list.extend(state.reactions.top().map(str::to_owned));
        for n in [
            "tada",
            "eyes",
            "joy",
            "rocket",
            "grinning",
            "raised_hands",
            "pray",
            "ok_hand",
            "clap",
            "smile",
            "thinking_face",
            "wave",
            "100",
            "white_check_mark",
            "blush",
            "heart_eyes",
            "laughing",
            "wink",
            "sob",
            "sweat_smile",
            "confused",
            "face_palm",
            "shrug",
            "slightly_smiling_face",
            "-1",
            "sparkles",
            "coffee",
            "star",
            "warning",
            "x",
            "handshake",
            "bulb",
            "boom",
            "muscle",
            "partying_face",
        ] {
            if let Some(s) = wire::lookup(n) {
                let item = s.preferred(state.emoji);
                if !list.iter().any(|name| name == item.name) {
                    list.push(item.name.into());
                }
            }
        }
        return list;
    }
    for s in wire::all() {
        if q.is_empty() {
            if s.group != GROUPS[group].0 || !s.is_base() {
                continue;
            }
        } else if (!s.is_base() && !s.names().any(|k| k == q) && s.glyph != q) || !s.matches(&q) {
            continue;
        }
        let name = s.preferred(state.emoji).name;
        list.push(name.into());
    }
    if !q.is_empty() {
        let exact = wire::lookup(&q).map(|s| s.preferred(state.emoji).name);
        list.sort_by_cached_key(|s| (Some(s.as_str()) != exact, !s.starts_with(&q), s.len()));
        list.dedup();
    }
    list
}
const fn size(compact: bool) -> (usize, usize) {
    if compact { (8, 3) } else { (9, 5) }
}
impl Picker {
    fn refresh(&mut self, state: &Workspace, art: &crate::art::Art, cx: &Context<Murmur>) {
        let term = wire::custom_term(&self.input.read(cx).value());
        self.items = if self.group == CUSTOM {
            vec![]
        } else {
            matches(state, &term, self.group)
        };
        if !term.is_empty() || self.group == CUSTOM {
            let custom: Vec<_> = art
                .records
                .keys()
                .filter(|k| k.contains(&term))
                .cloned()
                .collect();
            for name in custom {
                if name == term {
                    self.items.insert(0, name);
                } else {
                    self.items.push(name);
                }
            }
        }
        self.selected = 0;
        self.variants = None;
        self.tones = false;
        self.holding = None;
    }
    const fn skip(&mut self, n: usize, back: bool) {
        let count = self.items.len();
        if count > 0 {
            self.selected = (self.selected + if back { count - n % count } else { n }) % count;
        }
    }
    fn page(&mut self, cap: usize, back: bool) {
        let pages = self.items.len().div_ceil(cap).max(1);
        let page = self.selected / cap;
        self.selected = (page + if back { pages - 1 } else { 1 }) % pages * cap;
    }
}
impl Murmur {
    pub fn open_picker(&mut self, target: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        self.catalog(0);
        self.tools.menu.clear();
        self.completion.clear();
        let field = input(
            if target.is_none() {
                "Find an emoji"
            } else {
                "React with…"
            },
            w,
            cx,
        );
        field.read(cx).focus_handle(cx).focus(w, cx);
        let id = self.composer.entity_id();
        cx.subscribe(&field, move |v, s, event: &InputEvent, cx| {
            v.in_chat(id, |v| {
                if matches!(event, InputEvent::Change)
                    && let Some(p) = &mut v.picker
                    && p.input == s
                {
                    p.refresh(&v.state, &v.art, cx);
                    v.search_custom(s.read(cx).value().to_string(), cx);
                    cx.notify();
                }
            });
        })
        .detach();
        self.picker = Some(Picker {
            input: field,
            post: target,
            mode: Mode::Browse,
            gifs: None,
            group: 0,
            items: matches(&self.state, "", 0),
            selected: 0,
            holding: None,
            variants: None,
            tones: false,
        });
        cx.notify();
    }
    pub fn refresh_picker(&mut self, cx: &Context<Self>) {
        if let Some(p) = &mut self.picker {
            let selected = p.items.get(p.selected).cloned();
            p.refresh(&self.state, &self.art, cx);
            if let Some(i) = selected.and_then(|s| p.items.iter().position(|k| k == &s)) {
                p.selected = i;
            }
        }
    }
    pub fn react(&mut self, p: &Post, name: &str) {
        let add = !p
            .reactions
            .iter()
            .any(|(s, user)| s == name && *user == self.me);
        if add {
            self.state.reactions.record(name);
            self.persist();
        }
        self.tools.menu.clear();
        self.request(Command::Action(p.clone(), Action::React(name.into(), add)));
    }
    fn pick(&mut self, name: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.picker
            && matches!(p.mode, Mode::Delete)
        {
            if let Some(row) = self.art.records.get(name) {
                p.mode = Mode::Confirm(row.clone());
                cx.notify();
            }
            return;
        }
        let Some(picker) = self.picker.take() else {
            return;
        };
        if let Some(id) = picker.post {
            if let Some(post) = self
                .timeline
                .rows
                .iter()
                .chain(self.timeline.parent.iter())
                .find(|p| p.id == id)
                .cloned()
            {
                self.react(&post, name);
            } else {
                self.notice = "This message is no longer visible";
            }
        } else {
            let range = self.composer.read(cx).selected_range();
            self.apply_edit(Edit::replace(range, format!(":{name}:")), w, cx);
        }
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        cx.notify();
    }
    pub fn picker_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if key == "g"
            && m.control
            && m.alt
            && !m.shift
            && !self.channel.is_empty()
            && self.tools.edit.is_none()
            && self.config.gifs.is_some()
        {
            self.open_picker(None, w, cx);
            self.open_gifs(w, cx);
            return true;
        }
        if m.control
            && m.shift
            && key == "e"
            && self.config.enabled(Feature::EmojiPicker)
            && !self.channel.is_empty()
        {
            self.open_picker(None, w, cx);
            return true;
        }
        let Some(p) = &mut self.picker else {
            return false;
        };
        if p.gifs.is_some() {
            return self.gif_key(e, w, cx);
        }
        if key == "g" && m.alt && p.offers_gifs() && self.config.gifs.is_some() {
            self.open_gifs(w, cx);
            return true;
        }
        if matches!(p.mode, Mode::Confirm(_) | Mode::Add(..)) {
            if key == "escape" {
                p.mode = Mode::Browse;
                p.input.read(cx).focus_handle(cx).focus(w, cx);
                return true;
            }
            return false;
        }
        let (cols, rows) = size(crate::chrome::viewport(w).width < px(680.));
        match key {
            "escape" => {
                self.picker = None;
                self.composer.read(cx).focus_handle(cx).focus(w, cx);
            }
            "enter" => {
                if let Some(name) = p.items.get(p.selected).cloned() {
                    self.pick(&name, w, cx);
                }
            }
            "down" | "up" => p.skip(cols, key == "up"),
            "right" | "left" if m.alt || p.input.read(cx).value().is_empty() => {
                p.skip(1, key == "left");
            }
            "pageup" | "pagedown" => p.page(cols * rows, key == "pageup"),
            _ => return false,
        }
        true
    }
}
impl Picker {
    const fn offers_gifs(&self) -> bool {
        self.post.is_none() && matches!(self.mode, Mode::Browse)
    }

    fn tabs(&self, app: &Murmur, custom: bool, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        h_flex().justify_between().children(
            GROUPS
                .iter()
                .take(if custom { CUSTOM + 1 } else { CUSTOM })
                .enumerate()
                .map(|(i, &(_, icon, name))| {
                    Button::new(("group", i))
                        .small()
                        .w(px(26.))
                        .ghost()
                        .child(symbol(icon))
                        .tooltip(name)
                        .accessibility_label(name)
                        .when(
                            i == self.group && self.input.read(cx).value().is_empty(),
                            ButtonVariants::primary,
                        )
                        .on_click(app.listen(cx, move |v, _, w, cx| {
                            if let Some(p) = &mut v.picker {
                                p.group = i;
                                p.mode = Mode::Browse;
                                v.art.message = "";
                                p.input.update(cx, |field, cx| field.set_value("", w, cx));
                                p.input.read(cx).focus_handle(cx).focus(w, cx);
                                p.refresh(&v.state, &v.art, cx);
                                cx.notify();
                            }
                        }))
                }),
        )
    }
    fn touch_tones(
        id: gpui_kit::EntityId,
        name: String,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        gpui_kit::canvas(
            |_, _, _| (),
            move |bounds, (), w, _| {
                w.on_mouse_event(move |event: &gpui_kit::LongPressEvent, phase, w, cx| {
                    if phase.capture()
                        && event.phase == gpui_kit::TouchPhase::Started
                        && bounds.contains(&event.start_position)
                    {
                        let _ = this.update(cx, |v, cx| {
                            v.in_chat(id, |v| {
                                if let Some(p) = &mut v.picker {
                                    p.variants = Some(name.clone());
                                    p.tones = true;
                                    p.holding = None;
                                    cx.notify();
                                }
                            })
                        });
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
    fn cell(
        &self,
        app: &Murmur,
        i: usize,
        name: &str,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let id = app.composer.entity_id();
        let text = app.glyph(name, 24.);
        let selected = self.selected == i;
        let choice = name.to_owned();
        let hold = choice.clone();
        let can_tone = wire::lookup(name).is_some_and(|s| {
            s.group == "tone" || wire::lookup(&format!("{name}_medium_skin_tone")).is_some()
        });
        div()
            .id(("emoji-cell", i))
            .w(px(40.))
            .h(px(39.))
            .flex_shrink_0()
            .flex()
            .justify_center()
            .items_center()
            .rounded_md()
            .when(selected, |d| d.bg(cx.theme().sidebar_accent))
            .hover(|d| d.bg(cx.theme().accent))
            .cursor_pointer()
            .when(can_tone, |d| {
                d.relative()
                    .child(Self::touch_tones(id, hold.clone(), cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        app.listen(cx, move |v, _, _, cx| {
                            if let Some(p) = &mut v.picker {
                                let name = hold.clone();
                                p.holding = Some((
                                    i,
                                    cx.spawn(async move |this, cx| {
                                        cx.background_executor()
                                            .timer(std::time::Duration::from_millis(480))
                                            .await;
                                        let _ = this.update(cx, |v, cx| {
                                            v.in_chat(id, |v| {
                                                if let Some(p) = &mut v.picker {
                                                    p.variants = Some(name);
                                                    p.tones = true;
                                                    cx.notify();
                                                }
                                            })
                                        });
                                    }),
                                ));
                            }
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        app.listen(cx, move |v, _, _, _| {
                            if let Some(p) = &mut v.picker
                                && p.holding.as_ref().is_some_and(|(key, _)| *key == i)
                            {
                                p.holding = None;
                            }
                        }),
                    )
            })
            .child(
                Button::new(("pick", i))
                    .ghost()
                    .tooltip(format!(":{name}:"))
                    .accessibility_label(format!(":{name}:"))
                    .child(text.text_xl())
                    .on_click(app.listen(cx, move |v, _, w, cx| {
                        if let Some(p) = &mut v.picker {
                            p.holding = None;
                            if p.variants.is_some() {
                                return;
                            }
                        }
                        v.pick(&choice, w, cx);
                    })),
            )
    }
}
fn base(name: &str) -> &str {
    for suffix in [
        "_medium_light_skin_tone",
        "_medium_dark_skin_tone",
        "_light_skin_tone",
        "_medium_skin_tone",
        "_dark_skin_tone",
    ] {
        if let Some(b) = name.strip_suffix(suffix) {
            return b;
        }
    }
    name
}
impl Picker {
    fn modifiers(
        &self,
        app: &Murmur,
        pref: Preference,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let variant = self.variants.as_deref().map(base);
        let sample = variant.unwrap_or("wave");
        h_flex()
            .justify_between()
            .children(Tone::ALL.into_iter().enumerate().filter_map(|(i, tone)| {
                let s = wire::lookup(sample)?.preferred(Preference { tone, ..pref });
                let single = variant.is_some();
                Some(
                    Button::new(("tone", i))
                        .ghost()
                        .child(symbol(s.glyph))
                        .tooltip(tone.name())
                        .accessibility_label(tone.name())
                        .when(tone == pref.tone, ButtonVariants::primary)
                        .on_click(app.listen(cx, move |v, _, w, cx| {
                            if single {
                                v.pick(s.name, w, cx);
                            } else if let Some(p) = &mut v.picker {
                                v.state.emoji.tone = tone;
                                p.refresh(&v.state, &v.art, cx);
                                v.persist();
                                cx.notify();
                            }
                        })),
                )
            }))
            .child(
                icon("close-tones", I::X, "Back to emoji")
                    .small()
                    .on_click(app.listen(cx, |v, _, _, cx| {
                        if let Some(p) = &mut v.picker {
                            p.tones = false;
                            p.variants = None;
                            cx.notify();
                        }
                    })),
            )
    }
    fn controls(&self, app: &Murmur, cap: usize, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let pages = self.items.len().div_ceil(cap).max(1);
        let page = self.selected / cap + 1;
        let label = self.items.get(self.selected).map_or_else(
            || "No matching emoji".to_owned(),
            |name| format!(":{name}:"),
        );
        h_flex()
            .gap_1()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().truncate().flex_1().min_w_0().child(label))
            .when(pages > 1, |d| {
                d.child(
                    icon("back-emoji", I::ChevronLeft, "Previous emoji (Page Up)")
                        .small()
                        .on_click(app.listen(cx, move |v, _, _, cx| {
                            if let Some(p) = &mut v.picker {
                                p.page(cap, true);
                                cx.notify();
                            }
                        })),
                )
                .child(format!("{page} / {pages}"))
                .child(
                    icon("next-emoji", I::ChevronRight, "Next emoji (Page Down)")
                        .small()
                        .on_click(app.listen(cx, move |v, _, _, cx| {
                            if let Some(p) = &mut v.picker {
                                p.page(cap, false);
                                cx.notify();
                            }
                        })),
                )
            })
    }
    fn search(
        &self,
        app: &Murmur,
        pref: Preference,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let gender = match pref.gender {
            Gender::Default => "🧑",
            Gender::Man => "👨",
            Gender::Woman => "👩",
        };
        let tone = wire::lookup("wave").map_or("👋", |s| s.preferred(pref).glyph);
        h_flex()
            .gap_1()
            .child(div().flex_1().min_w_0().child(Input::new(&self.input)))
            .when(self.offers_gifs() && app.config.gifs.is_some(), |d| {
                d.child(
                    Button::new("pick-gifs")
                        .small()
                        .label("GIFs")
                        .tooltip("Search GIPHY (Alt+G)")
                        .accessibility_label("Search GIFs on GIPHY")
                        .on_click(app.listen(cx, |v, _, w, cx| v.open_gifs(w, cx))),
                )
            })
            .child(
                Button::new("pick-gender")
                    .ghost()
                    .child(symbol(gender))
                    .tooltip("Change default gender")
                    .accessibility_label("Change default gender")
                    .on_click(app.listen(cx, |v, _, _, cx| {
                        if let Some(p) = &mut v.picker {
                            v.state.emoji.gender = match v.state.emoji.gender {
                                Gender::Default => Gender::Man,
                                Gender::Man => Gender::Woman,
                                Gender::Woman => Gender::Default,
                            };
                            p.refresh(&v.state, &v.art, cx);
                            v.persist();
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new("pick-tone")
                    .ghost()
                    .child(symbol(tone))
                    .tooltip("Default skin tone")
                    .accessibility_label("Choose default skin tone")
                    .on_click(app.listen(cx, |v, _, _, cx| {
                        if let Some(p) = &mut v.picker {
                            p.tones = !p.tones;
                            p.variants = None;
                            cx.notify();
                        }
                    })),
            )
            .child(
                icon("close-picker", I::X, "Close (Escape)")
                    .small()
                    .on_click(app.listen(cx, |v, _, w, cx| {
                        v.picker = None;
                        v.composer.read(cx).focus_handle(cx).focus(w, cx);
                        cx.notify();
                    })),
            )
    }
    pub fn render(
        &self,
        compact: bool,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let pref = app.state.emoji;
        let (cols, rows) = size(compact);
        let cap = cols * rows;
        let start = self.selected / cap * cap;
        v_flex()
            .id("emoji-picker")
            .absolute()
            .right(px(8.))
            .bottom(px(if app.frame.standard { 126. } else { 70. }))
            .w_full()
            .max_w(px(if compact { 350. } else { 390. }))
            .p_3()
            .gap_2()
            .rounded_xl()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(app.listen(cx, |v, _, _, cx| {
                v.picker = None;
                cx.notify();
            }))
            .when(self.gifs.is_none() && !app.art.message.is_empty(), |d| {
                d.child(div().text_sm().child(app.art.message))
            })
            .map(|d| {
                if let Some(gifs) = &self.gifs {
                    d.child(gifs.render(compact, app, cx))
                } else if matches!(self.mode, Mode::Add(..) | Mode::Confirm(_)) {
                    d.child(self.form(app, cx))
                } else {
                    d.child(self.search(app, pref, cx))
                        .map(|d| {
                            if self.tones {
                                d.child(self.modifiers(app, pref, cx))
                            } else {
                                d.child(self.tabs(
                                    app,
                                    app.config.enabled(Feature::CustomEmoji),
                                    cx,
                                ))
                            }
                        })
                        .child(v_flex().h(px(if compact { 117. } else { 195. })).children(
                            (0..rows).map(|row| {
                                let offset = start + row * cols;
                                h_flex().children(
                                    self.items
                                        .iter()
                                        .enumerate()
                                        .skip(offset)
                                        .take(cols)
                                        .map(|(i, name)| self.cell(app, i, name, cx)),
                                )
                            }),
                        ))
                        .when(self.group == CUSTOM, |d| d.child(self.tools(app, cx)))
                        .child(self.controls(app, cap, cx))
                }
            })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_alias_first_and_no_spurious_gender_variations() {
        let mut state = Workspace::default();
        assert_eq!(matches(&state, "", 0)[..3], ["+1", "fire", "heart"]);
        assert_eq!(matches(&state, ":thumbsup:", 0)[0], "+1");
        assert_eq!(
            matches(&state, "rolling floor", 0)[0],
            "rolling_on_the_floor_laughing"
        );
        assert_eq!(matches(&state, "woman-shrugging", 2)[0], "woman-shrugging");
        state.emoji.gender = Gender::Woman;
        state.emoji.tone = Tone::MediumDark;
        let people = matches(&state, "", 2);
        assert!(
            people
                .iter()
                .any(|s| s == "woman-shrugging_medium_dark_skin_tone")
        );
        assert!(!people.iter().any(|s| s == "man-shrugging"));
        assert_eq!(base(&people[0]), "wave");
    }
}
