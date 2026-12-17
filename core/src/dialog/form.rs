use super::{DateSpec, INVALID, endpoint};
use crate::{
    Result, field,
    integration::{Choice, Source},
    media::inline,
};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    Plain,
    Password,
    Number,
    Email,
    Telephone,
    Url,
}

pub enum Kind {
    Text {
        format: TextKind,
        multiline: bool,
        min: usize,
        max: usize,
    },
    Select {
        source: Source,
        multi: bool,
    },
    Dynamic {
        url: String,
        multi: bool,
    },
    Radio(Vec<Choice>),
    Checks(Vec<Choice>),
    Matrix {
        rows: Vec<Choice>,
        columns: Vec<Choice>,
        single: bool,
    },
    Toggle,
    Date(Box<DateSpec>),
    File {
        multi: bool,
    },
    Section {
        collapsed: bool,
        grid: bool,
        borderless: bool,
    },
    Button {
        url: String,
        context: Value,
    },
}

pub struct Element {
    pub name: String,
    pub label: String,
    pub help: String,
    pub placeholder: String,
    pub optional: bool,
    pub refresh: bool,
    pub before: bool,
    pub depth: usize,
    pub kind: Kind,
    pub(super) initial: Value,
}

pub struct Form {
    pub title: String,
    pub introduction: String,
    pub icon: Option<String>,
    pub fields: Vec<Element>,
    pub submit: String,
    pub buttons: String,
    pub notify_cancel: bool,
    pub refresh_on_return: bool,
    pub width: u16,
    pub(super) callback: String,
    pub(super) state: String,
    pub(super) source: String,
}
pub(super) fn clean(raw: &Value, key: &str) -> String {
    raw[key]
        .as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(1024)
        .collect::<String>()
        .trim()
        .to_owned()
}

pub(super) fn scalar(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(_) | Value::Bool(_) => value.to_string(),
        _ => String::new(),
    }
}

pub(super) fn choices(raw: &Value) -> Result<Vec<Choice>> {
    let mut ids = HashSet::new();
    let rows = raw.as_array().ok_or(INVALID)?;
    if rows.len() > 1000 {
        return Err(INVALID);
    }
    rows.iter()
        .map(|row| {
            let text = clean(row, "text");
            let value = scalar(&row["value"]);
            if text.is_empty() || value.is_empty() || !ids.insert(value.clone()) {
                return Err(INVALID);
            }
            Ok(Choice { text, value })
        })
        .collect()
}

fn url(raw: &Value, key: &str) -> Result<String> {
    let s = field(raw, key);
    endpoint(&s).then_some(s).ok_or(INVALID)
}

impl Kind {
    fn parse(raw: &Value) -> Result<Self> {
        let sub = raw["subtype"].as_str().unwrap_or_default();
        let multi = raw["multiselect"] == true;
        let section = &raw["collapsible_config"];
        let matrix = &raw["matrix_config"];
        let action = &raw["action_button"];
        Ok(match raw["type"].as_str().ok_or(INVALID)? {
            "text" | "textarea" => {
                let format = match sub {
                    "" | "text" => TextKind::Plain,
                    "password" => TextKind::Password,
                    "number" => TextKind::Number,
                    "email" => TextKind::Email,
                    "tel" => TextKind::Telephone,
                    "url" => TextKind::Url,
                    _ => return Err(INVALID),
                };
                let limit = |k: &str| {
                    raw[k]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or_default()
                };
                let (min, max) = (limit("min_length"), limit("max_length"));
                if max > 0 && max < min {
                    return Err(INVALID);
                }
                Self::Text {
                    format,
                    multiline: raw["type"] == "textarea" && format != TextKind::Password,
                    min,
                    max,
                }
            }
            "select" if raw["data_source"] == "dynamic" => Self::Dynamic {
                url: url(raw, "data_source_url")?,
                multi,
            },
            "select" => Self::Select {
                source: if raw["data_source"].as_str().is_none_or(str::is_empty)
                    && raw["options"].is_array()
                {
                    Source::Static(choices(&raw["options"])?)
                } else {
                    Source::select(raw).ok_or(INVALID)?
                },
                multi,
            },
            "radio" => Self::Radio(choices(&raw["options"])?),
            "checkbox_group" => Self::Checks(choices(&raw["options"])?),
            "checkbox_matrix" => {
                let rows = choices(&matrix["rows"])?;
                let columns = choices(&matrix["columns"])?;
                if rows.is_empty()
                    || columns.is_empty()
                    || rows.len() > 30
                    || columns.len() > 10
                    || rows
                        .iter()
                        .chain(&columns)
                        .any(|o| o.value.contains([',', ':', ';']))
                {
                    return Err(INVALID);
                }
                Self::Matrix {
                    rows,
                    columns,
                    single: matrix["row_selection"] == "single",
                }
            }
            "bool" => Self::Toggle,
            "date" | "datetime" => Self::Date(Box::new(DateSpec::parse(raw)?)),
            "file" => Self::File {
                multi: raw["allow_multiple"] == true,
            },
            "collapsible" => Self::Section {
                collapsed: section["collapsed"] == true,
                grid: sub == "grid",
                borderless: section["borderless"] == true,
            },
            "action_button" => Self::Button {
                url: url(action, "url")?,
                context: action["context"].clone(),
            },
            _ => return Err("This dialog uses an unsupported field"),
        })
    }

    #[must_use]
    pub const fn input(&self) -> bool {
        !matches!(self, Self::Button { .. } | Self::Section { .. })
    }
    #[must_use]
    pub const fn multi(&self) -> bool {
        matches!(
            self,
            Self::Checks(_)
                | Self::Matrix { .. }
                | Self::Dynamic { multi: true, .. }
                | Self::Select { multi: true, .. }
                | Self::File { multi: true }
        )
    }
}

fn collect(
    elements: &Value,
    depth: usize,
    fields: &mut Vec<Element>,
    names: &mut HashSet<String>,
) -> Result<()> {
    for raw in elements.as_array().into_iter().flatten() {
        if depth > 3 || fields.len() >= 160 {
            return Err(INVALID);
        }
        let kind = Kind::parse(raw)?;
        let mut name = field(raw, "name");
        if name.is_empty() && !kind.input() {
            name = format!("@section-{}", fields.len());
        }
        if name.trim().is_empty() || name.len() > 1200 || !names.insert(name.clone()) {
            return Err(INVALID);
        }
        let label = clean(raw, "display_name");
        let section = matches!(kind, Kind::Section { .. });
        fields.push(Element {
            label: if label.is_empty() {
                name.clone()
            } else {
                label
            },
            name,
            depth,
            kind,
            optional: raw["optional"] == true,
            refresh: raw["refresh"] == true,
            before: raw["label_position"] == "before",
            placeholder: clean(raw, "placeholder"),
            help: clean(raw, "help_text"),
            initial: raw["default"].clone(),
        });
        if section {
            if depth == 3 {
                return Err(INVALID);
            }
            collect(
                &raw["collapsible_config"]["elements"],
                depth + 1,
                fields,
                names,
            )?;
        }
    }
    Ok(())
}

impl Form {
    pub(super) fn parse(raw: &Value) -> Result<Self> {
        let title = clean(raw, "title");
        let submit = clean(raw, "submit_label");
        let source = field(raw, "source_url");
        let buttons = field(raw, "submit_buttons");
        if title.is_empty()
            || (!source.is_empty() && !endpoint(&source))
            || !(raw["elements"].is_null() || raw["elements"].is_array())
        {
            return Err(INVALID);
        }
        let mut fields = Vec::new();
        collect(&raw["elements"], 0, &mut fields, &mut HashSet::new())?;
        let form = Self {
            title,
            fields,
            buttons,
            source,
            submit: if submit.is_empty() {
                "Submit".into()
            } else {
                submit
            },
            introduction: field(raw, "introduction_text"),
            icon: raw["icon_url"]
                .as_str()
                .filter(|s| inline::candidate(s))
                .map(str::to_owned),
            notify_cancel: raw["notify_on_cancel"] == true,
            refresh_on_return: raw["refresh_on_return"] == true,
            width: match raw["size"].as_str() {
                Some("large") => 940,
                Some("medium") => 720,
                _ => 532,
            },
            callback: field(raw, "callback_id"),
            state: field(raw, "state"),
        };
        if !form.buttons.is_empty() && form.submit_options().is_empty() {
            return Err(INVALID);
        }
        Ok(form)
    }
    #[must_use]
    pub fn submit_options(&self) -> &[Choice] {
        match self.find(&self.buttons).map(|e| &e.kind) {
            Some(Kind::Select {
                source: Source::Static(list),
                multi: false,
            }) => list,
            _ => &[],
        }
    }
    #[must_use]
    pub fn find(&self, key: &str) -> Option<&Element> {
        self.fields.iter().find(|f| f.name == key)
    }
    #[must_use]
    pub const fn can_refresh(&self) -> bool {
        !self.source.is_empty()
    }
}
