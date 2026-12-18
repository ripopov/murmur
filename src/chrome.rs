//! All native hosts share a draggable GPUI Kit title bar. Linux can switch
//! decoration modes after opening, so consult the compositor on each render.
use crate::theme::Navigation::Header;
use gpui_kit::{
    App, ClickEvent, Decorations, FontWeight, Pixels, Size, Window, WindowBackgroundAppearance,
    WindowDecorations, WindowOptions,
    assets::IconName as I,
    component::{
        ActiveTheme, Icon, Sizable, TITLE_BAR_HEIGHT, TitleBar, h_flex, v_flex, window_paddings,
    },
    div,
    prelude::*,
    px,
};

pub fn options() -> WindowOptions {
    if cfg!(target_os = "linux") {
        WindowOptions {
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            ..TitleBar::window_options()
        }
    } else if cfg!(windows) {
        TitleBar::window_options()
    } else {
        WindowOptions::default()
    }
}

pub fn visible(window: &Window) -> bool {
    !window.is_fullscreen()
        && (cfg!(windows)
            || (cfg!(target_os = "linux")
                && matches!(window.window_decorations(), Decorations::Client { .. })))
}

/// The Kit root already supplies the Linux border and resize handles.
/// Don't count that shadow, its 1px border or our title in layout breakpoints.
pub fn viewport(window: &Window) -> Size<Pixels> {
    let mut size = window.viewport_size();
    if let Decorations::Client { tiling } = window.window_decorations() {
        let edges = window_paddings(window);
        let border = |tiled| if tiled { px(0.) } else { px(1.) };
        size.width -= edges.left + edges.right + border(tiling.left) + border(tiling.right);
        size.height -= edges.top + edges.bottom + border(tiling.top) + border(tiling.bottom);
    }
    if visible(window) {
        size.height -= TITLE_BAR_HEIGHT;
    }
    size
}

pub fn frame(
    title: &'static str,
    content: impl IntoElement,
    window: &Window,
    cx: &App,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui_kit::Div {
    let ink = Header.foreground(cx, cx.theme().foreground);
    // TitleBar supplies Win32 non-client hit tests and the Linux window menu,
    // drag, double-click and the desktop's preferred button order. Its Linux
    // Close action needs the same owner cleanup as a native close request.
    v_flex()
        .size_full()
        .when(visible(window), |d| {
            d.child(
                TitleBar::new()
                    .bg(Header.background(cx))
                    .text_color(ink)
                    .border_color(ink.opacity(0.13))
                    .on_close_window(close)
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap_2()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(Icon::new(I::AudioLines).small())
                            .child(title),
                    ),
            )
        })
        .child(div().min_h_0().flex_1().child(content))
}
