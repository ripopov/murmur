use crate::Murmur;
use gpui_kit::{
    ObjectFit, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon,
        button::{Button, ButtonVariants},
        h_flex,
    },
    div, img,
    prelude::*,
    px,
};
use murmur_core::Attachment;

const GAP: f32 = 4.;
pub(super) const MAX_HEIGHT: f32 = 220.;
pub(super) const MAX_ASPECT: f32 = 2.4;
#[derive(Debug)]
struct Row {
    height: f32,
    widths: Vec<f32>,
}
fn rows(width: f32, sizes: &[(u16, u16)]) -> Vec<Row> {
    let mut result = vec![];
    let mut remaining = sizes;
    let width = width.max(1.);
    while !remaining.is_empty() {
        let mut aspect = vec![];
        let mut sum = 0.;
        let mut usable = width;
        let mut height = 0.;
        for &(w, h) in remaining.iter().take(4) {
            let ratio = if w.min(h) == 0 {
                1.
            } else {
                (f32::from(w) / f32::from(h)).clamp(0.55, MAX_ASPECT)
            };
            let next = if aspect.is_empty() {
                width
            } else {
                usable - GAP
            };
            let size = next / (sum + ratio);
            if !aspect.is_empty()
                && (size < 105.
                    || aspect
                        .iter()
                        .copied()
                        .chain([ratio])
                        .any(|r: f32| r * size < 72.))
            {
                break;
            }
            aspect.push(ratio);
            usable = next;
            sum += ratio;
            height = size;
            if height <= 155. {
                break;
            }
        }
        remaining = &remaining[aspect.len()..];
        height = height.min(if aspect.len() == 1 { MAX_HEIGHT } else { 195. });
        result.push(Row {
            height,
            widths: aspect.into_iter().map(|r| r * height).collect(),
        });
    }
    result
}

impl Murmur {
    fn tile(
        &self,
        file: &Attachment,
        width: f32,
        height: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let preview = self.thumb(&file.id);
        let selected = file.clone();
        let missing = self.gallery.small.contains_key(&file.id) && preview.is_none();
        let label = format!("Open {}", file.name);
        let image = div()
            .w(px(width))
            .h(px(height))
            .rounded_lg()
            .overflow_hidden()
            .flex()
            .justify_center()
            .items_center()
            .bg(cx.theme().secondary)
            .when_some(preview.clone(), |d, data| {
                d.child(img(data).size_full().object_fit(ObjectFit::ScaleDown))
            })
            .when(preview.is_none(), |d| {
                d.gap_1()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(if missing { I::ImageOff } else { I::Image }))
                    .when(width > 155., |d| {
                        d.child(div().truncate().child(file.name.clone()))
                    })
            });
        Button::new(SharedString::from(format!("tile-{}", file.id)))
            .ghost()
            .p_0()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .tooltip(label.clone())
            .accessibility_label(label)
            .child(image)
            .on_click(self.listen(cx, move |v, _, w, cx| v.open_image(&selected, w, cx)))
    }
    pub fn attachment_rows(
        &self,
        files: &[Attachment],
        post: &str,
        cx: &Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        let mut out = vec![];
        if !cfg!(target_os = "android")
            && !post.is_empty()
            && files.len() > 1
            && files.iter().all(|f| !f.id.is_empty())
        {
            out.push(self.batch_actions(files, post, cx).into_any_element());
        }
        for group in files.chunk_by(|a, b| a.image() == b.image()) {
            if !group[0].image() {
                out.extend(
                    group
                        .iter()
                        .map(|f| self.attachment(f, post, cx).into_any_element()),
                );
                continue;
            }
            let sizes: Vec<_> = group
                .iter()
                .map(|f| f.image_size.unwrap_or((4, 3)))
                .collect();
            let mut images = group.iter();
            for row in rows(self.gallery.available, &sizes) {
                out.push(
                    h_flex()
                        .mt(px(GAP))
                        .gap(px(GAP))
                        .children(
                            row.widths
                                .iter()
                                .zip(&mut images)
                                .map(|(&w, f)| self.tile(f, w, row.height, cx)),
                        )
                        .into_any_element(),
                );
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn justified_and_narrow_grid_preserve_the_input() {
        assert!(rows(620., &[]).is_empty());
        let sample = rows(648., &[(160, 160), (320, 160), (160, 160)]);
        assert_eq!(sample.len(), 1);
        assert_eq!(sample[0].widths, vec![160., 320., 160.]);
        let sizes = [(100, 100); 12];
        assert!(rows(240., &sizes).len() > rows(600., &sizes).len());
        for width in [1., 73., 96., 240., 360., 600.] {
            let images = [(400, 300), (1, 10000), (10000, 1), (0, 0)].repeat(60);
            let layout = rows(width, &images);
            assert_eq!(
                layout.iter().map(|r| r.widths.len()).sum::<usize>(),
                images.len()
            );
            for row in layout {
                let total: f32 = row.widths.iter().fold(-GAP, |sum, w| sum + GAP + w);
                assert!(total <= width + 0.01 && row.height > 0.);
                assert!(row.widths.iter().all(|w| *w >= width.min(72.) - 0.01));
            }
        }
    }
}
