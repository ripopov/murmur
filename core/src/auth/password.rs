//! Public sign-up hints and signed-in password changes use one server policy.
use super::{Result, Value, flag};

#[derive(Clone, Copy)]
enum Required {
    Lower,
    Upper,
    Digit,
    Symbol,
}
impl Required {
    const fn label(self) -> &'static str {
        match self {
            Self::Lower => "lowercase",
            Self::Upper => "uppercase",
            Self::Digit => "a number",
            Self::Symbol => "a symbol",
        }
    }
    const fn matches(self, b: u8) -> bool {
        match self {
            Self::Lower => b.is_ascii_lowercase(),
            Self::Upper => b.is_ascii_uppercase(),
            Self::Digit => b.is_ascii_digit(),
            Self::Symbol => b == b' ' || b.is_ascii_punctuation() && !matches!(b, b'{' | b'}'),
        }
    }
}
pub struct Rules {
    min: usize,
    required: Vec<Required>,
}
impl Rules {
    pub fn parse(config: &Value) -> Self {
        let min = crate::positive(&config["PasswordMinimumLength"])
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(8);
        let required = [
            ("PasswordRequireLowercase", Required::Lower),
            ("PasswordRequireUppercase", Required::Upper),
            ("PasswordRequireNumber", Required::Digit),
            ("PasswordRequireSymbol", Required::Symbol),
        ]
        .into_iter()
        .filter_map(|(name, kind)| flag(config, name, false).then_some(kind))
        .collect();
        Self { min, required }
    }
    pub fn hint(&self) -> String {
        let mut rules = vec![format!("At least {} characters", self.min)];
        rules.extend(self.required.iter().map(|r| r.label().to_owned()));
        rules.join(", ")
    }
    pub fn check(&self, value: &str) -> Result<()> {
        if value.len() > 72 {
            return Err("Use at most 72 bytes for your password.");
        }
        if value.chars().count() < self.min {
            return Err("The new password is too short.");
        }
        for kind in &self.required {
            if !value.bytes().any(|b| kind.matches(b)) {
                return Err("The new password does not meet the server requirements.");
            }
        }
        Ok(())
    }
}
