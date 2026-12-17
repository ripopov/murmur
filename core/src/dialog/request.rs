//! Server endpoints are fixed. Callback URLs and state are only opaque
//! fields in a request to the signed-in Mattermost instance.
use super::{
    Answers, Dialog, Form, INVALID, Issues, Kind,
    form::{choices, clean},
};
use crate::{
    Attachment, Result, Session, field, integration::Choice, quote::safe_id, response,
    transfer::Control,
};
use reqwest::Method;
use serde_json::{Value, json};

pub enum Action {
    Submit(Option<String>),
    Cancel,
    Lookup {
        field: String,
        query: String,
    },
    Refresh(Option<String>),
    Execute(String),
    Upload {
        field: String,
        files: Vec<Attachment>,
        control: Control,
    },
}
enum Operation {
    Submit(Answers, Vec<String>),
    Refresh,
    Cancel,
    Lookup,
    Execute,
    Upload(Vec<Attachment>, Control),
}
pub struct Request {
    op: Operation,
    body: Value,
}
pub enum Reply {
    Complete,
    Rejected(Issues),
    Trigger(String),
    Options(Vec<Choice>),
    Uploaded(Vec<Attachment>),
    Next(Box<Form>, Answers, Vec<String>),
    Refreshed(Box<Form>),
}
impl Dialog {
    pub fn advance(&mut self, mut form: Form, values: Answers, files: Vec<String>) {
        self.previous = values;
        self.files = files;
        if form.callback.is_empty() {
            form.callback.clone_from(&self.form.callback);
        }
        self.form = form;
    }
    pub fn refresh(&mut self, mut form: Form) {
        if form.callback.is_empty() {
            form.callback.clone_from(&self.form.callback);
        }
        self.form = form;
    }
    fn body(&self, url: &str, values: &Answers) -> Value {
        json!({
            "url":url,"callback_id":self.form.callback,"state":self.form.state,
            "team_id":self.team(),"channel_id":self.channel(),"submission":values.0,"cancelled":false
        })
    }

    fn collect(&self, input: &Answers, strict: bool) -> std::result::Result<Answers, Issues> {
        let mut values = self.previous.clone();
        let latest = self.form.encode(input, strict)?;
        // A cleared field must not retain an earlier step's answer.
        for f in &self.form.fields {
            values.0.remove(&f.name);
        }
        values.0.extend(latest.0);
        Ok(values)
    }
    fn submit(
        &self,
        input: &Answers,
        button: Option<String>,
    ) -> std::result::Result<Request, Issues> {
        let mut current = input.clone();
        if self.form.buttons.is_empty() != button.is_none() {
            return Err(Issues::general("Choose a submit button"));
        }
        if let Some(value) = button {
            current.set(&self.form.buttons, value);
        }
        let values = self.collect(&current, true)?;
        let mut body = self.body(&self.url, &values);
        let mut ids = self.files.clone();
        for field in &self.form.fields {
            if matches!(field.kind, Kind::File { .. }) {
                for file in current.list(&field.name) {
                    if !ids.iter().any(|v| v == file) {
                        ids.push(file.into());
                    }
                }
            }
        }
        if ids.len() > 10 {
            return Err(Issues::general("A form can include up to ten files"));
        }
        if !ids.is_empty() {
            body["file_ids"] = json!(ids);
        }
        Ok(Request {
            op: Operation::Submit(values, ids),
            body,
        })
    }

    /// # Errors
    /// Field and form errors prevent the construction of any network request.
    pub fn prepare(&self, action: Action, input: &Answers) -> std::result::Result<Request, Issues> {
        let form = &self.form;
        let kind = |key: &str| form.find(key).map(|el| &el.kind);
        let invalid = || Issues::general(INVALID);
        let (op, body) = match action {
            Action::Submit(button) => return self.submit(input, button),
            Action::Cancel if form.notify_cancel => {
                let mut body = self.body(&self.url, &Answers::default());
                body["cancelled"] = Value::Bool(true);
                (Operation::Cancel, body)
            }
            Action::Refresh(field) if form.can_refresh() => {
                let mut body = self.body(&form.source, &self.collect(input, false)?);
                if let Some(key) = field {
                    if !form.find(&key).is_some_and(|e| e.refresh) {
                        return Err(invalid());
                    }
                    body["submission"]["selected_field"] = json!(key);
                }
                body["type"] = json!("refresh");
                (Operation::Refresh, body)
            }
            Action::Lookup { field, query } => {
                let Some(Kind::Dynamic { url, .. }) = kind(&field) else {
                    return Err(invalid());
                };
                let mut body = self.body(url, &self.collect(input, false)?);
                body["submission"]["selected_field"] = json!(field);
                body["submission"]["query"] = json!(query);
                (Operation::Lookup, body)
            }
            Action::Execute(field) => {
                let Some(Kind::Button { url, context }) = kind(&field) else {
                    return Err(invalid());
                };
                let mut body = json!({"url":url,"channel_id":self.channel(),"team_id":self.team()});
                if context.is_object() {
                    body["context"] = context.clone();
                }
                (Operation::Execute, body)
            }
            Action::Upload {
                field,
                files,
                control,
            } => {
                let Some(Kind::File { multi }) = kind(&field) else {
                    return Err(invalid());
                };
                let count = files.len()
                    + if *multi {
                        input.list(&field).count()
                    } else {
                        0
                    };
                if count == 0 || count > 10 || (!multi && count > 1) {
                    return Err(Issues::general("Check the number of files for this field"));
                }
                (
                    Operation::Upload(files, control),
                    json!({"channel_id":self.channel()}),
                )
            }
            _ => return Err(invalid()),
        };
        Ok(Request { op, body })
    }
}

fn rejected(raw: &Value) -> Option<Reply> {
    let mut issues = Issues::general(&clean(raw, "error"));
    if let Some(map) = raw["errors"].as_object() {
        for key in map.keys().take(160) {
            let text = clean(&raw["errors"], key);
            if !text.is_empty() {
                issues.fields.insert(key.clone(), text);
            }
        }
    }
    (!issues.empty()).then_some(Reply::Rejected(issues))
}

impl Request {
    pub(crate) const fn uploading(&self) -> bool {
        matches!(self.op, Operation::Upload(..))
    }
}
impl Session {
    pub(crate) fn dialog_request(&self, request: Request) -> Result<Reply> {
        let Request { op, mut body } = request;
        let path = match op {
            Operation::Execute => "actions/dialogs/execute",
            Operation::Lookup => "actions/dialogs/lookup",
            Operation::Upload(mut files, control) => {
                self.prepare_files(&field(&body, "channel_id"), &mut files, &control)?;
                return Ok(Reply::Uploaded(files));
            }
            _ => "actions/dialogs/submit",
        };
        if !matches!(op, Operation::Execute) {
            body["user_id"] = json!(self.me);
        }
        let raw = response(self.request(Method::POST, path).json(&body))?;
        if let Some(error) = rejected(&raw) {
            return Ok(error);
        }
        match op {
            Operation::Lookup => Ok(Reply::Options(choices(&raw["items"])?)),
            Operation::Execute => {
                let trigger = field(&raw, "trigger_id");
                if !safe_id(&trigger) {
                    return Err(INVALID);
                }
                Ok(Reply::Trigger(trigger))
            }
            _ if raw["type"] == "form" => {
                let form = Box::new(Form::parse(&raw["form"])?);
                match op {
                    Operation::Refresh => Ok(Reply::Refreshed(form)),
                    Operation::Submit(values, files) => Ok(Reply::Next(form, values, files)),
                    _ => Err(INVALID),
                }
            }
            _ if (raw.is_null() || raw.is_object())
                && matches!(raw["type"].as_str(), None | Some("" | "ok" | "navigate")) =>
            {
                Ok(Reply::Complete)
            }
            _ => Err(INVALID),
        }
    }
}
