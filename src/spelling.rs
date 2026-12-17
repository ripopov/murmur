//! The current composer owns every range, suggestion and check. Only language
//! settings and the personal dictionary are shared across an account's panes.
mod menu;
mod view;

use crate::{Murmur, markup::Edit};
use gpui_kit::{
    Action, Focusable, HighlightStyle, KeystrokeEvent, Task, UnderlineStyle, Window,
    component::{ActiveTheme, input::TextDecoration},
    prelude::*,
    px,
};
use murmur_core::{
    spelling::{self, Miss, Report},
    transfer::Id,
};
use std::{collections::HashMap, time::Duration};

#[derive(Default, PartialEq, Eq)]
enum Status {
    #[default]
    Ready,
    Checking,
    Unavailable,
}

#[derive(Default)]
pub struct Proof {
    generation: Id,
    report: Report,
    hints: HashMap<String, Vec<String>>,
    status: Status,
    open: bool,
    languages: bool,
    cursor: usize,
    choice: usize,
    task: Option<Task<()>>,
    suggestions: Option<Task<()>>,
}

#[derive(Clone, PartialEq)]
enum Command {
    Review(Option<Miss>),
    Settings,
    Toggle,
    Automatic,
    Language(String),
    Ignore(Miss),
    Add(Miss),
    Remove(String),
    Replace(Miss, String),
}

#[derive(Clone, PartialEq, Action)]
#[action(no_json, no_register)]
pub struct SpellingAction {
    generation: Id,
    command: Command,
}

impl Proof {
    const fn action(&self, command: Command) -> SpellingAction {
        SpellingAction {
            generation: self.generation,
            command,
        }
    }
    fn current(&self) -> Option<&Miss> {
        self.report.misses.get(self.cursor)
    }
    fn choices(&self) -> Option<&[String]> {
        self.hints.get(&self.current()?.word).map(Vec::as_slice)
    }
}

impl Murmur {
    pub fn proofread(&mut self, typing: bool, cx: &mut Context<Self>) {
        let pane = self.composer.entity_id();
        let generation = Id::new_v4();
        let proof = &mut self.proof;
        proof.generation = generation;
        proof.suggestions = None;
        proof.task = None;
        proof.cursor = 0;
        proof.choice = 0;
        if typing {
            proof.open = false;
            proof.languages = false;
        }
        proof.report.misses.clear();
        proof.status = Status::Ready;
        let settings = &self.state.spelling;
        let text = self.composer.read(cx).value();
        if !settings.enabled || text.is_empty() {
            proof.hints.clear();
            proof.report.active.clear();
            self.composer
                .update(cx, |field, cx| field.set_decorations(Vec::new(), cx));
            if !proof.report.available.is_empty() || typing {
                return;
            }
        }
        let settings = settings.clone();
        proof.status = Status::Checking;
        proof.task = Some(cx.spawn(async move |this, cx| {
            if typing {
                cx.background_executor()
                    .timer(Duration::from_millis(240))
                    .await;
            }
            let result = spelling::check(settings, text.to_string()).await;
            let _ = this.update(cx, |v, cx| {
                v.in_chat(pane, |v| {
                    if v.proof.generation != generation || v.composer.read(cx).value() != text {
                        return;
                    }
                    let unavailable = result.is_err();
                    v.accept_proof(result.unwrap_or_default(), cx);
                    if unavailable {
                        v.proof.status = Status::Unavailable;
                    }
                })
            });
        }));
    }

    fn accept_proof(&mut self, report: Report, cx: &mut Context<Self>) {
        let style = HighlightStyle {
            underline: Some(UnderlineStyle {
                thickness: px(1.3),
                color: Some(cx.theme().danger),
                wavy: true,
            }),
            ..HighlightStyle::default()
        };
        let decorations = report
            .misses
            .iter()
            .map(|m| TextDecoration::new(m.range.clone(), style))
            .collect();
        self.composer
            .update(cx, |input, cx| input.set_decorations(decorations, cx));
        let proof = &mut self.proof;
        if report.active != proof.report.active {
            proof.hints.clear();
        }
        proof
            .hints
            .retain(|word, _| report.misses.iter().any(|m| m.word == *word));
        proof.report = report;
        proof.status = Status::Ready;
        self.fetch_spellings(cx);
        cx.notify();
    }

    fn fetch_spellings(&mut self, cx: &Context<Self>) {
        let pane = self.composer.entity_id();
        let proof = &mut self.proof;
        let generation = proof.generation;
        let active = proof.report.active.clone();
        let mut words = Vec::new();
        // Keep the immediate menu fast without generating suggestions for
        // a whole pasted document. F7 and the menu can request any other word.
        for miss in proof.current().into_iter().chain(&proof.report.misses) {
            if !proof.hints.contains_key(&miss.word) && !words.contains(&miss.word) {
                words.push(miss.word.clone());
                if words.len() == 4 {
                    break;
                }
            }
        }
        if words.is_empty() {
            return;
        }
        proof.suggestions = Some(cx.spawn(async move |this, cx| {
            for word in words {
                let alternatives = spelling::suggest(active.clone(), word.clone())
                    .await
                    .unwrap_or_default();
                let _ = this.update(cx, |v, cx| {
                    v.in_chat(pane, |v| {
                        if v.proof.generation == generation {
                            v.proof.hints.insert(word, alternatives);
                            cx.notify();
                        }
                    })
                });
            }
        }));
    }

    fn current_word(&self, miss: &Miss, cx: &Context<Self>) -> bool {
        self.composer.read(cx).value().get(miss.range.clone()) == Some(&*miss.word)
            && self.proof.report.at(miss.range.start) == Some(miss)
    }
    pub fn spelling_action(
        &mut self,
        action: &SpellingAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.proof.generation != action.generation {
            return;
        }
        match &action.command {
            Command::Replace(miss, replacement) => {
                if self.current_word(miss, cx) {
                    self.proof.open = false;
                    self.apply_edit(
                        Edit::replace(miss.range.clone(), replacement.clone()),
                        w,
                        cx,
                    );
                }
                return;
            }
            Command::Review(miss) => {
                if let Some(miss) = miss {
                    self.proof.cursor = self
                        .proof
                        .report
                        .misses
                        .iter()
                        .position(|m| m == miss)
                        .unwrap_or_default();
                }
                self.open_spelling(false, w, cx);
                return;
            }
            Command::Settings => {
                self.open_spelling(true, w, cx);
                return;
            }
            Command::Ignore(miss) | Command::Add(miss) => {
                if !self.current_word(miss, cx) {
                    return;
                }
                self.state
                    .spelling
                    .remember(&miss.word, matches!(action.command, Command::Add(_)));
            }
            Command::Remove(word) => self.state.spelling.forget(word),
            Command::Toggle => self.state.spelling.enabled = !self.state.spelling.enabled,
            Command::Language(tag) => self
                .state
                .spelling
                .toggle(tag, &self.proof.report.available),
            Command::Automatic => {
                self.state.spelling.languages.clear();
                self.state.spelling.enabled = true;
            }
        }
        self.persist();
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        // Wait until in_chat restores the primary pane before refreshing every editor.
        let owner = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = owner.update(cx, |v, cx| {
                for id in v.panes.composers() {
                    v.in_chat(id, |v| v.proofread(false, cx));
                }
                v.proofread(false, cx);
                cx.notify();
            });
        });
    }

    pub fn open_spelling(&mut self, languages: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.proof.open = true;
        self.proof.languages = languages;
        self.proof.choice = 0;
        self.completion.clear();
        self.composer.read(cx).focus_handle(cx).focus(w, cx);
        if self.proof.report.available.is_empty() && self.proof.status != Status::Checking {
            self.proofread(false, cx);
        } else if !languages {
            self.fetch_spellings(cx);
        }
        cx.notify();
    }
    pub fn spelling_key(
        &mut self,
        e: &KeystrokeEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if key == "f7" && !mods.alt {
            if self.proof.open && !mods.control && !self.proof.languages {
                self.move_word(mods.shift, cx);
            } else {
                self.open_spelling(mods.control, w, cx);
            }
            return true;
        }
        if !self.proof.open {
            return false;
        }
        if key == "escape" {
            self.proof.open = false;
            cx.notify();
            return true;
        }
        if !self.composer.read(cx).focus_handle(cx).is_focused(w) {
            return false;
        }
        if self.proof.languages {
            return matches!(key, "enter" | "return");
        }
        let choices = self.proof.choices().unwrap_or_default();
        let n = choices.len();
        match key {
            "up" | "down" if !mods.control => self.move_word(key == "up", cx),
            "left" | "right" if n > 0 && !mods.control => {
                self.proof.choice = (self.proof.choice + if key == "left" { n - 1 } else { 1 }) % n;
            }
            "enter" | "return" => {
                if let (Some(miss), Some(word)) =
                    (self.proof.current(), choices.get(self.proof.choice))
                {
                    let action = self
                        .proof
                        .action(Command::Replace(miss.clone(), word.clone()));
                    self.spelling_action(&action, w, cx);
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }
    fn move_word(&mut self, back: bool, cx: &mut Context<Self>) {
        let n = self.proof.report.misses.len();
        if n > 0 {
            self.proof.cursor = (self.proof.cursor + if back { n - 1 } else { 1 }) % n;
            self.proof.choice = 0;
            self.fetch_spellings(cx);
        }
        cx.notify();
    }
}
