//! Render each physical size directly. A luminance mask cuts a transparent
//! rim so the panel's own color shows through on both light and dark desktops.
use murmur_core::activity::Badge;
use resvg::{tiny_skia, usvg};

const MARK: &str = include_str!("../../../assets/io.github.ripopov.Murmur.svg");

fn artwork(mark: &str, badge: Badge, small: bool) -> String {
    if !badge.unread && badge.attention == 0 {
        return mark.to_owned();
    }
    let label = match badge.attention {
        0 => String::new(),
        1..=99 => badge.attention.to_string(),
        _ => "99+".into(),
    };
    let (height, font, color) = if label.is_empty() {
        (20, 0, "#287cf2")
    } else if small {
        (34, 26, "#d82743")
    } else {
        (28, 22, "#d82743")
    };
    let width = match label.len() {
        3 => 60,
        2 => 42,
        _ => height,
    };
    let left = 62 - width;
    let top = 62 - height;
    let radius = height / 2;
    let x = left + width / 2;
    let y = top + radius + (font * 36 + 50) / 100;
    let gap = if small { 5 } else { 3 };
    let text = if label.is_empty() {
        String::new()
    } else {
        format!(
            r#"<text x="{x}" y="{y}" text-anchor="middle" fill="white" font-size="{font}" font-family="DejaVu Sans" font-weight="700">{label}</text>"#
        )
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64">
    <mask id="rim" maskUnits="userSpaceOnUse" x="0" y="0" width="64" height="64">
        <rect width="64" height="64" fill="white"/>
        <rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="black"/>
    </mask>
    <g mask="url(#rim)">{mark}</g>
    <rect x="{left}" y="{top}" width="{width}" height="{height}" rx="{radius}" fill="{color}"/>
    {text}</svg>"#,
        left - gap,
        top - gap,
        width + gap * 2,
        height + gap * 2,
        radius + gap
    )
}

fn raster(mark: &str, badge: Badge, size: u16) -> Option<Vec<u8>> {
    let source = artwork(mark, badge, size <= 22);
    let mut options = usvg::Options::default();
    if badge.attention != 0 {
        options
            .fontdb_mut()
            .load_font_data(include_bytes!("../../../assets/DejaVuDigits.ttf").to_vec());
    }
    let tree = usvg::Tree::from_str(&source, &options).ok()?;
    let scale = f32::from(size) / 64.;
    let mut icon = tiny_skia::Pixmap::new(size.into(), size.into())?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut icon.as_mut(),
    );
    Some(
        icon.pixels()
            .iter()
            .flat_map(|pixel| {
                let p = pixel.demultiply();
                [p.red(), p.green(), p.blue(), p.alpha()]
            })
            .collect(),
    )
}

pub(super) fn pixels(badge: Badge, size: u16) -> Option<Vec<u8>> {
    raster(MARK, badge, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn priority_digits_and_capture_of_the_panel_color() {
        let opaque = r#"<rect width="64" height="64" fill="black"/>"#;
        for size in [16, 22, 32, 48, 64, 128] {
            let count = Badge {
                attention: 18,
                unread: true,
            };
            let dot = Badge {
                attention: 0,
                unread: true,
            };
            for badge in [count, dot] {
                let data = raster(opaque, badge, size).expect("valid artwork");
                let pixels = data.as_chunks::<4>().0.iter();
                assert_eq!(pixels.len(), usize::from(size).pow(2));
                assert!(pixels.clone().any(|p| p[3] < 128));
                assert_eq!(
                    pixels
                        .clone()
                        .any(|p| p[3] > 200 && p[0] > 180 && p[2] < 130),
                    badge == count
                );
                assert_eq!(
                    pixels
                        .clone()
                        .any(|p| p[3] > 200 && p[2] > 180 && p[0] < 130),
                    badge == dot
                );
            }
            assert_eq!(
                pixels(count, size),
                pixels(
                    Badge {
                        unread: false,
                        ..count
                    },
                    size
                )
            );
            assert_ne!(
                pixels(count, size),
                pixels(
                    Badge {
                        attention: 12,
                        ..count
                    },
                    size
                )
            );
            assert_eq!(
                pixels(
                    Badge {
                        attention: 100,
                        ..dot
                    },
                    size
                ),
                pixels(
                    Badge {
                        attention: 999,
                        ..dot
                    },
                    size
                )
            );
            assert_ne!(pixels(Badge::default(), size), pixels(dot, size));
        }
    }
}
