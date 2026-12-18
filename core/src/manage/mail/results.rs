use super::Invitation;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Accepted,
    Refused(&'static str),
    Unknown,
}
pub struct Report {
    pub recipients: Vec<(String, Delivery)>,
}

fn rejection(error: &Value) -> Delivery {
    let Some(id) = error["id"].as_str().filter(|id| !id.is_empty()) else {
        return Delivery::Unknown;
    };
    Delivery::Refused(if id.contains("invalid_email") || id.contains("domain") {
        "Address or domain not allowed"
    } else if id.contains("deactivated") {
        "Account deactivated"
    } else if id.contains("already") || id.contains("exists") {
        "Already registered or invited"
    } else if id.contains("unable_to_send") {
        "Mail service unavailable"
    } else if id.contains("permission") {
        "Permission denied"
    } else {
        "Invitation declined by server"
    })
}

impl Report {
    fn all(invitation: &Invitation, delivery: Delivery) -> Self {
        Self {
            recipients: invitation
                .addresses
                .iter()
                .map(|email| (email.clone(), delivery))
                .collect(),
        }
    }
    pub(super) fn from_response(
        invitation: &Invitation,
        response: reqwest::Result<reqwest::blocking::Response>,
    ) -> Self {
        let Ok(response) = response else {
            return Self::all(invitation, Delivery::Unknown);
        };
        let status = response.status();
        if !status.is_success() {
            let outcome = match status.as_u16() {
                401 | 403 => Delivery::Refused("Permission denied"),
                429 => Delivery::Refused("Rate limited. Try again later"),
                400 | 422 => Delivery::Refused("Check addresses and channel access"),
                _ => Delivery::Unknown,
            };
            return Self::all(invitation, outcome);
        }
        let Ok(data) = response.json::<Value>() else {
            return Self::all(invitation, Delivery::Unknown);
        };
        Self::from_rows(invitation, &data)
    }

    pub(super) fn from_rows(invitation: &Invitation, data: &Value) -> Self {
        let mut responses = HashMap::new();
        for row in data.as_array().into_iter().flatten() {
            let Some(email) = row["email"].as_str() else {
                continue;
            };
            let state = match row.get("error") {
                Some(Value::Null) => Delivery::Accepted,
                Some(error) => rejection(error),
                None => Delivery::Unknown,
            };
            responses
                .entry(email.trim().to_lowercase())
                .and_modify(|previous| *previous = Delivery::Unknown)
                .or_insert(state);
        }
        Self {
            recipients: invitation
                .addresses
                .iter()
                .map(|email| {
                    (
                        email.clone(),
                        responses.remove(email).unwrap_or(Delivery::Unknown),
                    )
                })
                .collect(),
        }
    }

    #[must_use]
    pub fn failed(&self) -> Vec<String> {
        self.recipients
            .iter()
            .filter(|(_, r)| matches!(r, Delivery::Refused(_)))
            .map(|(e, _)| e.clone())
            .collect()
    }
}
