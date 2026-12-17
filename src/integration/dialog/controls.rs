use super::{Frame, Kind, Murmur, Widget, select};
use gpui_kit::{
    Entity, Focusable, Window,
    component::{
        date_picker::{DatePickerEvent, DatePickerState, DateTime},
        input::{InputEvent, InputState, TextareaState},
        select::SelectEvent,
        time_field::TimePrecision,
    },
    prelude::*,
};
use murmur_core::{
    dialog::{Element, TextKind},
    integration::Source,
    transfer::Id,
};

impl Frame {
    pub(super) fn build(&mut self, app: &Murmur, w: &mut Window, cx: &mut Context<Murmur>) {
        let mut focus = None;
        for el in &self.dialog.form.fields {
            if el.name == self.dialog.form.buttons {
                continue;
            }
            let key = el.name.clone();
            let id = self.id;
            let value = self.values.text(&key);
            let widget = match &el.kind {
                Kind::Text {
                    multiline: true, ..
                } => {
                    let area = cx.new(|cx| {
                        TextareaState::new(w, cx)
                            .auto_grow(3, 8)
                            .submit_on_enter(false)
                            .placeholder(el.placeholder.clone())
                    });
                    area.update(cx, |field, cx| field.set_value(value.to_owned(), w, cx));
                    let name = key.clone();
                    cx.subscribe(&area, move |v, field, event: &InputEvent, cx| {
                        if matches!(event, InputEvent::Change) {
                            let text = field.read(cx).value().to_string();
                            v.edit_dialog_text(id, &name, text, cx);
                        }
                    })
                    .detach();
                    if focus.is_none() && el.depth == 0 {
                        focus = Some(area.read(cx).focus_handle(cx));
                    }
                    Widget::Area(area)
                }
                Kind::Text { .. } | Kind::Dynamic { .. } => {
                    let field = input(el, value, id, w, cx);
                    if focus.is_none() && el.depth == 0 {
                        focus = Some(field.read(cx).focus_handle(cx));
                    }
                    if matches!(el.kind, Kind::Dynamic { .. }) {
                        Widget::Search(field)
                    } else {
                        Widget::Text(field)
                    }
                }
                Kind::Select { source, multi } => {
                    if let Source::Static(options) = source {
                        for o in options {
                            self.labels
                                .insert((key.clone(), o.value.clone()), o.text.clone());
                        }
                    }
                    let menu = app.choices(source, cx.weak_entity());
                    let select = cx.new(|cx| menu.build(value, w, cx));
                    observe_menu(&select, id, key.clone(), *multi, w, cx);
                    Widget::Select(select)
                }
                Kind::Date(spec) => {
                    Widget::Date(date_field(id, key.clone(), value, spec.with_time, w, cx))
                }
                _ => continue,
            };
            self.inputs.insert(key, widget);
        }
        if app.foreground.get()
            && let Some(field) = focus
        {
            field.focus(w, cx);
        }
    }
}

fn input(
    el: &Element,
    value: &str,
    id: Id,
    w: &mut Window,
    cx: &mut Context<Murmur>,
) -> Entity<InputState> {
    let dynamic = matches!(el.kind, Kind::Dynamic { .. });
    let mask = matches!(
        el.kind,
        Kind::Text {
            format: TextKind::Password,
            ..
        }
    );
    let placeholder = if dynamic && el.placeholder.is_empty() {
        "Search…".into()
    } else {
        el.placeholder.clone()
    };
    let field = cx.new(|cx| InputState::new(w, cx).masked(mask).placeholder(placeholder));
    if !dynamic && !value.is_empty() {
        field.update(cx, |v, cx| v.set_value(value.to_owned(), w, cx));
    }
    let key = el.name.clone();
    cx.subscribe(&field, move |v, field, event: &InputEvent, cx| {
        if dynamic
            && (matches!(event, InputEvent::Focus)
                || matches!(event, InputEvent::Change)
                    && (!field.read(cx).value().is_empty()
                        || v.active_form(id)
                            .is_some_and(|f| f.queries.contains_key(&key))))
        {
            v.lookup_dialog(id, &key, field.read(cx).value().to_string(), cx);
        } else if !dynamic && matches!(event, InputEvent::Change) {
            v.edit_dialog_text(id, &key, field.read(cx).value().to_string(), cx);
        }
    })
    .detach();
    field
}

fn observe_menu(
    field: &Entity<select::Field>,
    id: Id,
    key: String,
    multi: bool,
    w: &Window,
    cx: &mut Context<Murmur>,
) {
    cx.subscribe_in(
        field,
        w,
        move |v, menu, event: &SelectEvent<select::Choices>, w, cx| {
            let SelectEvent::Confirm(value) = event;
            if let Some(frame) = v.active_form(id) {
                if multi {
                    if let Some(value) = value
                        && !frame.values.list(&key).any(|s| s == value)
                    {
                        frame.values.toggle(&key, value);
                    }
                    menu.update(cx, |f, cx| f.set_selected_index(None, w, cx));
                } else {
                    frame.values.set(&key, value.as_deref().unwrap_or_default());
                }
                v.dialog_changed(&key, cx);
            }
        },
    )
    .detach();
}

fn date_field(
    id: Id,
    key: String,
    value: &str,
    timed: bool,
    w: &mut Window,
    cx: &mut Context<Murmur>,
) -> Entity<DatePickerState> {
    let field = cx.new(|cx| {
        let picker = DatePickerState::new(w, cx);
        if timed {
            picker
                .time_precision(TimePrecision::Second)
                .date_format("%Y-%m-%d  %H:%M:%S")
        } else {
            picker.date_format("%Y-%m-%d")
        }
    });
    let iso = if timed {
        value.to_owned()
    } else {
        format!("{value}T00:00:00")
    };
    if let Ok(date) = iso.parse() {
        field.update(cx, |v, cx| {
            v.set_date_time(DateTime::Single(Some(date)), w, cx);
        });
    }
    cx.subscribe(&field, move |v, _, DatePickerEvent::Change(date), cx| {
        let text = date.start().map_or_else(String::new, |t| {
            if timed {
                t.to_string()
            } else {
                t.date().to_string()
            }
        });
        if let Some(frame) = v.active_form(id)
            && frame.values.text(&key) != text
        {
            frame.values.set(&key, text);
            v.dialog_changed(&key, cx);
        }
    })
    .detach();
    field
}
