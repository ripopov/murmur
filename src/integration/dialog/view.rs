use super::{Action, Frame, Id, Job, Kind, Murmur, Widget};
use gpui_kit::{
    AnyElement, Div, FontWeight, SharedString,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Sizable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        date_picker::DatePicker,
        h_flex,
        input::{Input, Textarea},
        radio::Radio,
        select::Select,
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use murmur_core::{
    Feature,
    dialog::Element,
    integration::{Choice, Source},
};

fn hint(text: impl Into<SharedString>, cx: &Context<Murmur>) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

fn submit(id: Id, option: Option<&Choice>, label: &str, cx: &Context<Murmur>) -> Button {
    let choice = option.map(|o| o.value.clone());
    Button::new(SharedString::from(format!(
        "form-submit-{}",
        choice.as_deref().unwrap_or_default()
    )))
    .primary()
    .label(label.to_owned())
    .on_click(cx.listener(move |v, _, _, cx| {
        if v.active_form(id).is_some() {
            v.dialog_action(Action::Submit(choice.clone()), Job::Submit, cx);
        }
    }))
}

impl Frame {
    fn footer(&self, cx: &Context<Murmur>) -> Div {
        let id = self.id;
        let form = &self.dialog.form;
        let busy = !self.available();
        let sending = matches!(&self.pending, Some((_, Job::Submit)));
        let uploading = matches!(&self.pending, Some((_, Job::Upload(..))));
        let options = form.submit_options();
        h_flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .child(
                Button::new("cancel-dialog")
                    .ghost()
                    .disabled(busy && !uploading)
                    .label(if uploading { "Cancel upload" } else { "Cancel" })
                    .tooltip("Escape")
                    .on_click(cx.listener(|v, _, w, cx| v.cancel_dialog(w, cx))),
            )
            .when(options.is_empty(), |d| {
                d.child(
                    submit(id, None, &form.submit, cx)
                        .tooltip("Ctrl+Enter")
                        .disabled(busy)
                        .loading(sending),
                )
            })
            .children(
                options
                    .iter()
                    .map(|o| submit(id, Some(o), &o.text, cx).disabled(busy)),
            )
    }

    pub(super) fn render(&self, app: &Murmur, cx: &Context<Murmur>) -> impl IntoElement + use<> {
        let form = &self.dialog.form;
        let title = app
            .channels
            .iter()
            .find(|r| r.id == self.dialog.channel())
            .map_or_else(|| "Conversation".into(), |r| app.room_title(r));
        let id = self.id;
        let body = v_flex()
            .min_h_0()
            .id(SharedString::from(format!("dialog-{id}")))
            .overflow_y_scroll()
            .p_5()
            .gap_4()
            .when(!form.introduction.is_empty(), |d| {
                d.child(div().flex_none().child(app.markdown(
                    SharedString::from(format!("intro-{id}")),
                    &form.introduction,
                    cx,
                )))
            })
            .child(self.fields(app, &form.fields, false, cx));
        v_flex()
            .size_full()
            .p_3()
            .items_center()
            .justify_center()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(f32::from(form.width)))
                    .max_h_full()
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded_lg()
                    .bg(cx.theme().muted)
                    .child(
                        h_flex()
                            .flex_none()
                            .px_5()
                            .py_3()
                            .gap_3()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .children(app.card_icon(form.icon.as_deref(), 28., cx))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(form.title.clone()),
                                    )
                                    .child(hint(format!("Integration  ·  {title}"), cx).truncate()),
                            )
                            .child(
                                crate::theme::icon("close-dialog", I::X, "Close form (Escape)")
                                    .disabled(!self.available())
                                    .on_click(cx.listener(|v, _, w, cx| v.cancel_dialog(w, cx))),
                            ),
                    )
                    .child(body)
                    .child(
                        v_flex()
                            .flex_none()
                            .gap_2()
                            .px_5()
                            .py_3()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .when(!self.errors.message.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().danger)
                                        .child(self.errors.message.clone()),
                                )
                            })
                            .child(self.footer(cx)),
                    ),
            )
    }

    fn fields(
        &self,
        app: &Murmur,
        mut fields: &[Element],
        grid: bool,
        cx: &Context<Murmur>,
    ) -> Div {
        let mut layout = v_flex()
            .flex_none()
            .gap_4()
            .when(grid, |d| d.grid().grid_cols(2));
        while let Some((el, rest)) = fields.split_first() {
            fields = rest;
            if el.name == self.dialog.form.buttons {
                continue;
            }
            if let Kind::Section {
                grid, borderless, ..
            } = el.kind
            {
                let end = rest.iter().take_while(|c| c.depth > el.depth).count();
                fields = &rest[end..];
                let key = el.name.clone();
                let folded = self.folded.contains(&key);
                let id = self.id;
                layout = layout.child(
                    v_flex()
                        .flex_none()
                        .gap_2()
                        .when(!borderless, |d| {
                            d.p_2()
                                .border_1()
                                .rounded_md()
                                .border_color(cx.theme().border)
                        })
                        .child(
                            h_flex().child(
                                Button::new(SharedString::from(format!("section-{key}")))
                                    .ghost()
                                    .label(el.label.clone())
                                    .disabled(!self.available())
                                    .icon(if folded {
                                        I::ChevronRight
                                    } else {
                                        I::ChevronDown
                                    })
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        if let Some(frame) = v.active_form(id) {
                                            if !frame.folded.remove(&key) {
                                                frame.folded.insert(key.clone());
                                            }
                                            cx.notify();
                                        }
                                    })),
                            ),
                        )
                        .when(!folded, |d| {
                            d.child(self.fields(app, &rest[..end], grid, cx))
                        }),
                );
            } else {
                layout = layout.child(self.field(app, el, cx));
            }
        }
        layout
    }

    fn field(&self, app: &Murmur, el: &Element, cx: &Context<Murmur>) -> Div {
        let error = self.errors.fields.get(&el.name);
        let caption = !matches!(el.kind, Kind::Button { .. } | Kind::Toggle);
        let mut row = v_flex()
            .flex_none()
            .min_w_0()
            .gap_1p5()
            .when(caption, |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .text_sm()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(el.label.clone()),
                        )
                        .when(el.optional, |d| d.child(hint("Optional", cx))),
                )
            })
            .child(self.input(app, el, cx));
        if let Kind::Date(spec) = &el.kind {
            let limits = spec.limits();
            if !limits.is_empty() {
                row = row.child(hint(limits, cx));
            }
        }
        row.when(!el.help.is_empty(), |d| d.child(hint(el.help.clone(), cx)))
            .children(error.map(|e| {
                div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(e.clone())
            }))
    }

    fn input(&self, app: &Murmur, el: &Element, cx: &Context<Murmur>) -> AnyElement {
        let busy = !self.available();
        let key = el.name.clone();
        let label = el.label.clone();
        match self.inputs.get(&key) {
            Some(Widget::Text(field)) => Input::new(field)
                .disabled(busy)
                .aria_label(label)
                .into_any_element(),
            Some(Widget::Area(field)) => Textarea::new(field)
                .disabled(busy)
                .aria_label(label)
                .into_any_element(),
            Some(Widget::Date(field)) => DatePicker::new(field)
                .cleanable(el.optional)
                .disabled(busy)
                .into_any_element(),
            Some(Widget::Select(field)) => {
                let placeholder = if el.placeholder.is_empty() {
                    "Choose…".into()
                } else {
                    el.placeholder.clone()
                };
                v_flex()
                    .gap_2()
                    .child(
                        Select::new(field)
                            .w_full()
                            .menu_max_h(px(180.))
                            .cleanable(el.optional && !el.kind.multi())
                            .disabled(busy)
                            .accessibility_label(label)
                            .placeholder(placeholder),
                    )
                    .when(el.kind.multi(), |d| d.child(self.pills(app, el, cx)))
                    .into_any_element()
            }
            Some(Widget::Search(field)) => v_flex()
                .gap_2()
                .child(Input::new(field).disabled(busy).aria_label(label))
                .child(self.results(el, cx))
                .child(self.pills(app, el, cx))
                .into_any_element(),
            None => self.extra(app, el, cx),
        }
    }

    fn extra(&self, app: &Murmur, el: &Element, cx: &Context<Murmur>) -> AnyElement {
        let busy = !self.available();
        let key = el.name.clone();
        let id = self.id;
        let label = el.label.clone();
        match &el.kind {
            Kind::Toggle => {
                let checked = self.values.flag(&key);
                h_flex()
                    .gap_2()
                    .when(el.before, |d| d.child(div().child(label.clone())))
                    .child(
                        Checkbox::new(SharedString::from(format!("check-{key}")))
                            .checked(checked)
                            .accessibility_label(label.clone())
                            .when(!el.before, |d| d.label(label.clone()))
                            .tab_stop(true)
                            .disabled(busy)
                            .on_change(cx.listener(move |v, state: &bool, _, cx| {
                                if let Some(f) = v.active_form(id) {
                                    f.values.set(&key, *state);
                                    v.dialog_changed(&key, cx);
                                }
                            })),
                    )
                    .into_any_element()
            }
            Kind::Radio(choices) | Kind::Checks(choices) => self
                .choices(el, None, choices, matches!(el.kind, Kind::Radio(_)), cx)
                .into_any_element(),
            Kind::Matrix {
                rows,
                columns,
                single,
            } => v_flex()
                .gap_2()
                .children(rows.iter().map(|row| {
                    v_flex()
                        .gap_1()
                        .child(hint(row.text.clone(), cx))
                        .child(self.choices(el, Some(&row.value), columns, *single, cx))
                }))
                .into_any_element(),
            Kind::File { multi } => {
                let multi = *multi;
                let enabled = app.config.enabled(Feature::Uploads);
                let uploading = matches!(&self.pending,Some((_,Job::Upload(name,_)))if name==&key);
                let label = if !enabled {
                    "Uploads disabled"
                } else if multi {
                    "Attach files"
                } else {
                    "Attach file"
                };
                let attach = Button::new(SharedString::from(format!("form-files-{key}")))
                    .icon(I::Paperclip)
                    .label(label)
                    .loading(uploading)
                    .disabled(busy || !enabled)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if v.active_form(id).is_some() {
                            v.pick_dialog_files(key.clone(), multi, w, cx);
                        }
                    }));
                v_flex()
                    .gap_2()
                    .child(self.pills(app, el, cx))
                    .child(h_flex().child(attach))
                    .into_any_element()
            }
            Kind::Button { .. } => h_flex()
                .child(
                    Button::new(SharedString::from(format!("execute-{key}")))
                        .label(label)
                        .disabled(busy)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if v.active_form(id).is_some() {
                                v.dialog_action(Action::Execute(key.clone()), Job::Execute, cx);
                            }
                        })),
                )
                .into_any_element(),
            _ => div().into_any_element(),
        }
    }

    fn choices(
        &self,
        el: &Element,
        row: Option<&str>,
        choices: &[Choice],
        single: bool,
        cx: &Context<Murmur>,
    ) -> Div {
        let id = self.id;
        h_flex()
            .flex_wrap()
            .gap_3()
            .children(choices.iter().enumerate().map(|(i, choice)| {
                let key = el.name.clone();
                let value = choice.value.clone();
                let checked = row.map_or_else(
                    || {
                        if single {
                            self.values.text(&key) == value
                        } else {
                            self.values.list(&key).any(|s| s == value)
                        }
                    },
                    |r| self.values.matrix(&key, r).any(|s| s == value),
                );
                let tag =
                    SharedString::from(format!("choice-{key}-{}-{i}", row.unwrap_or_default()));
                let row = row.map(str::to_owned);
                let change = cx.listener(move |v, _: &bool, _, cx| {
                    if let Some(f) = v.active_form(id) {
                        if let Some(row) = &row {
                            f.values.cell(&key, row, &value, single);
                        } else if single {
                            f.values.set(&key, value.clone());
                        } else {
                            f.values.toggle(&key, &value);
                        }
                        v.dialog_changed(&key, cx);
                    }
                });
                if single {
                    Radio::new(tag)
                        .checked(checked)
                        .label(choice.text.clone())
                        .tab_stop(true)
                        .disabled(!self.available())
                        .on_change(change)
                        .into_any_element()
                } else {
                    Checkbox::new(tag)
                        .checked(checked)
                        .label(choice.text.clone())
                        .tab_stop(true)
                        .disabled(!self.available())
                        .on_change(change)
                        .into_any_element()
                }
            }))
            .when(
                row.is_none() && single && el.optional && !self.values.text(&el.name).is_empty(),
                |d| {
                    let key = el.name.clone();
                    d.child(
                        Button::new(SharedString::from(format!("clear-{key}")))
                            .small()
                            .ghost()
                            .label("Clear")
                            .disabled(!self.available())
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(f) = v.active_form(id) {
                                    f.values.set(&key, "");
                                    v.dialog_changed(&key, cx);
                                }
                            })),
                    )
                },
            )
    }

    fn pills(&self, app: &Murmur, el: &Element, cx: &Context<Murmur>) -> Div {
        let id = self.id;
        let many = el.kind.multi() || matches!(el.kind, Kind::File { .. });
        let selected = self.values.text(&el.name);
        let values = self
            .values
            .list(&el.name)
            .chain((!many && !selected.is_empty()).then_some(selected));
        h_flex()
            .flex_wrap()
            .gap_1()
            .children(values.enumerate().map(|(i, val)| {
                let key = el.name.clone();
                let value = val.to_owned();
                let label = self
                    .labels
                    .get(&(key.clone(), value.clone()))
                    .cloned()
                    .or_else(|| match el.kind {
                        Kind::Select {
                            source: Source::Users,
                            ..
                        } => app
                            .contacts
                            .people
                            .get(val)
                            .map(murmur_core::Profile::display),
                        Kind::Select {
                            source: Source::Channels,
                            ..
                        } => app
                            .channels
                            .iter()
                            .find(|r| r.id == val)
                            .map(|r| app.room_title(r)),
                        _ => None,
                    })
                    .unwrap_or_else(|| value.clone());
                Button::new(SharedString::from(format!("remove-{key}-{i}")))
                    .small()
                    .icon(I::X)
                    .disabled(!self.available())
                    .tooltip(format!("Remove {label}"))
                    .label(label)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(f) = v.active_form(id) {
                            if many {
                                f.values.toggle(&key, &value);
                            } else {
                                f.values.set(&key, "");
                            }
                            v.dialog_changed(&key, cx);
                        }
                    }))
            }))
    }

    fn results(&self, el: &Element, cx: &Context<Murmur>) -> Div {
        let Some(q) = self.queries.get(&el.name) else {
            return div();
        };
        let id = self.id;
        let key = &el.name;
        if q.busy {
            return hint("Looking up choices…", cx);
        }
        if !q.error.is_empty() {
            return hint(q.error.clone(), cx).text_color(cx.theme().danger);
        }
        if q.rows.is_empty() {
            return hint("No matches", cx);
        }
        div().child(
            v_flex()
                .id(SharedString::from(format!("options-{key}")))
                .max_h(px(164.))
                .overflow_y_scroll()
                .track_scroll(&q.scroll)
                .children(q.rows.iter().enumerate().map(|(i, row)| {
                    let name = key.clone();
                    let value = row.value.clone();
                    let text = row.text.clone();
                    Button::new(SharedString::from(format!("result-{key}-{i}")))
                        .small()
                        .ghost()
                        .when(q.cursor == Some(i), ButtonVariants::primary)
                        .label(text.clone())
                        .disabled(!self.available())
                        .on_click(cx.listener(move |v, _, w, cx| {
                            if v.active_form(id).is_some() {
                                v.choose_dynamic(&name, &value, &text, w, cx);
                            }
                        }))
                })),
        )
    }
}
