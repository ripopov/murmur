use super::{Murmur, Panel};
use gpui_kit::AppContext;
use gpui_kit::{ClipboardItem, Context, PathPromptOptions};
use murmur_core::{appearance::Scheme, transfer::Id};
use std::path::Path;

impl Panel {
    fn value(&self, cx: &Context<Murmur>) -> Scheme {
        self.editor
            .as_ref()
            .map_or_else(|| self.draft.selected(self.dark).1.clone(), |e| e.value(cx))
    }
    fn begin(&mut self) -> Id {
        let id = Id::new_v4();
        self.pending = Some(id);
        self.message.clear();
        id
    }
}

enum Exchange {
    Import(Scheme),
    Saved,
    Cancelled,
}

impl Murmur {
    fn palette_result(
        &mut self,
        ticket: Id,
        result: Result<Exchange, &'static str>,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self
            .appearance
            .as_mut()
            .filter(|f| f.pending == Some(ticket))
        else {
            return;
        };
        f.pending = None;
        f.message = match result {
            Ok(Exchange::Import(scheme)) => {
                let dark = scheme.dark;
                match f.draft.save_palette(None, scheme) {
                    Ok(()) => {
                        f.draft.follow_server = false;
                        f.dark = dark;
                        "Palette imported. Save changes to keep it."
                    }
                    Err(e) => e,
                }
            }
            Ok(Exchange::Saved) => "Palette exported.",
            Ok(Exchange::Cancelled) => "",
            Err(e) => e,
        }
        .to_owned();
        Self::update_appearance(cx);
    }

    pub(super) fn copy_palette(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.appearance.as_mut() else {
            return;
        };
        let text = match f.value(cx).json() {
            Ok(json) => {
                cx.write_to_clipboard(ClipboardItem::new_string(json));
                "Palette JSON copied."
            }
            Err(e) => e,
        };
        text.clone_into(&mut f.message);
        cx.notify();
    }

    pub(super) fn paste_palette(&mut self, cx: &Context<Self>) {
        let Some(f) = self.appearance.as_mut() else {
            return;
        };
        let ticket = f.begin();
        let data = cx.read_from_clipboard_async();
        cx.spawn(async move |this, cx| {
            let result = data
                .await
                .ok()
                .flatten()
                .and_then(|item| item.text())
                .ok_or("Copy palette JSON first.")
                .and_then(|text| Scheme::parse(&text))
                .map(Exchange::Import);
            let _ = this.update(cx, |v, cx| v.palette_result(ticket, result, cx));
        })
        .detach();
    }

    pub(super) fn import_palette(&mut self, cx: &Context<Self>) {
        let Some(f) = self.appearance.as_mut() else {
            return;
        };
        let ticket = f.begin();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import palette".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = match prompt.await {
                Ok(Ok(Some(mut paths))) if paths.len() == 1 => {
                    let path = paths.remove(0);
                    cx.background_spawn(async move { Scheme::read(&path).map(Exchange::Import) })
                        .await
                }
                Ok(Ok(None)) => Ok(Exchange::Cancelled),
                _ => Err("Could not open the palette picker."),
            };
            let _ = this.update(cx, |v, cx| v.palette_result(ticket, result, cx));
        })
        .detach();
    }

    pub(super) fn export_palette(&mut self, cx: &Context<Self>) {
        let Some(f) = self.appearance.as_mut() else {
            return;
        };
        let ticket = f.begin();
        let scheme = f.value(cx);
        let folder = dirs::download_dir().or_else(dirs::home_dir);
        let prompt = cx.prompt_for_new_path(
            folder.as_deref().unwrap_or_else(|| Path::new(".")),
            Some("palette.json"),
        );
        cx.spawn(async move |this, cx| {
            let result = match prompt.await {
                Ok(Ok(Some(path))) => {
                    cx.background_spawn(
                        async move { scheme.write(&path).map(|()| Exchange::Saved) },
                    )
                    .await
                }
                Ok(Ok(None)) => Ok(Exchange::Cancelled),
                _ => Err("Could not open the save dialog."),
            };
            let _ = this.update(cx, |v, cx| v.palette_result(ticket, result, cx));
        })
        .detach();
    }
}
