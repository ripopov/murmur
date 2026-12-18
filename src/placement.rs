//! Window placement is device-local and has no account identifiers. The
//! application owns the writer so closing a window cannot drop its final move.
use gpui_kit::{
    App, Bounds, Context, Global, Pixels, Size, Window, WindowBounds, WindowOptions, px, size,
};
use murmur_core::navigation::Frame;
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tempfile::NamedTempFile;

type Rect = Bounds<Pixels>;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Placement {
    rect: Rect,
    maximized: bool,
    #[serde(default)]
    x11_inset: f32,
}

impl Placement {
    fn valid(self) -> bool {
        let rect = self.rect;
        let width = rect.size.width;
        let height = rect.size.height;
        (px(300.)..=px(32768.)).contains(&width)
            && (px(200.)..=px(32768.)).contains(&height)
            && [rect.origin.x, rect.origin.y]
                .into_iter()
                .all(|n| f32::from(n).is_finite())
    }

    fn fit(self, screen: Rect) -> Rect {
        // Keep the entire title bar reachable after a resolution or DPI change.
        let mut rect = self.rect;
        rect.size = rect.size.min(&screen.size);
        let limit = screen.bottom_right();
        rect.origin.x = rect.origin.x.clamp(
            screen.origin.x,
            (limit.x - rect.size.width).max(screen.origin.x),
        );
        rect.origin.y = rect.origin.y.clamp(
            screen.origin.y,
            (limit.y - rect.size.height).max(screen.origin.y),
        );
        rect
    }
}

#[derive(Clone, Copy)]
pub enum Surface {
    Main,
    Media,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    main: Option<Placement>,
    media: Option<Placement>,
}

impl Layout {
    fn path() -> Option<PathBuf> {
        Some(
            dirs::data_local_dir()?
                .join("murmur")
                .join("windows-v1.json"),
        )
    }
    fn read(path: &Path) -> Option<Self> {
        let mut bytes = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(4097)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 4096 {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }
    fn save(self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let file = NamedTempFile::new_in(parent)?;
        serde_json::to_writer(file.as_file(), &self)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
    pub fn load() -> Self {
        Self::path()
            .and_then(|path| Self::read(&path))
            .unwrap_or_default()
    }

    const fn get(self, surface: Surface) -> Option<Placement> {
        match surface {
            Surface::Main => self.main,
            Surface::Media => self.media,
        }
    }

    fn record(&mut self, surface: Surface, bounds: WindowBounds, inset: f32) -> bool {
        let prior = self.get(surface);
        let next = match bounds {
            WindowBounds::Windowed(rect) => Placement {
                rect,
                maximized: false,
                x11_inset: inset,
            },
            // X11 may report the entire screen instead of the restore area.
            WindowBounds::Maximized(rect) => Placement {
                rect: prior.map_or(rect, |p| p.rect),
                maximized: true,
                x11_inset: inset,
            },
            WindowBounds::Fullscreen(_) => return false,
        };
        if !next.valid() || prior == Some(next) {
            return false;
        }
        match surface {
            Surface::Main => self.main = Some(next),
            Surface::Media => self.media = Some(next),
        }
        true
    }
}

#[derive(Default)]
pub struct Origin(Cell<Option<gpui_kit::Point<Pixels>>>);
impl Origin {
    fn correct(&self, mut bounds: WindowBounds, inset: f32) -> WindowBounds {
        // Until its first move event, GPUI's X11 backend reports the requested
        // origin, two device pixels left of the actual CreateWindow position.
        // A resize alone updates only the dimensions. Correct once per sample
        // until a real origin arrives, including on an otherwise unchanged close.
        if let WindowBounds::Windowed(rect) = &mut bounds {
            if Some(rect.origin) == self.0.get() {
                rect.origin.x += px(inset);
            } else {
                self.0.set(None);
            }
        }
        bounds
    }
}
struct State {
    layout: Cell<Layout>,
    origins: [Origin; 2],
    updates: murmur_core::Writer<Layout>,
}
impl Global for State {}

pub fn init(layout: Layout, cx: &mut App) {
    // A renderer or a keychain request can occupy the entire GPUI pool on
    // small desktops. Give final window positions the same independent writer
    // as account data. Never defer the first write behind a UI timer.
    let mut next = std::time::Instant::now();
    let updates = murmur_core::Writer::new(move |snapshot: &Layout| {
        let delay = next.saturating_duration_since(std::time::Instant::now());
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
        next = std::time::Instant::now() + Duration::from_millis(32);
        if let Some(path) = Layout::path()
            && snapshot.save(&path).is_err()
        {
            eprintln!("Could not save Murmur window positions.");
        }
    });
    crate::shutdown::observe(updates.drain(), cx);
    cx.set_global(State {
        layout: Cell::new(layout),
        origins: Default::default(),
        updates,
    });
}

impl Surface {
    const fn initial_size(self) -> Size<Pixels> {
        match self {
            Self::Main => size(px(1100.), px(760.)),
            Self::Media => size(px(920.), px(606.)),
        }
    }

    pub fn options(self, cx: &App) -> WindowOptions {
        let prior = cx
            .global::<State>()
            .layout
            .get()
            .get(self)
            .filter(|p| p.valid());
        let mut initial = self.initial_size();
        if matches!(self, Self::Main)
            && let Some(display) = cx.primary_display()
        {
            let area = display.visible_bounds().size;
            if area.width >= px(1360.) && area.height >= px(708.) {
                initial = size(
                    (area.width - px(96.)).min(px(1512.)),
                    (area.height - px(76.)).min(px(938.)),
                );
            }
        }
        options(
            prior,
            initial,
            &cx.global::<State>().origins[self as usize],
            cx,
        )
    }
    pub fn track<T: 'static>(self, w: &mut Window, cx: &Context<T>) {
        cx.observe_window_bounds(w, move |_, w, cx| self.capture(w, cx))
            .detach();
        if matches!(self, Self::Media) {
            w.on_window_should_close(cx, move |w, cx| {
                self.capture(w, cx);
                true
            });
        }
    }
    pub fn capture(self, w: &Window, cx: &App) {
        if w.is_fullscreen() {
            return;
        }
        let state = cx.global::<State>();
        let mut layout = state.layout.get();
        let inset = if cx.compositor_name() == "X11" {
            2. / w.scale_factor()
        } else {
            0.
        };
        let bounds = state.origins[self as usize].correct(w.window_bounds(), inset);
        if layout.record(self, bounds, inset) {
            state.layout.set(layout);
            state.updates.submit(layout);
        }
    }
}

fn options(
    prior: Option<Placement>,
    initial_size: Size<Pixels>,
    origin: &Origin,
    cx: &App,
) -> WindowOptions {
    let display = prior.and_then(|p| {
        cx.displays()
            .into_iter()
            .find(|display| display.visible_bounds().contains(&p.rect.center()))
    });
    let mut rect = if let (Some(p), Some(display)) = (prior, &display) {
        let mut rect = p.fit(display.visible_bounds());
        // GPUI 0.3.0 adds two device pixels when creating an X11 window.
        if cx.compositor_name() == "X11" {
            rect.origin.x -= px(p.x11_inset.clamp(0., 8.));
        }
        rect
    } else {
        Bounds::centered(None, prior.map_or(initial_size, |p| p.rect.size), cx)
    };
    let minimum = size(px(360.), px(300.));
    rect.size = rect.size.max(&minimum);
    origin
        .0
        .set((cx.compositor_name() == "X11").then_some(rect.origin));
    let bounds = if prior.is_some_and(|p| p.maximized) {
        WindowBounds::Maximized(rect)
    } else {
        WindowBounds::Windowed(rect)
    };
    WindowOptions {
        app_id: Some("io.github.ripopov.Murmur".into()),
        icon: crate::accounts::tray::icon::pixels(murmur_core::activity::Badge::default(), 64)
            .and_then(|rgba| image::RgbaImage::from_raw(64, 64, rgba))
            .map(Arc::new),
        window_bounds: Some(bounds),
        display_id: display.map(|d| d.id()),
        window_min_size: Some(minimum),
        ..crate::chrome::options()
    }
}

impl From<Frame> for Placement {
    fn from(frame: Frame) -> Self {
        Self {
            rect: Rect::new(
                gpui_kit::point(px(frame.origin[0]), px(frame.origin[1])),
                size(px(frame.size[0]), px(frame.size[1])),
            ),
            x11_inset: frame.inset,
            maximized: frame.maximized,
        }
    }
}

impl Origin {
    pub fn thread_options(&self, frame: Option<Frame>, cx: &App) -> WindowOptions {
        options(
            frame.map(Placement::from).filter(|p| p.valid()),
            size(px(550.), px(710.)),
            self,
            cx,
        )
    }
    pub fn frame(&self, w: &Window, prior: Option<Frame>, cx: &App) -> Option<Frame> {
        let inset = if cx.compositor_name() == "X11" {
            2. / w.scale_factor()
        } else {
            0.
        };
        let (rect, maximized) = match self.correct(w.window_bounds(), inset) {
            WindowBounds::Windowed(r) => (r, false),
            WindowBounds::Maximized(r) => (prior.map_or(r, |p| Placement::from(p).rect), true),
            WindowBounds::Fullscreen(_) => return None,
        };
        Placement {
            rect,
            maximized,
            x11_inset: inset,
        }
        .valid()
        .then(|| Frame {
            origin: [rect.origin.x.into(), rect.origin.y.into()],
            size: [rect.size.width.into(), rect.size.height.into()],
            maximized,
            inset,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::point;

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    #[test]
    fn x11_resize_before_first_move_does_not_accumulate_offsets() {
        let start = rect(205., 124., 800., 600.);
        let origin = Origin(Cell::new(Some(start.origin)));
        let position = |x, width| {
            origin
                .correct(WindowBounds::Windowed(rect(x, 124., width, 600.)), 2.)
                .get_bounds()
                .origin
                .x
        };
        assert_eq!(position(205., 800.), px(207.));
        assert_eq!(position(205., 940.), px(207.));
        assert_eq!(position(304., 940.), px(304.));
        assert_eq!(position(205., 940.), px(205.));
    }

    #[test]
    fn use_work_area_including_negative_secondary_monitor_coordinates() {
        let left = rect(-1120., 30., 1120., 720.);
        let window = Placement {
            rect: rect(-1010., 100., 810., 620.),
            maximized: false,
            x11_inset: 0.,
        };
        assert_eq!(window.fit(left), window.rect);
        assert_eq!(
            Placement {
                rect: rect(-1360., 0., 1800., 1090.),
                ..window
            }
            .fit(left),
            left
        );
        assert_eq!(
            Placement {
                rect: rect(-420., 290., 800., 600.),
                ..window
            }
            .fit(left),
            rect(-800., 150., 800., 600.)
        );
        assert!(
            !Placement {
                rect: rect(0., 0., 32., 32.),
                ..window
            }
            .valid()
        );
        assert!(
            !Placement {
                rect: rect(f32::NAN, 0., 810., 620.),
                ..window
            }
            .valid()
        );
    }

    #[test]
    fn media_fullscreen_and_maximize_keep_independent_normal_bounds() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("layout");
        let mut layout = Layout::default();
        let normal = rect(200., 120., 800., 600.);
        let maximized = rect(0., 0., 1280., 900.);
        let media = rect(92., 120., 710., 495.);
        assert!(layout.record(Surface::Main, WindowBounds::Windowed(normal), 0.));
        assert!(!layout.record(Surface::Main, WindowBounds::Windowed(normal), 0.));
        layout.save(&path)?;
        assert!(layout.record(Surface::Media, WindowBounds::Windowed(media), 0.));
        assert!(!layout.record(Surface::Media, WindowBounds::Fullscreen(maximized), 0.));
        assert!(layout.record(Surface::Main, WindowBounds::Maximized(maximized), 0.));
        layout.save(&path)?;
        let saved = Layout::read(&path).ok_or(io::ErrorKind::InvalidData)?;
        assert_eq!(saved, layout);
        assert!(saved.main.is_some_and(|p| p.maximized && p.rect == normal));
        assert!(saved.media.is_some_and(|p| !p.maximized && p.rect == media));
        fs::write(&path, " ".repeat(4096) + "{}")?;
        assert!(Layout::read(&path).is_none());
        Ok(())
    }
}
