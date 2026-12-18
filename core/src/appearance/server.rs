//! Mattermost theme preferences. Never interpret CSS, a theme image URI, or
//! formatting from the server. Only known color slots and syntax profiles apply.
use super::{Chat, Colors, Rgb, Scheme};
use crate::{Result, auth::flag};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

mod preferences;
pub use preferences::{Change, Scope, Snapshot, Themes};
#[cfg(test)]
pub(crate) mod tests;

// Color settings measured from the five presets in the compiled Mattermost
// 12.2 client. See licenses/Mattermost-compiled.md.
static PRESETS: LazyLock<[Theme; 5]> = LazyLock::new(|| {
    serde_json::from_str(include_str!("server/presets.json")).expect("bundled Mattermost colors")
});

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    #[serde(rename = "github")]
    GitHub,
    Monokai,
    SolarizedDark,
    SolarizedLight,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    pub sidebar_bg: Rgb,
    pub sidebar_text: Rgb,
    pub sidebar_unread_text: Rgb,
    pub sidebar_text_hover_bg: Rgb,
    pub sidebar_text_active_border: Rgb,
    pub sidebar_text_active_color: Rgb,
    pub sidebar_header_bg: Rgb,
    pub sidebar_header_text_color: Rgb,
    pub sidebar_team_bar_bg: Rgb,
    pub online_indicator: Rgb,
    pub away_indicator: Rgb,
    pub dnd_indicator: Rgb,
    pub mention_bg: Rgb,
    pub mention_color: Rgb,
    pub center_channel_bg: Rgb,
    pub center_channel_color: Rgb,
    pub new_message_separator: Rgb,
    pub link_color: Rgb,
    pub button_bg: Rgb,
    pub button_color: Rgb,
    pub error_text_color: Rgb,
    pub mention_highlight_bg: Rgb,
    pub mention_highlight_link: Rgb,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Theme {
    #[serde(rename = "type")]
    name: String,
    #[serde(rename = "codeTheme")]
    code: Code,
    #[serde(flatten)]
    palette: Palette,
}

fn preset(name: &str) -> Option<&'static Theme> {
    let name = match name {
        "Mattermost" => "Denim",
        "Organization" => "Sapphire",
        "Mattermost Dark" => "Indigo",
        "Windows Dark" => "Onyx",
        name => name,
    };
    PRESETS.iter().find(|t| t.name.eq_ignore_ascii_case(name))
}

fn rgb(input: &Value) -> Result<Rgb> {
    let s = input.as_str().ok_or("Expected a hex color.")?;
    if let Some(short) = s.strip_prefix('#').filter(|v| v.len() == 3 && v.is_ascii()) {
        let expanded: String = short.chars().flat_map(|c| [c, c]).collect();
        return Rgb::try_from(format!("#{expanded}"));
    }
    Rgb::try_from(s.to_owned())
}

impl Theme {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    #[must_use]
    pub const fn code(&self) -> Code {
        self.code
    }
    #[must_use]
    pub const fn colors(&self) -> &Palette {
        &self.palette
    }
    pub fn customize(&mut self) -> &mut Palette {
        "custom".clone_into(&mut self.name);
        &mut self.palette
    }
    pub fn set_code(&mut self, code: Code) {
        self.customize();
        self.code = code;
    }

    /// # Errors
    /// Malformed or oversized data and unsupported types cannot become a theme.
    pub fn parse(raw: &str) -> Result<Self> {
        const INVALID: &str = "Choose a valid Mattermost theme.";
        if raw.len() > 80_000 {
            return Err(INVALID);
        }
        let v: Value = serde_json::from_str(raw).map_err(|_| INVALID)?;
        let map = v.as_object().ok_or(INVALID)?;
        let present = |name: &str| map.get(name).filter(|v| !v.is_null());
        let kind = present("type").map_or(Ok(""), |v| v.as_str().ok_or(INVALID))?;
        if let Some(t) = preset(kind) {
            return Ok(t.clone());
        }
        if !matches!(kind, "custom" | "") {
            return Err(INVALID);
        }
        let mut theme = PRESETS[0].clone();
        theme.customize();
        let mut colors = json!(theme.palette);
        let mut found = false;
        for (key, value) in map {
            if !value.is_null()
                && let Some(color) = colors.get_mut(key)
            {
                *color = json!(rgb(value)?);
                found = true;
            }
        }
        if present("mentionBg").is_none()
            && let Some(alias) = present("mentionBj")
        {
            colors["mentionBg"] = json!(rgb(alias)?);
            found = true;
        }
        if present("sidebarTeamBarBg").is_none()
            && let Some(header) = present("sidebarHeaderBg")
        {
            colors["sidebarTeamBarBg"] = json!(rgb(header)?.legacy_team_bar());
        }
        if let Some(code) = present("codeTheme") {
            let code = code.as_str().ok_or(INVALID)?.to_ascii_lowercase();
            theme.code = serde_json::from_value(Value::String(code)).map_err(|_| INVALID)?;
            found = true;
        }
        if !found {
            return Err(INVALID);
        }
        theme.palette = serde_json::from_value(colors).map_err(|_| INVALID)?;
        Ok(theme)
    }

    fn document(&self) -> Value {
        let mut data = json!(self);
        data["mentionBj"] = json!(self.palette.mention_bg);
        data
    }

    /// The stored preference includes its type, so built-in themes can
    /// retain their identity and follow future updates to their presets.
    #[must_use]
    pub fn json(&self) -> String {
        self.document().to_string()
    }

    /// Mattermost's sharing box omits type. Pasting an edited copy of a
    /// preset must honor its new colors instead of restoring the preset.
    #[must_use]
    pub fn share_json(&self) -> String {
        let mut data = self.document();
        if let Some(fields) = data.as_object_mut() {
            fields.remove("type");
        }
        data.to_string()
    }

    #[must_use]
    pub fn scheme(&self) -> Scheme {
        let p = self.palette;
        let surface = p.center_channel_bg;
        let text = p.center_channel_color;
        let dark = surface.contrast(Rgb::WHITE) > surface.contrast(Rgb::BLACK);
        Scheme {
            name: if self.name == "custom" {
                "Custom".into()
            } else {
                self.name.clone()
            },
            dark,
            colors: Colors {
                window: p.sidebar_bg,
                surface,
                header: surface.mix(text, 0.06),
                header_text: p.sidebar_text,
                text,
                muted: text.mix(surface, 0.27),
                placeholder: text.mix(surface, 0.45),
                link: p.link_color,
                accent: p.button_bg,
                accent_text: p.button_color,
                divider: surface.mix(text, 0.17),
                avatar: p.sidebar_text_active_border,
            },
            chat: Chat {
                background: surface,
                incoming: surface.mix(text, 0.06),
                outgoing: surface.mix(p.button_bg, if dark { 0.26 } else { 0.12 }),
                pattern_opacity: 0.,
            },
        }
    }

    #[must_use]
    pub fn from_local(scheme: &Scheme) -> Self {
        let mut theme = PRESETS[if scheme.dark { 4 } else { 0 }].clone();
        let p = theme.customize();
        let colors = scheme.colors;
        p.sidebar_bg = colors.window;
        p.sidebar_text = colors.header_text;
        p.sidebar_header_bg = colors.header;
        p.sidebar_header_text_color = colors.header_text;
        p.sidebar_team_bar_bg = colors.window.mix(Rgb::BLACK, 0.2);
        p.sidebar_text_hover_bg = colors.window.mix(colors.header_text, 0.12);
        p.sidebar_text_active_color = colors.header_text.readable_on(colors.window);
        p.sidebar_text_active_border = colors.accent;
        p.sidebar_unread_text = colors.header_text.readable_on(colors.window);
        p.center_channel_bg = colors.surface;
        p.center_channel_color = colors.text;
        p.button_bg = colors.accent;
        p.button_color = colors.accent_text;
        p.link_color = colors.link;
        p.mention_bg = colors.accent;
        p.mention_color = colors.accent_text;
        theme
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Policy {
    pub enabled: bool,
    pub custom: bool,
    allowed: Vec<&'static Theme>,
    default: &'static Theme,
}

impl Policy {
    pub(crate) fn parse(raw: &Value) -> Self {
        let enabled = flag(raw, "EnableThemeSelection", false);
        let allowed: Vec<_> = raw["AllowedThemes"]
            .as_str()
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .collect();
        Self {
            enabled,
            custom: enabled && flag(raw, "AllowCustomThemes", false),
            allowed: PRESETS
                .iter()
                .filter(|t| {
                    allowed.is_empty()
                        || allowed
                            .iter()
                            .any(|name| name.eq_ignore_ascii_case(t.name()))
                })
                .collect(),
            default: raw["DefaultTheme"]
                .as_str()
                .and_then(preset)
                .unwrap_or(&PRESETS[0]),
        }
    }
    pub fn choices(&self) -> impl Iterator<Item = &'static Theme> + '_ {
        self.allowed.iter().copied()
    }
    #[must_use]
    pub fn allows(&self, theme: &Theme) -> bool {
        self.enabled
            && (if theme.name == "custom" {
                self.custom
            } else {
                self.allowed.contains(&theme)
            })
    }
}
