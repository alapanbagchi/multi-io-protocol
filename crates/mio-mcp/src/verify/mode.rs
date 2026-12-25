//! Verification mode parsing and defaults.

use anyhow::{bail, Result};
use serde_json::Value;

const SETTLE_FULL_MS: u64 = 80;
const SETTLE_UIA_MS: u64 = 25;

/// Selects whether verification includes pixel capture or only UI structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyMode {
    /// Compare both UI Automation structure and downsampled pixels.
    Full,
    /// Compare only UI Automation structure.
    Uia,
}

impl VerifyMode {
    /// Canonical lowercase name used in JSON reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            VerifyMode::Full => "full",
            VerifyMode::Uia => "uia",
        }
    }

    /// Default post-action settle delay for this verification mode.
    #[must_use]
    pub fn default_wait_ms(self) -> u64 {
        match self {
            VerifyMode::Full => SETTLE_FULL_MS,
            VerifyMode::Uia => SETTLE_UIA_MS,
        }
    }
}

/// Inputs accepted by [`parse_verify_mode`] (strings, optional strings, or JSON values).
pub trait VerifyModeInput {
    /// Returns the raw mode string, or `None` when omitted/null.
    fn verify_mode_text(&self) -> Result<Option<&str>>;
}

impl VerifyModeInput for &str {
    fn verify_mode_text(&self) -> Result<Option<&str>> {
        Ok(Some(*self))
    }
}

impl VerifyModeInput for String {
    fn verify_mode_text(&self) -> Result<Option<&str>> {
        Ok(Some(self.as_str()))
    }
}

impl VerifyModeInput for &String {
    fn verify_mode_text(&self) -> Result<Option<&str>> {
        Ok(Some(self.as_str()))
    }
}

impl VerifyModeInput for Option<&str> {
    fn verify_mode_text(&self) -> Result<Option<&str>> {
        Ok(*self)
    }
}

impl VerifyModeInput for &Value {
    fn verify_mode_text(&self) -> Result<Option<&str>> {
        match *self {
            Value::Null => Ok(None),
            Value::String(ref text) => Ok(Some(text.as_str())),
            _ => bail!("argument `verify_mode` must be a string"),
        }
    }
}

/// Parses `"full"` or `"uia"` case-insensitively, defaulting to [`VerifyMode::Full`].
pub fn parse_verify_mode(input: impl VerifyModeInput) -> Result<VerifyMode> {
    match input.verify_mode_text()? {
        None => Ok(VerifyMode::Full),
        Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "full" => Ok(VerifyMode::Full),
            "uia" => Ok(VerifyMode::Uia),
            _ => bail!("invalid verify_mode `{raw}`; expected `full` or `uia`"),
        },
    }
}
