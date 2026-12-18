//! Font and layout choices are independent of palette and platform DPI.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Typography {
    pub interface: Face,
    pub chat: Face,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Face {
    /// An empty family uses the platform's default at render time.
    pub family: String,
    size: u16,
}

impl Default for Face {
    fn default() -> Self {
        Self {
            family: String::new(),
            size: 16,
        }
    }
}

impl Face {
    pub const MIN: u16 = 9;
    pub const MAX: u16 = 48;

    #[must_use]
    pub fn size(&self) -> u16 {
        self.size.clamp(Self::MIN, Self::MAX)
    }

    pub fn set_size(&mut self, value: u16) {
        self.size = value.clamp(Self::MIN, Self::MAX);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    columns: u16,
    pub opposite: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            columns: 80,
            opposite: true,
        }
    }
}

pub struct Bubble {
    pub maximum: f32,
    pub opposite: bool,
}

impl Layout {
    pub const MIN: u16 = 20;
    pub const MAX: u16 = 160;

    #[must_use]
    pub fn columns(self) -> u16 {
        self.columns.clamp(Self::MIN, Self::MAX)
    }

    pub fn set_columns(&mut self, value: u16) {
        self.columns = value.clamp(Self::MIN, Self::MAX);
    }

    /// Keep a single reading column when the pane is wide enough to fit
    /// two full-width messages. Narrow panes keep their avatar and margins.
    #[must_use]
    pub fn measure(self, advance: f32, viewport: f32) -> Bubble {
        let average = if advance.is_finite() && advance > 0. {
            advance
        } else {
            8.
        };
        let full = average.mul_add(f32::from(self.columns()), 24.).ceil();
        Bubble {
            maximum: full.min((viewport * 0.87).max(1.)),
            opposite: self.opposite && viewport <= full * 2.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn font_size_and_columns_are_independent_and_survive_storage() -> crate::fixture::Test {
        let old: super::super::Settings = serde_json::from_str(r#"{"mode":"Light"}"#)?;
        assert_eq!(old.layout.columns(), 80);
        assert!(old.layout.opposite);
        assert_eq!(old.typography.chat.size(), 16);
        let mut settings = old.clone();
        settings.typography.interface.set_size(12);
        settings.typography.chat.set_size(34);
        "Cascadia Mono".clone_into(&mut settings.typography.code);
        "Inter".clone_into(&mut settings.typography.chat.family);
        settings.layout.set_columns(40);
        settings.layout.opposite = false;
        assert_ne!(settings, old);
        let saved = serde_json::to_string(&settings)?;
        assert_eq!(
            serde_json::from_str::<super::super::Settings>(&saved)?,
            settings
        );
        assert_eq!(settings.typography.chat.size(), 34);
        assert_eq!(settings.typography.interface.size(), 12);
        assert_eq!(old.typography, Typography::default());
        let mut compact: Face = serde_json::from_str(r#"{"size":0}"#)?;
        assert_eq!(compact.size(), Face::MIN);
        compact.set_size(u16::MAX);
        assert_eq!(compact.size(), Face::MAX);
        Ok(())
    }

    #[test]
    fn bubble_width_depends_on_actual_metrics_pane_and_alignment() {
        let mut layout = Layout::default();
        assert!(layout.measure(8., 1328.).opposite);
        assert!(!layout.measure(8., 1329.).opposite);
        assert!(layout.measure(9., 1329.).opposite);
        assert!((layout.measure(8., 800.).maximum - 664.).abs() < 0.1);
        assert!((layout.measure(8., 400.).maximum - 348.).abs() < 0.1);
        layout.opposite = false;
        assert!(!layout.measure(8., 350.).opposite);
        layout.set_columns(0);
        assert_eq!(layout.columns(), 20);
        assert!((layout.measure(f32::NAN, 820.).maximum - 184.).abs() < 0.1);
        layout.set_columns(400);
        assert_eq!(layout.columns(), 160);
    }
}
