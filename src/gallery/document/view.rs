use super::Document;
use crate::Murmur;
use gpui_kit::{
    FontWeight, SharedString,
    component::{ActiveTheme, h_flex, input::Editor, v_flex},
    div,
    prelude::*,
    px, relative, uniform_list,
};
use murmur_documents::{Format, Page};
use std::sync::Arc;
use unicode_width::UnicodeWidthStr;

pub(super) fn widths(rows: &[Vec<String>]) -> Vec<u16> {
    let count = rows.iter().map(Vec::len).max().unwrap_or_default();
    let mut widths = vec![112; count];
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            let chars = u16::try_from(cell.width()).unwrap_or(48).min(48);
            *width = (*width).max(28 + chars * 9);
        }
    }
    widths
}
impl Document {
    pub(in crate::gallery) fn info(&self) -> String {
        let Some(page) = &self.page else {
            return "Document".into();
        };
        let mut detail = match page.format {
            Format::Pdf => "PDF".to_owned(),
            Format::Document => "Document text".to_owned(),
            Format::Slide if self.text() => "Slide text".to_owned(),
            Format::Slide => "Presentation".to_owned(),
            Format::Sheet => format!("{} rows · {} columns", page.rows.len(), self.columns.len()),
            Format::Text => "Plain text".to_owned(),
        };
        if !page.title.is_empty() {
            detail = format!("{} · {detail}", page.title);
        }
        if page.truncated {
            detail.push_str(" · Partial preview");
        } else if page.approximate {
            detail.push_str(" · Layout may differ");
        }
        detail
    }
    pub(in crate::gallery) fn unit(&self) -> &'static str {
        self.page.as_ref().map_or("Page", |p| p.format.unit())
    }
    pub(in crate::gallery) fn body(&self, cx: &Context<Murmur>) -> gpui_kit::AnyElement {
        if let Some(page) = &self.page
            && !page.rows.is_empty()
        {
            return self.sheet(page, cx).into_any_element();
        }
        let Some(state) = &self.editor else {
            return div()
                .flex_1()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child("This section is empty")
                .into_any_element();
        };
        let code = self.page.as_ref().is_some_and(|p| p.format == Format::Text);
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(crate::theme::panel(cx))
            .p_3()
            .items_center()
            .child(
                v_flex()
                    .size_full()
                    .min_h_0()
                    .min_w_0()
                    .when(!code, |d| d.max_w(px(890.)))
                    .bg(cx.theme().background)
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_hidden()
                    .when(!code, gpui_kit::Styled::p_4)
                    .child(
                        Editor::new(state)
                            .aria_label("Read-only document preview")
                            .readonly(true)
                            .appearance(false)
                            .bordered(false)
                            .when(!code, |e| e.font_family(cx.theme().font_family.clone()))
                            .text_size(px(if code { 14. } else { 17. } * self.scale))
                            .w_full()
                            .h(relative(1.)),
                    ),
            )
            .into_any_element()
    }

    fn sheet(&self, page: &Arc<Page>, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let page = page.clone();
        let widths = self.columns.clone();
        let scale = self.scale;
        let width = (widths.iter().map(|n| f32::from(*n)).sum::<f32>() + 58.) * scale;
        let height = px(36. * scale);
        v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .bg(crate::theme::panel(cx))
            .p_3()
            .child(
                div()
                    .id("sheet-scroll")
                    .overflow_x_scroll()
                    .size_full()
                    .bg(cx.theme().background)
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        uniform_list(
                            "sheet-rows",
                            page.rows.len(),
                            cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                                range
                                    .filter_map(|index| {
                                        let row = page.rows.get(index)?;
                                        let border = cx.theme().border;
                                        Some(
                                            h_flex()
                                                .h(height)
                                                .w_full()
                                                .text_size(px(14. * scale))
                                                .border_b_1()
                                                .border_color(border)
                                                .when(index == 0, |d| {
                                                    d.bg(cx.theme().secondary)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                })
                                                .when(index > 0, |d| {
                                                    d.hover(|h| h.bg(crate::theme::panel(cx)))
                                                })
                                                .child(
                                                    div()
                                                        .text_color(cx.theme().muted_foreground)
                                                        .flex_shrink_0()
                                                        .text_right()
                                                        .pr_2()
                                                        .w(px(56. * scale))
                                                        .child((index + 1).to_string()),
                                                )
                                                .children(widths.iter().enumerate().map(
                                                    |(i, width)| {
                                                        let value = SharedString::from(
                                                            row.get(i).cloned().unwrap_or_default(),
                                                        );
                                                        h_flex()
                                                            .border_l_1()
                                                            .border_color(border)
                                                            .h_full()
                                                            .flex_shrink_0()
                                                            .w(px(f32::from(*width) * scale))
                                                            .px_2()
                                                            .child(div().truncate().child(value))
                                                    },
                                                )),
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .w(px(width))
                        .min_w_full()
                        .h_full(),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sheet_columns_include_ragged_rows_and_bound_long_values() {
        let rows = vec![
            vec!["Name".to_owned()],
            vec!["語".repeat(12), "a".repeat(128), "12".to_owned()],
        ];
        assert_eq!(super::widths(&rows), vec![244, 460, 112]);
    }
}
