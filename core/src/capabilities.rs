//! Only keep the public settings needed to drive this account's client.
use crate::{Session, field, response};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub enum Feature {
    Uploads,
    PersonalTokens,
    EmailInvitations,
    GuestAccounts,
    GuestLinks,
    CustomEmoji,
    OverrideUsername,
    OverrideIcon,
    LinkPreviews,
    ImageProxy,
    EmojiPicker,
    Commands,
    Drafts,
    Typing,
    Priority,
    FileSearch,
    GroupMentions,
    CustomGroups,
    DirectoryGroups,
    Permalinks,
    Acknowledgements,
    Persistent,
    PersistentGuests,
    Scheduled,
    Bookmarks,
    Burn,
    Recurring,
}
#[derive(Clone)]
pub struct Capabilities {
    pub gifs: Option<crate::media::giphy::Provider>,
    pub themes: crate::appearance::server::Policy,
    pub(crate) admission: crate::security::Policy,
    pub typing: crate::signals::Policy,
    pub collapsed: bool,
    pub post_limit: usize,
    pub max_file_size: u64,
    pub site_url: String,
    pub recipient_limit: usize,
    pub notify_minutes: usize,
    pub burn_seconds: i64,
    features: HashSet<Feature>,
}
/// Settings that can be refreshed live from a single client config response.
/// Keep session-derived capabilities and user preferences intact.
pub struct ClientUpdate {
    pub themes: crate::appearance::server::Policy,
    pub gifs: Option<crate::media::giphy::Provider>,
    pub emoji: bool,
}
impl Default for Capabilities {
    fn default() -> Self {
        Self::parse(&Value::Null, "")
    }
}
impl Capabilities {
    pub(super) fn parse(config: &Value, pref: &str) -> Self {
        let flags = [
            ("EnableUserAccessTokens", Feature::PersonalTokens, false),
            ("EnableEmailInvitations", Feature::EmailInvitations, false),
            ("EnableGuestAccounts", Feature::GuestAccounts, false),
            ("EnableGuestMagicLink", Feature::GuestLinks, false),
            ("EnableFileAttachments", Feature::Uploads, true),
            ("EnableCustomEmoji", Feature::CustomEmoji, false),
            (
                "EnablePostUsernameOverride",
                Feature::OverrideUsername,
                false,
            ),
            ("EnablePostIconOverride", Feature::OverrideIcon, false),
            ("EnableEmojiPicker", Feature::EmojiPicker, true),
            ("EnableLinkPreviews", Feature::LinkPreviews, true),
            ("HasImageProxy", Feature::ImageProxy, false),
            ("EnableCommands", Feature::Commands, true),
            ("AllowSyncedDrafts", Feature::Drafts, false),
            ("EnableUserTypingMessages", Feature::Typing, true),
            ("PostPriority", Feature::Priority, false),
            ("PostAcknowledgements", Feature::Acknowledgements, false),
            ("AllowPersistentNotifications", Feature::Persistent, false),
            (
                "AllowPersistentNotificationsForGuests",
                Feature::PersistentGuests,
                false,
            ),
            ("ScheduledPosts", Feature::Scheduled, false),
            (
                "FeatureFlagRecurringScheduledPosts",
                Feature::Recurring,
                false,
            ),
            ("EnablePermalinkPreviews", Feature::Permalinks, true),
            ("EnableFileSearch", Feature::FileSearch, false),
            ("EnableCustomGroups", Feature::GroupMentions, false),
            ("EnableLdap", Feature::GroupMentions, false),
            ("EnableCustomGroups", Feature::CustomGroups, false),
            ("EnableLdap", Feature::DirectoryGroups, false),
        ];
        let val = &config["MaxPostSize"];
        let post_limit = val
            .as_str()
            .and_then(|v| v.parse::<u64>().ok())
            .or_else(|| val.as_u64())
            .filter(|&n| n > 0 && i32::try_from(n).is_ok())
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(16_383);
        let mut features: HashSet<_> = flags
            .into_iter()
            .filter_map(|(name, feature, default)| {
                let flag = &config[name];
                flag.as_bool()
                    .or_else(|| flag.as_str()?.parse().ok())
                    .unwrap_or(default)
                    .then_some(feature)
            })
            .collect();
        if !crate::auth::flag(config, "BuildEnterpriseReady", false) {
            features.remove(&Feature::GuestAccounts);
        }
        Self {
            admission: crate::security::Policy::default(),
            themes: crate::appearance::server::Policy::parse(config),
            gifs: crate::media::giphy::Provider::parse(config),
            typing: crate::signals::Policy::parse(config),
            collapsed: crate::threads::collapsed(&field(config, "CollapsedThreads"), pref),
            post_limit,
            burn_seconds: crate::positive(&config["BurnOnReadDurationSeconds"]).unwrap_or(600),
            max_file_size: crate::files::file_limit(config),
            site_url: field(config, "SiteURL"),
            recipient_limit: field(config, "PersistentNotificationMaxRecipients")
                .parse()
                .unwrap_or(5),
            notify_minutes: field(config, "PersistentNotificationIntervalMinutes")
                .parse()
                .unwrap_or(5),
            features,
        }
    }
    pub fn update_emoji_picker(&mut self, enabled: bool) {
        if enabled {
            self.features.insert(Feature::EmojiPicker);
        } else {
            self.features.remove(&Feature::EmojiPicker);
        }
    }
    #[must_use]
    pub fn enabled(&self, feature: Feature) -> bool {
        self.features.contains(&feature)
    }
    #[must_use]
    pub fn fits(&self, body: &str) -> bool {
        body.len() <= self.post_limit || body.chars().count() <= self.post_limit
    }
    #[must_use]
    pub fn fits_paste(&self, length: usize, selection: &str, insertion: &str) -> bool {
        length
            .saturating_sub(selection.chars().count())
            .saturating_add(insertion.chars().count())
            <= self.post_limit
    }
}
impl Session {
    pub(super) fn refresh_config(&self) -> crate::Result<ClientUpdate> {
        let config = response(self.get("config/client?format=old"))?;
        if !config.is_object() {
            return Err("Invalid server configuration");
        }
        self.http.configure_socket(&config);
        Ok(ClientUpdate {
            themes: crate::appearance::server::Policy::parse(&config),
            gifs: crate::media::giphy::Provider::parse(&config),
            emoji: crate::auth::flag(&config, "EnableEmojiPicker", true),
        })
    }
    pub(super) fn configure(&self) -> Capabilities {
        let config = response(self.get("config/client?format=old")).unwrap_or_default();
        self.http.configure_socket(&config);
        let kind = field(&config, "CollapsedThreads");
        let value = if matches!(kind.as_str(), "default_on" | "default_off") {
            let pref =
                response(self.get("users/me/preferences/display_settings/collapsed_reply_threads"))
                    .unwrap_or_default();
            field(&pref, "value")
        } else {
            String::new()
        };
        let mut caps = Capabilities::parse(&config, &value);
        let license = response(self.get("license/client?format=old")).unwrap_or_default();
        caps.admission = crate::security::Policy::parse(&config, &license);
        if license["IsLicensed"] == true || license["IsLicensed"] == "true" {
            caps.features.insert(Feature::Bookmarks);
            if !crate::auth::flag(&license, "GuestAccounts", false) {
                caps.features.remove(&Feature::GuestAccounts);
            }
            if license["LDAPGroups"] == true || license["LDAPGroups"] == "true" {
                caps.features.insert(Feature::GroupMentions);
                caps.features.insert(Feature::DirectoryGroups);
            } else {
                caps.features.remove(&Feature::DirectoryGroups);
                if !caps.enabled(Feature::CustomGroups) {
                    caps.features.remove(&Feature::GroupMentions);
                }
            }
            if license["SkuShortName"] == "advanced"
                && (config["EnableBurnOnRead"] == "true" || config["EnableBurnOnRead"] == true)
            {
                caps.features.insert(Feature::Burn);
            }
        } else {
            caps.features.remove(&Feature::GroupMentions);
            caps.features.remove(&Feature::CustomGroups);
            caps.features.remove(&Feature::DirectoryGroups);
            caps.features.remove(&Feature::GuestAccounts);
            caps.features.remove(&Feature::Scheduled);
            caps.features.remove(&Feature::Acknowledgements);
        }
        if !caps.enabled(Feature::Acknowledgements) {
            caps.features.remove(&Feature::Persistent);
        }
        caps
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn client_setting_shapes_and_unicode_post_limits() {
        let prefs = Capabilities::parse(
            &json!({"MaxPostSize":"7","EnableFileAttachments":"false","EnableCustomEmoji":true,"CollapsedThreads":"default_off"}),
            "on",
        );
        assert!(prefs.collapsed);
        assert!(prefs.enabled(Feature::CustomEmoji));
        assert!(!prefs.enabled(Feature::Uploads));
        assert!(prefs.enabled(Feature::EmojiPicker));
        assert!(prefs.fits("Привет🙂"));
        assert!(!prefs.fits("Привет🙂!"));
        assert!(prefs.fits_paste("Привет🙂".chars().count(), "вет", "вет"));
        assert!(!prefs.fits_paste("Привет🙂".chars().count(), "🙂", "🙂!"));
        // The serialized quote prefix counts even though it isn't in the text field.
        assert!(!prefs.fits_paste(3 + 5, "a", "🎨"));
        for bad in [
            json!("0"),
            json!(-1),
            json!(1.5),
            json!("invalid"),
            json!(4_294_967_296u64),
        ] {
            assert_eq!(
                Capabilities::parse(&json!({"MaxPostSize":bad}), "").post_limit,
                16_383
            );
        }
        let large = Capabilities::parse(&json!({"MaxPostSize":262_144}), "");
        assert_eq!(large.post_limit, 262_144);
    }
}
