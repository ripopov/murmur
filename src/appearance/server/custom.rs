use super::Murmur;
use gpui_kit::{
    AppContext, Context, Window,
    component::{
        Colorize,
        color_picker::{ColorPickerEvent, ColorPickerState},
    },
};
use murmur_core::appearance::{
    Rgb,
    server::{Code, Palette, Scope},
};

type Role = (&'static str, fn(&mut Palette) -> &mut Rgb);
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Sidebar,
    Messages,
    Indicators,
    Code,
}

impl Group {
    fn roles(self) -> &'static [Role] {
        match self {
            Self::Sidebar => &[
                ("Sidebar", |p| &mut p.sidebar_bg),
                ("Channel text", |p| &mut p.sidebar_text),
                ("Unread", |p| &mut p.sidebar_unread_text),
                ("Hover", |p| &mut p.sidebar_text_hover_bg),
                ("Active border", |p| &mut p.sidebar_text_active_border),
                ("Active text", |p| &mut p.sidebar_text_active_color),
                ("Team header", |p| &mut p.sidebar_header_bg),
                ("Header text", |p| &mut p.sidebar_header_text_color),
                ("Team bar", |p| &mut p.sidebar_team_bar_bg),
            ],
            Self::Messages => &[
                ("Chat", |p| &mut p.center_channel_bg),
                ("Chat text", |p| &mut p.center_channel_color),
                ("New messages", |p| &mut p.new_message_separator),
                ("Links", |p| &mut p.link_color),
                ("Button", |p| &mut p.button_bg),
                ("Button text", |p| &mut p.button_color),
                ("Error", |p| &mut p.error_text_color),
            ],
            Self::Indicators => &[
                ("Online", |p| &mut p.online_indicator),
                ("Away", |p| &mut p.away_indicator),
                ("Busy", |p| &mut p.dnd_indicator),
                ("Badge", |p| &mut p.mention_bg),
                ("Badge text", |p| &mut p.mention_color),
                ("Mention", |p| &mut p.mention_highlight_bg),
                ("Mention text", |p| &mut p.mention_highlight_link),
            ],
            Self::Code => &[],
        }
    }
}

impl Murmur {
    pub(super) fn custom_colors(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let group = self
            .remote_editor()
            .filter(|e| e.group.is_none())
            .map(|_| Group::Sidebar);
        self.custom_group(group, w, cx);
    }

    pub(super) fn custom_group(
        &mut self,
        group: Option<Group>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = self.appearance.as_ref().map(|f| f.focus.clone());
        let Some(editor) = self
            .edit_remote()
            .filter(|e| e.editable() && e.policy.custom)
        else {
            return;
        };
        editor.clipboard = None;
        editor.message.clear();
        if matches!(editor.scope, Scope::Inherit(_)) {
            editor.scope = Scope::Team(editor.team.clone());
        }
        if let Some(f) = focus {
            f.focus(w, cx);
        }
        editor.group = group;
        editor.controls.clear();
        if let Some(section) = group {
            let mut colors = *editor.selected.colors();
            for &(name, role) in section.roles() {
                let initial = crate::theme::color(*role(&mut colors));
                let picker = cx.new(|cx| ColorPickerState::new(w, cx).default_value(initial));
                cx.subscribe(&picker, move |v, source, e: &ColorPickerEvent, cx| {
                    if let Some(editor) = v.edit_remote()
                        && editor.editable()
                        && editor.policy.custom
                        && editor.controls.iter().any(|(_, p)| p == &source)
                        && let ColorPickerEvent::Change(Some(hsla)) = e
                    {
                        let mut opaque = *hsla;
                        opaque.a = 1.;
                        if let Ok(value) = Rgb::try_from(opaque.to_hex()) {
                            *role(editor.selected.customize()) = value;
                            editor.clipboard = None;
                            Self::update_appearance(cx);
                        }
                    }
                })
                .detach();
                editor.controls.push((name, picker));
            }
        }
        Self::update_appearance(cx);
    }

    pub(super) fn select_code(&mut self, code: Code, cx: &mut Context<Self>) {
        if let Some(editor) = self
            .edit_remote()
            .filter(|e| e.editable() && e.policy.custom)
        {
            editor.selected.set_code(code);
            editor.clipboard = None;
            Self::update_appearance(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_core::appearance::server::Theme;
    use std::collections::BTreeSet;

    #[test]
    fn each_picker_targets_one_distinct_mattermost_color() -> Result<(), &'static str> {
        let mut theme = Theme::parse(r#"{"type":"Denim"}"#)?;
        let mut labels = BTreeSet::new();
        let zero = String::from(Rgb::BLACK);
        let mut changed = 0;
        for group in [
            Group::Sidebar,
            Group::Messages,
            Group::Indicators,
            Group::Code,
        ] {
            for &(label, role) in group.roles() {
                assert!(labels.insert(label));
                let p = theme.customize();
                *role(p) = Rgb::BLACK;
                changed += 1;
                let slots = serde_json::json!(*p);
                let fields = slots.as_object().ok_or("palette")?;
                assert_eq!(fields.values().filter(|v| **v == zero).count(), changed);
                assert!(fields.len() >= changed);
            }
        }
        assert_eq!(
            changed,
            serde_json::json!(theme.colors())
                .as_object()
                .ok_or("palette")?
                .len()
        );
        assert_eq!(Theme::parse(&theme.json())?, theme);
        Ok(())
    }
}
