//! Cursor theme selection for the overlay demo command.

use std::fs;

use anyhow::{Context, Result};

/// Built-in cursor theme presets cycled across demo seats by default.
pub(super) const PRESET_THEMES: [&str; 4] =
    ["figma-dart", "classic-os", "fluent-win11", "dark-core"];

/// Resolved `--theme` argument, either explicit or cycling built-in presets.
pub(super) enum ThemeSpec {
    Explicit(String),
    Cycle,
}

impl ThemeSpec {
    /// Parses `--theme`: `@path` reads a JSON file, otherwise passes through.
    pub(super) fn from_arg(theme: Option<&str>) -> Result<Self> {
        match theme {
            None => Ok(Self::Cycle),
            Some(spec) => {
                if let Some(path) = spec.strip_prefix('@') {
                    let json = fs::read_to_string(path)
                        .with_context(|| format!("failed to read theme file {path}"))?;
                    Ok(Self::Explicit(json))
                } else {
                    Ok(Self::Explicit(spec.to_owned()))
                }
            }
        }
    }

    /// Returns the theme string for the zero-based demo seat `index`.
    pub(super) fn for_seat(&self, index: u32) -> String {
        match self {
            Self::Explicit(spec) => spec.clone(),
            Self::Cycle => PRESET_THEMES[(index as usize) % PRESET_THEMES.len()].to_owned(),
        }
    }
}
