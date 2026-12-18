//! Membership of an archived channel is separate from permission to read it.
//! Capture the exact archive and action the user confirmed, then revalidate.
use super::{Access, Info, Reply, Scope};
use crate::RequestBuilder;
use crate::{Result, Session, decode_response, discover, field, quote::safe_id, response};
use reqwest::{Method, StatusCode};
use serde_json::Value;

pub(super) fn membership(request: RequestBuilder) -> (Value, bool) {
    let Ok(result) = request.send() else {
        return (Value::Null, false);
    };
    let missing = matches!(
        result.status(),
        StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
    );
    (decode_response(result).unwrap_or_default(), missing)
}

#[derive(Clone, PartialEq, Eq)]
pub struct ArchiveMembership {
    channel: String,
    team: String,
    name: String,
    archived_at: i64,
    private: bool,
    join: bool,
}
impl ArchiveMembership {
    #[must_use]
    pub const fn joining(&self) -> bool {
        self.join
    }
    #[must_use]
    pub const fn private(&self) -> bool {
        self.private
    }
    pub(super) fn available(row: &Value, info: &Info, absent: bool) -> Option<Self> {
        if !info.archived || !info.channel() || !safe_id(&info.team_id) || discover::restricted(row)
        {
            return None;
        }
        let join = info.access == Access::Outside;
        if join && (!absent || info.kind != "O" || !info.grants.has("join_public_channels")) {
            return None;
        }
        Some(Self {
            channel: field(row, "id"),
            team: info.team_id.clone(),
            name: info.fields.display.clone(),
            archived_at: row["delete_at"].as_i64()?,
            private: info.kind == "P",
            join,
        })
    }
}

impl Session {
    pub(super) fn archive_membership(
        &self,
        scope: &Scope,
        path: &str,
        change: &ArchiveMembership,
    ) -> Result<Reply> {
        if scope.team()
            || scope.id() != change.channel
            || self.inspect(scope, path)?.archive_membership.as_ref() != Some(change)
        {
            return Err("The channel or your access changed. Check its current details.");
        }
        if change.join {
            self.join_channel(scope.id())?;
            Ok(Reply::Changed)
        } else {
            response(self.request(Method::DELETE, &format!("{path}/members/{}", self.me)))?;
            Ok(Reply::Left)
        }
    }
}
