use super::Murmur;
use gpui_kit::{
    Entity, FontWeight, ScrollEvent,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable,
        button::Button,
        calendar::{Calendar, CalendarState},
        h_flex, v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::search::{Choice, Filter, Kind};

const fn title(filter: Filter) -> &'static str {
    match filter {
        Filter::From => "From a user",
        Filter::In => "In a conversation",
        Filter::On => "On a date",
        Filter::Before => "Before a date",
        Filter::After => "After a date",
        Filter::Extension => "File extension",
    }
}
const fn symbol(kind: Kind) -> I {
    match kind {
        Kind::User => I::User,
        Kind::Public => I::Hash,
        Kind::Private => I::Lock,
        Kind::Direct => I::MessageCircle,
        Kind::Group => I::Users,
        Kind::Extension => I::Paperclip,
    }
}
impl Murmur {
    fn modifiers(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex().gap_1()
            .child(h_flex().flex_wrap().gap_1().children(Filter::ALL.into_iter()
                .filter(|f|match f{
                    Filter::Extension=>self.panel.files.is_some(),
                    Filter::From|Filter::In=>!self.scope().is_empty(),
                    _=>true,
                })
                .map(|field|{
                    let prefix=field.prefix();
                    Button::new(prefix).small().label(prefix).tooltip(title(field)).accessibility_label(title(field))
                        .on_click(cx.listener(move|v,_,w,cx|v.insert_filter(field,w,cx)))
                })))
            .child(div().text_sm().text_color(cx.theme().muted_foreground)
                .child("Use quotes for an exact phrase, -word to exclude a term or plan* to match a prefix."))
    }
    fn calendar_menu(
        &self,
        field: Filter,
        state: &Entity<CalendarState>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let date = self.search_today();
        let yesterday = date.yesterday().unwrap_or(date);
        let week = date.checked_sub(jiff::Span::new().days(7)).unwrap_or(date);
        h_flex()
            .items_start()
            .flex_wrap()
            .gap_3()
            .child(Calendar::new(state).small())
            .child(
                v_flex()
                    .gap_2()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title(field)))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("Type YYYY-MM-DD or pick a day."),
                    )
                    .children(
                        [
                            ("Today", date),
                            ("Yesterday", yesterday),
                            ("A week ago", week),
                        ]
                        .into_iter()
                        .map(|(name, day)| {
                            Button::new(name)
                                .small()
                                .label(name)
                                .tooltip(day.to_string())
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    v.fill_search(&day.to_string(), w, cx);
                                }))
                        }),
                    ),
            )
    }
    fn search_choice(
        &self,
        i: usize,
        choice: &Choice,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let value = choice.value.clone();
        let name = if choice.kind == Kind::User {
            format!("@{value}")
        } else {
            value.clone()
        };
        let selected = self.panel.hints.selected == i;
        h_flex()
            .id(("search-choice", i))
            .px_2()
            .gap_2()
            .h(px(36.))
            .rounded_md()
            .cursor_pointer()
            .when(selected, |d| {
                d.bg(cx.theme().sidebar_accent)
                    .text_color(cx.theme().sidebar_accent_foreground)
            })
            .hover(|d| d.bg(cx.theme().accent))
            .child(Icon::new(symbol(choice.kind)).small())
            .child(div().truncate().child(name))
            .child(
                div()
                    .text_sm()
                    .flex_1()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(choice.title.clone()),
            )
            .when(selected, |d| {
                d.child(div().text_xs().child(format!(
                    "{} / {}",
                    i + 1,
                    self.panel.hints.rows.len()
                )))
                .child(Icon::new(I::CornerDownLeft).small())
            })
            .on_click(cx.listener(move |v, _, w, cx| v.fill_search(&value, w, cx)))
    }
    pub(super) fn suggestions_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let h = &self.panel.hints;
        let start = (h.selected + 1).saturating_sub(5);
        v_flex().id("search-hints").rounded_lg().bg(cx.theme().muted).p_2().gap_1()
            .map(|d|{
                if h.help{return d.child(self.modifiers(cx));}
                if let (Some(t),Some(calendar))=(&h.token,&h.calendar){
                    return d.max_h(px(320.)).overflow_y_scroll().child(self.calendar_menu(t.field,calendar,cx));
                }
                if h.rows.is_empty(){
                    let message=h.issue.unwrap_or_else(|| if h.pending.is_some(){"Looking up suggestions…"}else{"No matches. Press Enter to search as typed."});
                    return d.child(div().text_sm().text_color(cx.theme().muted_foreground).child(message));
                }
                d.on_scroll(cx.listener(|v,e:&ScrollEvent,_,cx|{
                    let y=e.delta.pixel_delta(px(24.)).y;
                    if y!=px(0.){
                        v.panel.hints.step(if y<px(0.){1}else{-1});
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .children(h.rows.iter().enumerate().skip(start).take(5).map(|(i,row)|self.search_choice(i,row,cx)))
                .child(div().text_xs().text_color(cx.theme().muted_foreground)
                    .child("Enter or Tab to select  ·  Ctrl+Enter to search as typed  ·  Esc to dismiss"))
            })
    }
}
