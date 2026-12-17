use super::{Element, Form, Kind, TextKind};
use crate::{
    Result,
    integration::{Choice, Source},
    links::web_url,
    quote::safe_id,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

const REQUIRED: &str = "This field is required";
const INVALID_CHOICE: &str = "Select a value from the list";

#[derive(Default)]
pub struct Issues {
    pub message: String,
    pub fields: BTreeMap<String, String>,
}
impl Issues {
    #[must_use]
    pub fn empty(&self) -> bool {
        self.fields.is_empty() && self.message.is_empty()
    }
    pub(super) fn general(error: &str) -> Self {
        Self {
            message: error.into(),
            ..Self::default()
        }
    }
}

#[derive(Default, Clone)]
pub struct Answers(pub(super) BTreeMap<String, Value>);
fn split(s: &str, separator: char) -> impl Iterator<Item = &str> {
    s.split(separator).map(str::trim).filter(|s| !s.is_empty())
}

impl Answers {
    #[must_use]
    pub fn text(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or_default()
    }
    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(|v| v == true)
    }
    pub fn list<'a>(&'a self, key: &str) -> impl Iterator<Item = &'a str> {
        self.0
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
    }
    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.0.insert(key.into(), value.into());
    }
    pub fn toggle(&mut self, key: &str, choice: &str) {
        let mut values = self.list(key).collect::<Vec<_>>();
        if values.contains(&choice) {
            values.retain(|v| *v != choice);
        } else {
            values.push(choice);
        }
        self.set(key, json!(values));
    }
    pub fn matrix<'a>(&'a self, key: &str, row: &str) -> impl Iterator<Item = &'a str> {
        self.list(key)
            .find_map(|s| s.split_once(':').filter(|(r, _)| *r == row).map(|(_, v)| v))
            .into_iter()
            .flat_map(|s| split(s, ','))
    }
    pub fn cell(&mut self, key: &str, row: &str, column: &str, single: bool) {
        let mut selected = self.matrix(key, row).collect::<Vec<_>>();
        if selected.contains(&column) {
            selected.retain(|&s| s != column);
        } else {
            if single {
                selected.clear();
            }
            selected.push(column);
        }
        let mut rows = self
            .list(key)
            .filter(|s| s.split_once(':').is_none_or(|(r, _)| r != row))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if !selected.is_empty() {
            rows.push(format!("{row}:{}", selected.join(",")));
        }
        self.set(key, json!(rows));
    }
}

fn permitted(list: &[Choice], value: &str) -> bool {
    list.iter().any(|o| o.value == value)
}
fn matrix_row(raw: &str, rows: &[Choice], columns: &[Choice], single: bool) -> bool {
    let Some((row, items)) = raw.split_once(':') else {
        return false;
    };
    let mut seen = HashSet::new();
    permitted(rows, row)
        && items
            .split(',')
            .all(|c| seen.insert(c) && permitted(columns, c.trim()))
        && (!single || seen.len() == 1)
}

impl Element {
    fn default_value(&self) -> Value {
        let initial = super::form::scalar(&self.initial);
        match &self.kind {
            Kind::Toggle => json!(matches!(
                initial.trim().to_ascii_lowercase().as_str(),
                "true" | "1" | "yes"
            )),
            Kind::Date(date) => json!(date.display(&initial)),
            k if k.multi() || matches!(k, Kind::File { .. }) => {
                let sep = if matches!(k, Kind::Matrix { .. }) {
                    ';'
                } else {
                    ','
                };
                let values = self.initial.as_array().map_or_else(
                    || split(&initial, sep).map(str::to_owned).collect::<Vec<_>>(),
                    |a| a.iter().map(super::form::scalar).collect(),
                );
                let mut unique = HashSet::new();
                json!(
                    values
                        .iter()
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty() && self.accepts(s) && unique.insert(*s))
                        .collect::<Vec<_>>()
                )
            }
            _ if self.accepts(&initial) => Value::String(initial),
            _ => json!(""),
        }
    }

    fn accepts(&self, value: &str) -> bool {
        match &self.kind {
            Kind::Select {
                source: Source::Static(list),
                ..
            }
            | Kind::Radio(list)
            | Kind::Checks(list) => permitted(list, value),
            Kind::Select { .. } | Kind::File { .. } => safe_id(value),
            Kind::Matrix {
                rows,
                columns,
                single,
            } => matrix_row(value, rows, columns, *single),
            _ => true,
        }
    }
    fn encode(&self, answers: &Answers) -> Result<Value> {
        let key = &self.name;
        if matches!(self.kind, Kind::Toggle) {
            return Ok(json!(answers.flag(key)));
        }
        let file = matches!(self.kind, Kind::File { .. });
        if self.kind.multi() || file {
            let list = answers.list(key).collect::<Vec<_>>();
            if list.is_empty() && !self.optional {
                return Err(REQUIRED);
            }
            if file && (list.len() > 10 || (!self.kind.multi() && list.len() > 1)) {
                return Err("Too many files");
            }
            if list.iter().any(|s| !self.accepts(s)) {
                return Err(INVALID_CHOICE);
            }
            return Ok(if file {
                json!(list.join(","))
            } else {
                json!(list)
            });
        }
        let text = answers.text(key);
        if text.trim().is_empty() {
            return if self.optional {
                Ok(Value::Null)
            } else {
                Err(REQUIRED)
            };
        }
        if !self.accepts(text) {
            return Err(INVALID_CHOICE);
        }
        match &self.kind {
            Kind::Text {
                format, min, max, ..
            } => {
                let len = text.encode_utf16().count();
                if len < *min {
                    return Err("Value is too short");
                }
                if *max > 0 && len > *max {
                    return Err("Value is too long");
                }
                match format {
                    TextKind::Number => {
                        let n = text
                            .trim()
                            .parse::<f64>()
                            .ok()
                            .filter(|n| n.is_finite())
                            .ok_or("Enter a number")?;
                        return Ok(text
                            .trim()
                            .parse::<i64>()
                            .map_or_else(|_| json!(n), |integer| json!(integer)));
                    }
                    TextKind::Url if !web_url(text, 8192) => return Err("Enter a web address"),
                    TextKind::Telephone if !text.contains(|c: char| c.is_ascii_digit()) => {
                        return Err("Enter a telephone number");
                    }
                    TextKind::Email => {
                        crate::auth::email(text)?;
                    }
                    _ => {}
                }
            }
            Kind::Date(spec) => return spec.encode(text).map(Value::String),
            _ => {}
        }
        Ok(json!(text))
    }
}
impl Form {
    #[must_use]
    pub fn defaults(&self) -> Answers {
        Answers(
            self.fields
                .iter()
                .filter(|e| e.kind.input())
                .map(|e| (e.name.clone(), e.default_value()))
                .collect(),
        )
    }

    pub(super) fn encode(
        &self,
        answers: &Answers,
        strict: bool,
    ) -> std::result::Result<Answers, Issues> {
        let mut values = Answers::default();
        let mut issues = Issues::default();
        let mut files = 0;
        for e in self.fields.iter().filter(|e| e.kind.input()) {
            match e.encode(answers) {
                Ok(Value::Null) => {}
                Ok(value) => {
                    if matches!(e.kind, Kind::File { .. }) {
                        files += answers.list(&e.name).count();
                    }
                    values.set(&e.name, value);
                }
                Err(message) if strict => {
                    issues.fields.insert(e.name.clone(), message.into());
                }
                Err(_) => {}
            }
        }
        if files > 10 {
            issues.message = "A form can include up to ten files".into();
        }
        if issues.empty() {
            Ok(values)
        } else {
            Err(issues)
        }
    }
}

impl Kind {
    fn compatible(&self, old: &Self) -> bool {
        if self.multi() != old.multi() {
            return false;
        }
        match (self, old) {
            (Self::Text { format: a, .. }, Self::Text { format: b, .. }) => a == b,
            (Self::Date(a), Self::Date(b)) => a.with_time == b.with_time && a.zone == b.zone,
            (Self::Select { source: a, .. }, Self::Select { source: b, .. }) => {
                std::mem::discriminant(a) == std::mem::discriminant(b)
            }
            _ => std::mem::discriminant(self) == std::mem::discriminant(old),
        }
    }
}

impl Form {
    /// Retain explicit user input across refreshes where the same field
    /// still exists and has compatible semantics. Untouched defaults may change.
    #[must_use]
    pub fn refreshed(&self, old: &Self, answers: &Answers, edited: &HashSet<String>) -> Answers {
        let mut next = self.defaults();
        for field in &self.fields {
            let key = &field.name;
            if !edited.contains(key)
                || !old
                    .find(key)
                    .is_some_and(|e| field.kind.compatible(&e.kind))
            {
                continue;
            }
            if let Kind::Matrix {
                rows,
                columns,
                single,
            } = &field.kind
            {
                let mut selected = vec![];
                for row in rows {
                    let cells = answers
                        .matrix(key, &row.value)
                        .filter(|c| permitted(columns, c))
                        .collect::<Vec<_>>();
                    if !cells.is_empty() && (!*single || cells.len() == 1) {
                        selected.push(format!("{}:{}", row.value, cells.join(",")));
                    }
                }
                next.set(key, json!(selected));
            } else if let Some(value) = answers.0.get(key) {
                if value.is_array() {
                    next.set(
                        key,
                        json!(
                            answers
                                .list(key)
                                .filter(|v| field.accepts(v))
                                .collect::<Vec<_>>()
                        ),
                    );
                } else if field.accepts(answers.text(key)) {
                    next.set(key, value.clone());
                }
            }
        }
        next
    }
}
