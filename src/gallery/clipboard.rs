//! GPUI 0.3 offers only text to other processes on Linux, even when the
//! in-process clipboard contains an image. Keep the system selection alive.
use gpui_kit::App;
#[cfg(target_os = "linux")]
mod desktop {
    use super::App;
    use std::{borrow::Cow, cell::RefCell};
    pub(super) type Data = arboard::ImageData<'static>;
    thread_local! {
        static OWNER:RefCell<Option<arboard::Clipboard>>=const{RefCell::new(None)};
    }
    pub(super) fn ready(bytes: &[u8], turns: u8) -> Result<Data, &'static str> {
        let (w, h, rgba) = murmur_core::media::rgba(bytes, turns)?;
        Ok(arboard::ImageData {
            width: usize::from(w),
            height: usize::from(h),
            bytes: Cow::Owned(rgba),
        })
    }
    pub(super) fn publish(data: Data, _cx: &App) -> &'static str {
        OWNER.with_borrow_mut(|owner| {
            if owner.is_none() {
                *owner = arboard::Clipboard::new().ok();
            }
            if let Some(board) = owner
                && board.set_image(data).is_ok()
            {
                "Copied"
            } else {
                "Cannot copy image"
            }
        })
    }
}
#[cfg(not(target_os = "linux"))]
mod desktop {
    use super::App;
    pub(super) type Data = murmur_core::media::Raster;
    pub(super) fn ready(bytes: &[u8], turns: u8) -> Result<Data, &'static str> {
        murmur_core::media::transformed(bytes, turns)
    }
    pub(super) fn publish(data: Data, cx: &App) -> &'static str {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&super::super::native(
            data,
        )));
        "Copied"
    }
}
pub(super) type Pixels = desktop::Data;
pub(super) fn prepare(bytes: &[u8], turns: u8) -> Result<Pixels, &'static str> {
    desktop::ready(bytes, turns)
}
pub(super) fn write(data: Pixels, cx: &App) -> &'static str {
    desktop::publish(data, cx)
}
