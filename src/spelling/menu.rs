use super::{Command, Murmur};
use gpui_kit::{
    App, Window,
    component::{input::default_context_menu, native_menu::NativeMenu},
    prelude::*,
};

impl Murmur {
    pub fn spelling_menu(
        &self,
        cx: &Context<Self>,
    ) -> impl Fn(NativeMenu, &mut Window, &mut App) -> NativeMenu + use<> {
        let owner = cx.weak_entity();
        let id = self.composer.entity_id();
        move |menu, _, cx| {
            owner
                .update(cx, |v, cx| v.in_chat(id, |v| v.word_menu(menu, cx)))
                .ok()
                .flatten()
                .unwrap_or_default()
        }
    }

    fn word_menu(&self, mut menu: NativeMenu, cx: &Context<Self>) -> NativeMenu {
        let field = self.composer.read(cx);
        let proof = &self.proof;
        let settings = &self.state.spelling;
        let action = |cmd| Box::new(proof.action(cmd));
        let offset = field
            .context_menu_offset()
            .unwrap_or_else(|| field.selected_range().start);
        let miss = proof.report.at(offset).or_else(|| {
            offset
                .checked_sub(1)
                .and_then(|i| proof.report.at(i))
                .filter(|m| m.range.end == offset)
        });
        if let Some(miss) = miss.filter(|miss| self.current_word(miss, cx)) {
            if let Some(choices) = proof.hints.get(&miss.word) {
                for text in choices {
                    menu = menu.menu(
                        text.clone(),
                        action(Command::Replace(miss.clone(), text.clone())),
                    );
                }
            } else {
                menu = menu.menu(
                    "Show suggestions",
                    action(Command::Review(Some(miss.clone()))),
                );
            }
            menu = menu
                .menu(
                    "Ignore for this session",
                    action(Command::Ignore(miss.clone())),
                )
                .menu("Add to dictionary", action(Command::Add(miss.clone())))
                .separator();
        } else if !settings.personal().is_empty() {
            let source = field.value();
            if let Some(range) = murmur_core::spelling::ranges(&source)
                .into_iter()
                .find(|r| r.contains(&offset))
                && let Some(word) = source.get(range)
                && settings.personal().contains(&word.to_lowercase())
            {
                menu = menu
                    .menu(
                        "Remove from dictionary",
                        action(Command::Remove(word.to_owned())),
                    )
                    .separator();
            }
        }
        let mut options = NativeMenu::new()
            .menu_with_check("Check spelling", settings.enabled, action(Command::Toggle))
            .menu("Languages and dictionary…", action(Command::Settings));
        let available = &proof.report.available;
        if !available.is_empty() {
            let selected = settings.selected(available);
            options = options.separator().menu_with_check(
                "Automatic",
                settings.languages.is_empty(),
                action(Command::Automatic),
            );
            for tag in available.iter().take(16) {
                options = options.menu_with_check(
                    tag.clone(),
                    selected.contains(tag),
                    action(Command::Language(tag.clone())),
                );
            }
        }
        default_context_menu(menu, field.context_menu_capabilities())
            .separator()
            .menu("Review spelling", action(Command::Review(None)))
            .submenu("Spelling", options)
    }
}
