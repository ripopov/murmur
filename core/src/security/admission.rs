//! Resolve mandatory enrollment and updated terms before opening private
//! storage, starting the socket, or dispatching ordinary account commands.
use super::{Activation, Factor, Result, Session, Setup, Target, accepted, mfa, response};
use crate::{Command, Event, auth, field, quote::safe_id};
use async_channel::{Receiver, Sender};
use reqwest::Method;
use serde_json::{Value, json};

pub const DECLINED: &str = "You declined the terms and were signed out.";
const INTERRUPTED: &str = "Account setup was interrupted. Sign in again to continue.";
const INVALID: &str = "The server did not supply the current terms. Try again.";

#[derive(Default, Clone)]
pub struct Policy {
    mfa: bool,
    guests: bool,
    terms: Option<String>,
    interval: Option<i64>,
}
impl Policy {
    pub(crate) fn parse(config: &Value, license: &Value) -> Self {
        if !auth::flag(license, "IsLicensed", false) {
            return Self::default();
        }
        Self {
            mfa: auth::flag(license, "MFA", false)
                && auth::flag(config, "EnableMultifactorAuthentication", false)
                && auth::flag(config, "EnforceMultifactorAuthentication", false),
            guests: auth::flag(
                config,
                "GuestAccountsEnforceMultifactorAuthentication",
                false,
            ),
            terms: auth::flag(config, "EnableCustomTermsOfService", false)
                .then(|| field(config, "CustomTermsOfServiceId")),
            interval: match &config["CustomTermsOfServiceReAcceptancePeriod"] {
                value if value == 0 || value == "0" => Some(0),
                value => crate::positive(value).and_then(|n| n.checked_mul(86_400_000)),
            },
        }
    }
    pub(super) fn enforced(&self, me: &Value) -> bool {
        self.mfa
            && mfa::eligible(me)
            && (self.guests
                || !field(me, "roles")
                    .split_ascii_whitespace()
                    .any(|r| r == "system_guest"))
    }
    pub(super) fn due(&self, me: &Value, now: i64) -> bool {
        self.terms.as_ref().is_some_and(|id| {
            !safe_id(id)
                || me["terms_of_service_id"] != *id
                || self.interval.is_some_and(|period| {
                    let signed = me["terms_of_service_create_at"]
                        .as_i64()
                        .unwrap_or_default();
                    signed <= 0 || now.saturating_sub(signed) > period
                })
        })
    }
}

pub enum Requirement {
    Enroll(Setup),
    Review(Terms),
}
pub enum Answer {
    Activate(Activation),
    Terms(Decision),
}
pub struct Terms {
    owner: Target,
    pub text: String,
}
pub struct Decision {
    version: Target,
    agreed: bool,
}
impl Terms {
    fn fetch(s: &Session) -> Result<Self> {
        let row = response(s.get("terms_of_service"))?;
        let text = field(&row, "text");
        if text.trim().is_empty() {
            return Err(INVALID);
        }
        Ok(Self {
            owner: Target::parse(s, &row)?,
            text,
        })
    }
    #[must_use]
    pub fn decide(&self, agreed: bool) -> Answer {
        Answer::Terms(Decision {
            version: self.owner.clone(),
            agreed,
        })
    }
}
fn send(tx: &Sender<Event>, event: Event) -> Result<()> {
    tx.send_blocking(event).map_err(|_| INTERRUPTED)
}
fn next(rx: &Receiver<Command>) -> Result<Answer> {
    while let Ok(command) = rx.recv_blocking() {
        match command {
            Command::Answer(answer) => return Ok(answer),
            Command::Logout => break,
            _ => {}
        }
    }
    Err(INTERRUPTED)
}
fn enroll(s: &Session, factor: &Factor, tx: &Sender<Event>, rx: &Receiver<Command>) -> Result<()> {
    send(tx, Event::Required(Requirement::Enroll(factor.setup(s)?)))?;
    loop {
        let Answer::Activate(code) = next(rx)? else {
            return Err(INTERRUPTED);
        };
        match code.submit(s) {
            Ok(()) => return Ok(()),
            Err(issue) => send(tx, Event::AnswerRejected(issue))?,
        }
    }
}
fn review(s: &Session, tx: &Sender<Event>, rx: &Receiver<Command>) -> Result<()> {
    let terms = Terms::fetch(s)?;
    let mut current = terms.owner.id.clone();
    send(tx, Event::Required(Requirement::Review(terms)))?;
    loop {
        let Answer::Terms(answer) = next(rx)? else {
            return Err(INTERRUPTED);
        };
        let version = answer.version.checked(s)?;
        if version != current {
            return Err(INVALID);
        }
        // Never submit an old yes/no for terms published while reading.
        match Terms::fetch(s) {
            Err(e) => {
                send(tx, Event::AnswerRejected(e))?;
                continue;
            }
            Ok(latest) if latest.owner.id != current => {
                current.clone_from(&latest.owner.id);
                send(tx, Event::Required(Requirement::Review(latest)))?;
                continue;
            }
            Ok(_) => {}
        }
        let request = s
            .request(Method::POST, "users/me/terms_of_service")
            .json(&json!({"termsOfServiceId":version,"accepted":answer.agreed}));
        match accepted(request) {
            Ok(()) if answer.agreed => return Ok(()),
            Ok(()) => return Err(DECLINED),
            Err(e) => send(tx, Event::AnswerRejected(e))?,
        }
    }
}
pub fn admit(s: &Session, tx: &Sender<Event>, rx: &Receiver<Command>) -> Result<()> {
    let policy = &s.config.admission;
    if !policy.mfa && policy.terms.is_none() {
        return Ok(());
    }
    let me = response(s.get("users/me"))?;
    if me["id"] != s.me {
        return Err(crate::auth::WRONG_USER);
    }
    if policy.enforced(&me) && me["mfa_active"] != true {
        enroll(s, &Factor::from_row(s, &me)?, tx, rx)?;
    }
    if policy.due(&me, jiff::Timestamp::now().as_millisecond()) {
        review(s, tx, rx)?;
    }
    if rx.is_closed() {
        return Err(INTERRUPTED);
    }
    Ok(())
}
