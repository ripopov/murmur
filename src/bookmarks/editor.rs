use super::{Action, Bookmark, Murmur, Request, Target};
use crate::input;
use gpui_kit::{
    Entity, Focusable, PathPromptOptions, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Attachment, Feature,
    bookmarks::{Form, Source},
};
use std::path::PathBuf;

pub(super) struct Editor {
    old: Option<Box<Bookmark>>,
    name: Entity<InputState>,
    emoji: Entity<InputState>,
    link: Option<Entity<InputState>>,
    path: Option<PathBuf>,
}
impl Murmur {
    pub(super) fn edit_bookmark(
        &mut self,
        edit: bool,
        file: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bar = &self.bookmarks;
        let old = if edit {
            let Some(row) = bar
                .current()
                .filter(|r| !r.managed() && !matches!(r.target, Target::Unavailable))
            else {
                return;
            };
            if !bar.can(Action::Edit) {
                return;
            }
            Some(Box::new(row.clone()))
        } else {
            if !bar.can(Action::Add)
                || bar.rows.len() >= murmur_core::bookmarks::LIMIT
                || (file && !self.config.enabled(Feature::Uploads))
            {
                return;
            }
            None
        };
        let file = file
            || old
                .as_ref()
                .is_some_and(|r| matches!(r.target, Target::File(_)));
        let name = input("Display name", w, cx);
        let emoji = input("Emoji or :shortcode:", w, cx);
        let link = (!file).then(|| input("https://", w, cx));
        if let Some(b) = &old {
            name.update(cx, |v, cx| v.set_value(b.name.clone(), w, cx));
            emoji.update(cx, |v, cx| v.set_value(b.emoji.clone(), w, cx));
            if let (Some(field), Target::Link(url)) = (&link, &b.target) {
                field.update(cx, |v, cx| v.set_value(url.clone(), w, cx));
            }
        }
        let first = if edit {
            &name
        } else {
            link.as_ref().unwrap_or(&name)
        };
        first.read(cx).focus_handle(cx).focus(w, cx);
        self.bookmarks.editor = Some(Editor {
            old,
            name,
            emoji,
            link,
            path: None,
        });
        self.bookmarks.error = "";
        cx.notify();
    }
    fn pick_bookmark_file(&self, window: &Window, cx: &Context<Self>) {
        let Some(form) = self.bookmarks.editor.as_ref() else {
            return;
        };
        let identity = form.name.entity_id();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose bookmark file".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let reply = prompt.await;
            let _ = this.update_in(cx, |v, w, cx| {
                let Some(form) = v
                    .bookmarks
                    .editor
                    .as_mut()
                    .filter(|f| f.name.entity_id() == identity)
                else {
                    return;
                };
                match reply {
                    Ok(Ok(Some(mut selection))) => {
                        if let Some(path) = selection.pop() {
                            form.choose(path, w, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => v.bookmarks.error = "Could not open the file picker",
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn save_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.bookmarks.editor else {
            return;
        };
        let action = if editor.old.is_some() {
            Action::Edit
        } else {
            Action::Add
        };
        if !self.bookmarks.can(action) {
            return;
        }
        let cmd = Request::Save(editor.old.clone(), editor.form(cx));
        self.write_bookmark(cmd);
        cx.notify();
    }
}
impl Editor {
    fn choose(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Murmur>) {
        if self.name.read(cx).value().trim().is_empty() {
            let title = Attachment::local(path.clone())
                .name
                .chars()
                .take(64)
                .collect::<String>();
            self.name.update(cx, |s, cx| s.set_value(title, w, cx));
        }
        self.path = Some(path);
    }
    fn form(&self, cx: &Context<Murmur>) -> Form {
        let source = self.link.as_ref().map_or_else(
            || self.path.clone().map_or(Source::KeepFile, Source::File),
            |link| Source::Link(link.read(cx).value().to_string()),
        );
        Form {
            name: self.name.read(cx).value().to_string(),
            emoji: self.emoji.read(cx).value().to_string(),
            source,
        }
    }
    fn file_name(&self) -> String {
        if let Some(path) = &self.path {
            return Attachment::local(path.clone()).name;
        }
        if let Some(Target::File(file)) = self.old.as_ref().map(|b| &b.target) {
            return file.name.clone();
        }
        "Select or drop one file here".into()
    }
    fn file_target(
        &self,
        busy: bool,
        uploads: bool,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        h_flex()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .px_3()
            .py_4()
            .id("bookmark-drop")
            .child(div().flex_1().truncate().child(self.file_name()))
            .child(
                Button::new("pick-file")
                    .label("Choose file")
                    .icon(I::Paperclip)
                    .small()
                    .disabled(busy || !uploads)
                    .on_click(cx.listener(|v, _, w, cx| v.pick_bookmark_file(w, cx))),
            )
            .when(!busy && uploads, |d| {
                d.on_drag_move::<gpui_kit::ExternalPaths>(crate::files::native_drag)
                    .drag_over::<gpui_kit::ExternalPaths>(|d, _, _, cx| d.bg(cx.theme().accent))
                    .on_drop(cx.listener(|v, paths: &gpui_kit::ExternalPaths, w, cx| {
                        if let [path] = paths.paths()
                            && let Some(f) = &mut v.bookmarks.editor
                        {
                            f.choose(path.clone(), w, cx);
                            v.bookmarks.error = "";
                        } else {
                            v.bookmarks.error = "Choose one file";
                        }
                        cx.notify();
                    }))
            })
    }
    pub(super) fn render(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let writing = app.bookmarks.writing.as_ref();
        let busy = writing.is_some();
        let uploads = app.config.enabled(Feature::Uploads);
        let subheading = if self.old.is_some() {
            "Edit bookmark"
        } else if self.link.is_some() {
            "Bookmark a link"
        } else {
            "Bookmark a file"
        };
        v_flex()
            .gap_3()
            .w_full()
            .text_sm()
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(subheading),
            )
            .when_some(self.link.as_ref(), |d, input| {
                d.child("Link")
                    .child(Input::new(input).tab_index(0).disabled(busy))
            })
            .when(self.link.is_none(), |d| {
                d.child(self.file_target(busy, uploads, cx))
            })
            .child("Name")
            .child(Input::new(&self.name).tab_index(1).disabled(busy))
            .child("Emoji (optional)")
            .child(Input::new(&self.emoji).tab_index(2).disabled(busy))
            .when(!busy, |d| {
                d.child(
                    h_flex().flex_wrap().gap_1().children(
                        [
                            "star",
                            "rocket",
                            "memo",
                            "calendar",
                            "books",
                            "pushpin",
                            "bulb",
                            "bar_chart",
                            "white_check_mark",
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| {
                            Button::new(("quick-emoji", i))
                                .small()
                                .ghost()
                                .accessibility_label(name)
                                .child(app.glyph(name, 18.))
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    if let Some(f) = &v.bookmarks.editor {
                                        f.emoji.update(cx, |e, cx| e.set_value(name, w, cx));
                                    }
                                }))
                        }),
                    ),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .pt_2()
                    .child(
                        div()
                            .flex_1()
                            .text_color(cx.theme().muted_foreground)
                            .child(writing.map_or_else(
                                || "Shared with channel members".to_owned(),
                                |(_, p)| crate::transfers::label(*p),
                            )),
                    )
                    .child(
                        Button::new("stop-edit")
                            .label("Cancel")
                            .disabled(writing.is_some_and(|(c, _)| !c.active()))
                            .on_click(cx.listener(|v, _, w, cx| v.close_bookmarks(w, cx))),
                    )
                    .child(
                        Button::new("save-bookmark")
                            .primary()
                            .label("Save")
                            .tooltip("Save (Ctrl+S)")
                            .disabled(busy)
                            .on_click(cx.listener(|v, _, _, cx| v.save_bookmark(cx))),
                    ),
            )
            .max_w(px(620.))
    }
}
