//! Opaque sRGB colors in the six-digit format shared by both clients.
use color::{OpaqueColor, Srgb};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb([u8; 3]);

impl Rgb {
    pub const BLACK: Self = Self([0; 3]);
    pub const WHITE: Self = Self([255; 3]);

    #[must_use]
    pub const fn from_packed(value: u32) -> Self {
        let [_, r, g, b] = value.to_be_bytes();
        Self([r, g, b])
    }
    #[must_use]
    pub const fn packed(self) -> u32 {
        let [r, g, b] = self.0;
        u32::from_be_bytes([0, r, g, b])
    }
    const fn color(self) -> OpaqueColor<Srgb> {
        let [r, g, b] = self.0;
        OpaqueColor::from_rgb8(r, g, b)
    }
    #[must_use]
    pub fn contrast(self, other: Self) -> f32 {
        let a = self.color().relative_luminance() + 0.05;
        let b = other.color().relative_luminance() + 0.05;
        a.max(b) / a.min(b)
    }
    #[must_use]
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let c = self
            .color()
            .lerp_rect(other.color(), amount.clamp(0., 1.))
            .to_rgba8();
        Self([c.r, c.g, c.b])
    }
    /// Pre-team-bar Mattermost themes shade the header 20% toward black,
    /// rounding each channel down. floor(4c/5) = c - ceil(c/5).
    pub(super) fn legacy_team_bar(self) -> Self {
        Self(self.0.map(|c| c - c.div_ceil(5)))
    }
    /// Preserve legible choices. For low contrast, blend toward the more
    /// readable endpoint and test the quantized color that will be painted.
    #[must_use]
    pub fn readable_on(self, background: Self) -> Self {
        self.contrasting(background, 4.5)
    }
    /// Non-text indicators that convey selection, such as the active row stripe.
    #[must_use]
    pub fn marker_on(self, background: Self) -> Self {
        self.contrasting(background, 3.)
    }
    /// Preserve subtle tints (including Onyx's hover). Only separate a fill
    /// that would be practically indistinguishable from the surrounding area.
    #[must_use]
    pub fn tint_on(self, background: Self) -> Self {
        if self.contrast(background) < 1.04 {
            self.contrasting(background, 1.22)
        } else {
            self
        }
    }
    fn contrasting(self, background: Self, minimum: f32) -> Self {
        if self.contrast(background) >= minimum {
            return self;
        }
        let target = if Self::WHITE.contrast(background) > Self::BLACK.contrast(background) {
            Self::WHITE
        } else {
            Self::BLACK
        };
        let mut best = target;
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..8 {
            let t = f32::midpoint(lo, hi);
            let candidate = self.mix(target, t);
            if candidate.contrast(background) >= minimum {
                best = candidate;
                hi = t;
            } else {
                lo = t;
            }
        }
        best
    }
}
impl TryFrom<String> for Rgb {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        const INVALID: &str = "Enter a color like #3478ce.";
        let digits = s.strip_prefix('#').ok_or(INVALID)?;
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(INVALID);
        }
        u32::from_str_radix(digits, 16)
            .map(Self::from_packed)
            .map_err(|_| INVALID)
    }
}
impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:06x}", self.packed())
    }
}
impl From<Rgb> for String {
    fn from(color: Rgb) -> Self {
        color.to_string()
    }
}
