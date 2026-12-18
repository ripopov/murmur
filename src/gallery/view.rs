use super::Viewer;
use crate::{Murmur, theme::icon};
use gpui_kit::{
    FontWeight, MouseButton, MouseMoveEvent, Pixels, Point, ScrollEvent, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div, img,
    prelude::*,
    px, relative,
};

pub(super) struct Camera {
    magnification: f32,
    offset: (f32, f32),
    drag: Option<Point<Pixels>>,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            magnification: 1.,
            offset: (0., 0.),
            drag: None,
        }
    }
}
struct Frame {
    width: f32,
    height: f32,
    left: f32,
    top: f32,
    scale: f32,
}
impl Camera {
    fn frame(&self, (width, height): (u16, u16), area: (f32, f32)) -> Frame {
        let (w, h) = (f32::from(width.max(1)), f32::from(height.max(1)));
        let fit = (area.0 / w).min(area.1 / h).clamp(0.0001, 1.);
        let scale = fit * self.magnification;
        let width = w * scale;
        let height = h * scale;
        let dx = ((width - area.0) / 2.).max(0.);
        let dy = ((height - area.1) / 2.).max(0.);
        Frame {
            width,
            height,
            scale,
            left: self.offset.0.clamp(-dx, dx) - width / 2.,
            top: self.offset.1.clamp(-dy, dy) - height / 2.,
        }
    }
    fn zoom(&mut self, by: f32) {
        if by == 0. {
            *self = Self::default();
            return;
        }
        let next = (self.magnification * by).clamp(0.25, 32.);
        let factor = next / self.magnification;
        self.offset.0 *= factor;
        self.offset.1 *= factor;
        self.magnification = next;
        if next <= 1. {
            self.offset = (0., 0.);
        }
    }
    fn drag(&mut self, position: Point<Pixels>, size: (u16, u16), area: (f32, f32)) {
        if let Some(from) = self.drag.replace(position) {
            self.offset.0 += f32::from(position.x - from.x);
            self.offset.1 += f32::from(position.y - from.y);
            let f = self.frame(size, area);
            self.offset = (f.left + f.width / 2., f.top + f.height / 2.);
        }
    }
}
impl Murmur {
    pub(super) fn zoom_image(&mut self, factor: f32) {
        if let Some(viewer) = &mut self.gallery.viewer {
            if let Some(doc) = &mut viewer.document
                && doc.text()
            {
                doc.zoom(factor);
            } else {
                viewer.slide.camera.zoom(factor);
            }
        }
    }
    fn image_stage(
        viewer: &Viewer,
        area: (f32, f32),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let slide = &viewer.slide;
        let size = slide.image.as_ref().map(|pic| pic.size);
        let (index, _) = viewer.position();
        let kind = if viewer.document.is_some() {
            "Preparing document…"
        } else {
            "Loading image…"
        };
        div()
            .id("image-stage")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .bg(crate::theme::panel(cx))
            .on_scroll(cx.listener(|v, e: &ScrollEvent, w, cx| {
                let delta = e.delta.pixel_delta(px(24.)).y;
                if delta == px(0.) {
                    return;
                }
                if e.modifiers.control {
                    v.zoom_image(if delta > px(0.) { 1.25 } else { 0.8 });
                } else {
                    v.step_image(delta < px(0.), w, cx);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &gpui_kit::MouseDownEvent, _, cx| {
                    if let Some(viewer) = &mut v.gallery.viewer {
                        let camera = &mut viewer.slide.camera;
                        if e.click_count == 2 {
                            camera.zoom(if camera.magnification > 1. { 0. } else { 2. });
                            cx.notify();
                        } else {
                            camera.drag = Some(e.position);
                        }
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                if let Some(viewer) = &mut v.gallery.viewer
                    && let Some(size) = size
                {
                    let camera = &mut viewer.slide.camera;
                    if e.dragging() && camera.drag.is_some() {
                        camera.drag(e.position, size, area);
                        cx.notify();
                    } else {
                        camera.drag = None;
                    }
                }
            }))
            .map(|d| {
                if let Some(pic) = &slide.image {
                    let f = slide.camera.frame(pic.size, area);
                    d.child(
                        img(pic.shown.clone())
                            .id(("gallery-frame", pic.shown.id()))
                            .absolute()
                            .left(relative(0.5))
                            .top(relative(0.5))
                            .ml(px(f.left))
                            .mt(px(f.top))
                            .w(px(f.width))
                            .h(px(f.height)),
                    )
                } else {
                    d.child(
                        v_flex()
                            .size_full()
                            .justify_center()
                            .items_center()
                            .gap_3()
                            .when(slide.status.is_empty(), |d| d.child(kind))
                            .when(!slide.status.is_empty(), |d| {
                                d.child(slide.status).child(
                                    Button::new("retry-image").label("Try again").on_click(
                                        cx.listener(move |v, _, w, cx| {
                                            v.select_page(index, w, cx);
                                            cx.notify();
                                        }),
                                    ),
                                )
                            }),
                    )
                }
            })
    }
    fn image_controls(
        viewer: &Viewer,
        area: (f32, f32),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let slide = &viewer.slide;
        let disabled = slide.image.is_none() && !viewer.text();
        let (index, total) = viewer.position();
        let label = viewer.document.as_ref().map_or_else(
            || format!("{} / {total}", index + 1),
            |doc| format!("{} {} / {total}", doc.unit(), index + 1),
        );
        let zoom = if let Some(doc) = &viewer.document
            && doc.text()
        {
            format!("{:.0}%", doc.scale * 100.)
        } else {
            slide.image.as_ref().map_or_else(
                || "Fit".to_owned(),
                |pic| format!("{:.0}%", slide.camera.frame(pic.size, area).scale * 100.),
            )
        };
        h_flex()
            .w_full()
            .justify_center()
            .gap_2()
            .px_2()
            .py_2()
            .flex_wrap()
            .child(
                icon(
                    "previous-image",
                    I::ChevronLeft,
                    "Previous (Left or Page Up)",
                )
                .disabled(index == 0)
                .on_click(cx.listener(|v, _, w, cx| {
                    v.step_image(false, w, cx);
                    cx.notify();
                })),
            )
            .child(div().text_sm().child(label))
            .child(
                icon("next-image", I::ChevronRight, "Next (Right or Page Down)")
                    .disabled(index + 1 >= total)
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.step_image(true, w, cx);
                        cx.notify();
                    })),
            )
            .child(div().h(px(22.)).w(px(1.)).bg(cx.theme().border))
            .child(
                icon("zoom-out", I::ZoomOut, "Zoom out (−)")
                    .disabled(disabled)
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.zoom_image(0.8);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("fit-image")
                    .small()
                    .ghost()
                    .label(zoom)
                    .w(px(64.))
                    .tooltip("Fit to window (Ctrl+0)")
                    .disabled(disabled)
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.zoom_image(0.);
                        cx.notify();
                    })),
            )
            .child(
                icon("zoom-in", I::ZoomIn, "Zoom in (+)")
                    .disabled(disabled)
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.zoom_image(1.25);
                        cx.notify();
                    })),
            )
            .when(!viewer.text(), |d| {
                d.child(
                    icon("rotate-image", I::RotateCw, "Rotate clockwise (Ctrl+R)")
                        .disabled(disabled || slide.busy)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.transform_image(false, cx);
                            cx.notify();
                        })),
                )
            })
            .child(
                icon("maximize-image", I::Maximize, "Toggle fullscreen (F11)")
                    .on_click(|_, w, _| w.toggle_fullscreen()),
            )
    }
    fn gallery_title(viewer: &Viewer, cx: &Context<Self>) -> impl IntoElement + use<> {
        let detail = viewer
            .document
            .as_ref()
            .map(super::document::Document::info)
            .or_else(|| {
                viewer.slide.image.as_ref().map(|pic| {
                    format!(
                        "{} × {}{}",
                        pic.size.0,
                        pic.size.1,
                        if pic.preview { " · Preview" } else { "" }
                    )
                })
            });
        v_flex()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(viewer.current().name.clone()),
            )
            .when_some(detail, |d, s| {
                d.child(
                    div()
                        .truncate()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(s),
                )
            })
    }
    fn save_gallery_button(saved: bool, cx: &Context<Self>) -> Button {
        let button = if saved {
            icon("show-image", I::FolderOpen, "Show in folder (Ctrl+S)")
        } else {
            Button::new("save-image")
                .small()
                .ghost()
                .label("Save as")
                .tooltip("Save original as (Ctrl+S)")
        };
        button.on_click(cx.listener(|v, _, _, cx| v.save_image(cx)))
    }
    pub fn gallery_view(&self, w: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let size = crate::chrome::viewport(w);
        let area = (
            (f32::from(size.width) - 44.).max(1.),
            (f32::from(size.height) - 162.).max(1.),
        );
        v_flex()
            .size_full()
            .when_some(self.gallery.viewer.as_ref(), |d, viewer| {
                let file = viewer.current();
                let slide = &viewer.slide;
                let saved = self.transfers.saved(&file.id).is_some();
                let ready = slide.image.is_some() || viewer.text();
                let progress = self.transfers.downloading(&file.id).map_or_else(
                    || slide.status.to_owned(),
                    |(_, p)| crate::transfers::label(p),
                );
                d.child(
                    h_flex()
                        .px_4()
                        .gap_2()
                        .h(px(62.))
                        .flex_shrink_0()
                        .w_full()
                        .child(Self::gallery_title(viewer, cx))
                        .when(ready, |b| {
                            b.child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().primary)
                                    .child(progress),
                            )
                        })
                        .when(
                            viewer
                                .document
                                .as_ref()
                                .is_some_and(super::document::Document::toggle_available),
                            |d| {
                                d.child(
                                    Button::new("document-text")
                                        .small()
                                        .label(if viewer.text() { "Slide" } else { "Text" })
                                        .tooltip("Switch between slide and text (T)")
                                        .on_click(cx.listener(|v, _, w, cx| {
                                            v.toggle_document_text(w, cx);
                                        })),
                                )
                            },
                        )
                        .child(
                            icon(
                                "copy-image",
                                I::Copy,
                                if viewer.text() {
                                    "Copy text (Ctrl+C)"
                                } else {
                                    "Copy image (Ctrl+C)"
                                },
                            )
                            .disabled(!ready || slide.busy)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.copy_page(cx);
                                cx.notify();
                            })),
                        )
                        .child(self.download_button(file, cx))
                        .child(Self::save_gallery_button(saved, cx))
                        .child(
                            icon("close-image", I::X, "Close gallery (Escape)")
                                .on_click(cx.listener(|v, _, w, cx| v.close_image(w, cx))),
                        ),
                )
                .map(|d| {
                    if let Some(doc) = &viewer.document
                        && doc.text()
                    {
                        d.child(doc.body(cx))
                    } else {
                        d.child(Self::image_stage(viewer, area, cx))
                    }
                })
                .child(Self::image_controls(viewer, area, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_resize_drag_zoom_and_reset_preserve_aspect_ratio() {
        let mut camera = Camera::default();
        let size = (1200, 600);
        let small = (900., 600.);
        let fit = camera.frame(size, small);
        assert!((fit.scale - 0.75).abs() < 0.001);
        assert!(camera.frame(size, (1000., 650.)).scale > fit.scale);
        assert!((camera.frame((12, 12), small).scale - 1.).abs() < 0.001);
        camera.zoom(2.);
        camera.drag(gpui_kit::point(px(0.), px(0.)), size, small);
        camera.drag(gpui_kit::point(px(2400.), px(-500.)), size, small);
        let zoomed = camera.frame(size, small);
        assert!((zoomed.left + 450.).abs() < 0.001 && (zoomed.top + 600.).abs() < 0.001);
        camera.zoom(0.);
        let reset = camera.frame(size, small);
        assert!((reset.scale - fit.scale).abs() < 0.01 && (reset.top - fit.top).abs() < 0.01);
    }
}
