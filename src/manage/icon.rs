use super::{Confirm, Info, Murmur, Panel, Request, Tab};
use gpui_kit::{
    Entity, ExternalPaths, Image, PathPromptOptions, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        avatar::Avatar,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{manage::Right, teams::icon::Prepared};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Candidate {
    file: Prepared,
    image: Entity<Arc<Image>>,
}

impl Panel {
    pub(super) fn changed_icon(&mut self, version: i64) {
        if let Some(info) = &mut self.info {
            info.icon_version = version;
        }
        self.candidate = None;
        self.message = if version == 0 {
            "Team icon removed"
        } else {
            "Team icon updated"
        }
        .into();
    }

    pub(super) fn can_change_icon(&self) -> bool {
        self.scope.team()
            && self.tab == Tab::Details
            && self.pending.is_none()
            && self.confirm.is_none()
            && self
                .info
                .as_ref()
                .is_some_and(|info| info.allows(Right::Edit))
    }

    fn image_buttons(&self, info: &Info, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let busy = !self.can_change_icon() || self.decoding.is_some();
        let staged = self.candidate.is_some();
        let choose = Button::new("pick-team-icon")
            .small()
            .icon(I::Image)
            .label(if staged || info.icon_version > 0 {
                "Change icon…"
            } else {
                "Upload icon…"
            })
            .tooltip("Choose an image (Ctrl+U)")
            .disabled(busy)
            .on_click(cx.listener(|v, _, _, cx| v.pick_team_icon(cx)));
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(choose)
            .when(staged, |d| {
                d.child(
                    Button::new("apply-icon")
                        .small()
                        .primary()
                        .label("Use icon")
                        .tooltip("Apply the preview (Ctrl+Enter)")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, _, cx| v.upload_icon(cx))),
                )
                .child(
                    Button::new("discard-icon")
                        .small()
                        .ghost()
                        .label("Discard")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, _, cx| v.discard_icon(cx))),
                )
            })
            .when(!staged && info.icon_version > 0, |d| {
                d.child(
                    Button::new("remove-team-icon")
                        .small()
                        .ghost()
                        .icon(I::Trash)
                        .label("Remove icon")
                        .tooltip("Remove the team icon (Ctrl+Shift+Delete)")
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, w, cx| v.remove_icon(w, cx))),
                )
            })
    }

    pub(super) fn icon_section(
        &self,
        info: &Info,
        app: &Murmur,
        cx: &Context<Murmur>,
    ) -> impl IntoElement + use<> {
        let image = self
            .candidate
            .as_ref()
            .map(|p| p.image.read(cx).clone())
            .or_else(|| app.team_image(&info.team_id, info.icon_version, cx));
        let hint = if self.decoding.is_some() {
            "Preparing preview…"
        } else if self.candidate.is_some() {
            "Preview only. Use icon applies this picture to the team."
        } else {
            "Drop a PNG, JPEG or BMP here. The center square will be used."
        };
        let details = v_flex().min_w_0().flex_1().gap_1().child("Team icon").when(
            info.allows(Right::Edit),
            |d| {
                d.child(self.image_buttons(info, cx)).child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint),
                )
            },
        );
        h_flex()
            .id("team-picture")
            .w_full()
            .p_3()
            .gap_3()
            .bg(cx.theme().muted)
            .rounded_lg()
            .child(image.map_or_else(
                || {
                    Avatar::new()
                        .name(info.fields.display.clone())
                        .with_size(px(60.))
                        .into_any_element()
                },
                |pic| {
                    gpui_kit::img(pic)
                        .size(px(60.))
                        .rounded_lg()
                        .into_any_element()
                },
            ))
            .child(details)
            .when(self.can_change_icon(), |d| {
                d.on_drag_move::<ExternalPaths>(crate::files::native_drag)
                    .drag_over::<ExternalPaths>(|d, _, _, cx| d.bg(cx.theme().accent))
                    .on_drop(cx.listener(|v, paths: &ExternalPaths, _, cx| {
                        v.prepare_icon(paths.paths(), cx);
                        cx.stop_propagation();
                    }))
            })
    }
}

impl Murmur {
    pub(super) fn pick_team_icon(&self, cx: &Context<Self>) {
        let Some(form) = self.manage.as_ref().filter(|f| f.can_change_icon()) else {
            return;
        };
        let editor = form.name.entity_id();
        let expected = form.info.as_ref().map(|info| info.icon_version);
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose team icon".into()),
        });
        cx.spawn(async move |this, cx| {
            let selection = prompt.await;
            let _ = this.update(cx, |v, cx| {
                let Some(form) = v
                    .manage
                    .as_mut()
                    .filter(|f| f.name.entity_id() == editor && f.can_change_icon())
                else {
                    return;
                };
                if form.info.as_ref().map(|info| info.icon_version) != expected {
                    form.message =
                        "The icon changed while you were choosing a file. Select it again.".into();
                    cx.notify();
                    return;
                }
                match selection {
                    Ok(Ok(Some(files))) => v.prepare_icon(&files, cx),
                    Ok(Ok(None)) => {}
                    _ => form.message = "Cannot open file picker".into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn prepare_icon(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let Some(form) = self.manage.as_mut().filter(|f| f.can_change_icon()) else {
            return;
        };
        let [path] = paths else {
            form.message = "Choose one picture".into();
            cx.notify();
            return;
        };
        self.tools.ticket = self.tools.ticket.wrapping_add(1);
        let id = self.tools.ticket;
        form.decoding = Some(id);
        form.message.clear();
        let source = path.clone();
        let limit = self.config.max_file_size;
        let worker = cx.background_spawn(async move { Prepared::read(&source, limit) });
        cx.spawn(async move |this, cx| {
            let ready = worker.await;
            let _ = this.update(cx, |v, cx| {
                if let Some(form) = v.manage.as_mut().filter(|f| f.decoding == Some(id)) {
                    form.decoding = None;
                    match ready {
                        Ok(file) => {
                            let image = crate::gallery::temporary(file.preview(), cx);
                            form.candidate = Some(Candidate { file, image });
                        }
                        Err(message) => form.message = message.into(),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn discard_icon(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.manage {
            f.candidate = None;
            f.decoding = None;
            f.message.clear();
        }
        cx.notify();
    }
    pub(super) fn upload_icon(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self
            .manage
            .as_ref()
            .filter(|f| f.can_change_icon() && f.decoding.is_none())
            && let (Some(info), Some(candidate)) = (&f.info, &f.candidate)
        {
            self.manage_send(
                Request::Icon(info.icon_version, Some(candidate.file.clone())),
                cx,
            );
        }
    }

    pub(super) fn remove_icon(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self
            .manage
            .as_mut()
            .filter(|f| f.can_change_icon() && f.decoding.is_none() && f.candidate.is_none())
            && let Some(info) = &f.info
            && info.icon_version > 0
        {
            f.confirm = Some(Confirm {
                title: "Remove team icon?".into(),
                message: format!(
                    "{} will return to its default icon for all members.",
                    info.fields.display
                ),
                label: "Remove icon",
                request: Request::Icon(info.icon_version, None),
            });
            w.blur(cx);
            cx.notify();
        }
    }
}
