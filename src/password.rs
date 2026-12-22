//! Password rules apply to new credentials, never retroactively to sign-in.
use icu_normalizer::ComposingNormalizerBorrowed;
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Violation {
    Length,
    Uppercase,
    Lowercase,
    Digit,
    Special,
    Common,
}

pub struct Password(String);
impl Password {
    pub fn parse(input: &str) -> Result<Self, Violation> {
        // Limit work even for long runs of combining characters.
        if input.is_empty() || input.len() > 2048 {
            return Err(Violation::Length);
        }
        let value = ComposingNormalizerBorrowed::new_nfc().normalize(input);
        if value.chars().count() > 128 {
            return Err(Violation::Length);
        }
        Ok(Self(value.into_owned()))
    }
    pub(crate) fn text(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    minimum: u8,
    pub uppercase: bool,
    pub lowercase: bool,
    pub digit: bool,
    pub special: bool,
    pub reject_common: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            minimum: 8,
            uppercase: false,
            lowercase: false,
            digit: false,
            special: false,
            reject_common: true,
        }
    }
}
impl Policy {
    pub fn with_minimum(mut self, minimum: u8) -> Result<Self, Violation> {
        if !(8..=128).contains(&minimum) {
            return Err(Violation::Length);
        }
        self.minimum = minimum;
        Ok(self)
    }
    pub fn minimum(self) -> u8 {
        self.minimum
    }
    pub fn check(self, password: &Password, common: bool) -> Result<(), Violation> {
        let text = password.text();
        if text.chars().count() < usize::from(self.minimum) {
            return Err(Violation::Length);
        }
        let categories = CodePointMapData::<GeneralCategory>::new();
        let contains =
            |group: GeneralCategoryGroup| text.chars().any(|c| group.contains(categories.get(c)));
        if self.uppercase && !contains(GeneralCategoryGroup::UppercaseLetter) {
            return Err(Violation::Uppercase);
        }
        if self.lowercase && !contains(GeneralCategoryGroup::LowercaseLetter) {
            return Err(Violation::Lowercase);
        }
        if self.digit && !contains(GeneralCategoryGroup::DecimalNumber) {
            return Err(Violation::Digit);
        }
        if self.special
            && !contains(GeneralCategoryGroup::Punctuation)
            && !contains(GeneralCategoryGroup::Symbol)
        {
            return Err(Violation::Special);
        }
        if self.reject_common && common {
            return Err(Violation::Common);
        }
        Ok(())
    }
}

pub const WINDOW: i64 = 1800;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failures {
    pub count: u8,
    pub last: i64,
}
impl Failures {
    pub fn remaining(self, now: i64) -> i64 {
        let delay: i64 = match self.count {
            0..=3 => 0,
            4 => 30,
            5 => 60,
            6 => 120,
            7 => 300,
            _ => 900,
        };
        delay
            .saturating_sub(now.saturating_sub(self.last).max(0))
            .max(0)
    }
    pub fn next(previous: Option<Self>, now: i64) -> Self {
        let count = previous
            .filter(|p| now.saturating_sub(p.last) < WINDOW)
            .map_or(1, |p| p.count.saturating_add(1).min(8));
        Self { count, last: now }
    }
}

#[cfg(test)]
mod tests;
