//! Persistent `mio.toml` configuration and effective daemon settings.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::DaemonArgs;

const DEFAULT_THEME: &str = "figma-dart";
const DEFAULT_IDLE_MS: u64 = 1500;
const DEFAULT_UIA_MS: u32 = 500;

/// Optional settings deserialized from a `mio.toml` file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DaemonFileConfig {
    /// Default cursor theme preset name or inline JSON specification.
    pub cursor_theme: Option<String>,
    /// Human idle time in milliseconds before yielded seats may resume.
    pub idle_threshold_ms: Option<u64>,
    /// UI Automation transaction timeout in milliseconds.
    pub uia_timeout_ms: Option<u32>,
    /// Whether audit summaries redact typed text and keystroke payloads.
    pub privacy_redact: Option<bool>,
    /// User-added policy denylist entries.
    pub user_denylist: Vec<String>,
    /// User policy allowlist entries.
    pub user_allowlist: Vec<String>,
    /// Optional maximum pointer-bearing frames per second per seat.
    pub max_pointer_fps: Option<u32>,
    /// Optional maximum key/text events per second per seat.
    pub max_key_eps: Option<u32>,
    /// Optional path to the rotated JSON Lines audit log.
    pub audit_log_path: Option<PathBuf>,
    /// Optional path to a bearer token file required for `Hello`.
    pub auth_token_file: Option<PathBuf>,
    /// Whether to disable the system tray icon.
    pub no_tray: Option<bool>,
}

impl DaemonFileConfig {
    /// Loads and parses a `mio.toml` file from `path`.
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("failed to read config {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("failed to parse config {}", path.display()))
    }

    /// Loads an explicit config path, or discovers `mio.toml` when unset.
    pub fn load_discovered(path: Option<&Path>) -> Result<Self> {
        if let Some(path) = path {
            return Self::load(path);
        }
        let Some(found) = discover_config_path() else {
            return Ok(Self::default());
        };
        if found.exists() {
            Self::load(&found)
        } else {
            Ok(Self::default())
        }
    }
}

fn discover_config_path() -> Option<PathBuf> {
    let local = PathBuf::from("mio.toml");
    if local.exists() {
        return Some(local);
    }
    std::env::var_os("APPDATA").map(|base| PathBuf::from(base).join("mio").join("mio.toml"))
}

/// Fully merged effective configuration used to start the daemon runtime.
#[derive(Debug, Clone)]
pub struct EffectiveConfig {
    /// Effective cursor theme spec or file.
    pub cursor_theme: String,
    /// Effective human idle threshold in milliseconds.
    pub idle_threshold_ms: u64,
    /// Effective UI Automation timeout in milliseconds.
    pub uia_timeout_ms: u32,
    /// Effective audit privacy redaction setting.
    pub privacy_redact: bool,
    /// Merged user denylist entries.
    pub user_denylist: Vec<String>,
    /// Merged user allowlist entries.
    pub user_allowlist: Vec<String>,
    /// Optional pointer frame rate quota override.
    pub max_pointer_fps: Option<u32>,
    /// Optional key event rate quota override.
    pub max_key_eps: Option<u32>,
    /// Optional rotated JSONL audit log path.
    pub audit_log_path: Option<PathBuf>,
    /// Whether the tray icon should be disabled.
    pub no_tray: bool,
    /// Expected bearer token bytes, when authentication is configured.
    pub auth_token: Option<Vec<u8>>,
}

/// Resolves CLI flags, optional `mio.toml`, and bearer token settings.
pub(crate) fn resolve(args: &DaemonArgs) -> Result<EffectiveConfig> {
    let file = DaemonFileConfig::load_discovered(args.config.as_deref())?;
    let cursor_theme = match (&file.cursor_theme, args.cursor_theme.as_str()) {
        (Some(theme), DEFAULT_THEME) if args.cursor_theme_file.is_none() && !theme.is_empty() => {
            theme.clone()
        }
        _ => args.cursor_theme.clone(),
    };
    let idle_threshold_ms = if args.idle_threshold_ms == DEFAULT_IDLE_MS {
        file.idle_threshold_ms.unwrap_or(DEFAULT_IDLE_MS)
    } else {
        args.idle_threshold_ms
    };
    let uia_timeout_ms = if args.uia_timeout_ms == DEFAULT_UIA_MS {
        file.uia_timeout_ms.unwrap_or(DEFAULT_UIA_MS)
    } else {
        args.uia_timeout_ms
    };
    let privacy_redact = if args.privacy_redact {
        file.privacy_redact.unwrap_or(true)
    } else {
        false
    };
    let token_file = args
        .auth_token_file
        .clone()
        .or_else(|| file.auth_token_file.clone());
    let auth_token = resolve_token(args.auth_token.as_deref(), token_file.as_deref())?;
    Ok(EffectiveConfig {
        cursor_theme,
        idle_threshold_ms,
        uia_timeout_ms,
        privacy_redact,
        user_denylist: file.user_denylist,
        user_allowlist: file.user_allowlist,
        max_pointer_fps: file.max_pointer_fps,
        max_key_eps: file.max_key_eps,
        audit_log_path: args.audit_log.clone().or(file.audit_log_path),
        no_tray: args.no_tray || file.no_tray.unwrap_or(false),
        auth_token,
    })
}

fn resolve_token(direct: Option<&str>, file: Option<&Path>) -> Result<Option<Vec<u8>>> {
    if let Some(raw) = direct {
        return Ok((!raw.is_empty()).then(|| raw.as_bytes().to_vec()));
    }
    let Some(path) = file else {
        return Ok(None);
    };
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read auth token file {}", path.display()))?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        anyhow::bail!("auth token file {} is empty", path.display());
    }
    Ok(Some(trimmed.as_bytes().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_toml_deserializes_with_defaults() {
        let parsed: DaemonFileConfig =
            toml::from_str("cursor_theme = \"dark-core\"\nprivacy_redact = false\n")
                .expect("partial mio.toml parses");
        assert_eq!(parsed.cursor_theme.as_deref(), Some("dark-core"));
        assert_eq!(parsed.privacy_redact, Some(false));
        assert!(parsed.user_denylist.is_empty());
        assert_eq!(parsed.no_tray, None);
    }

    #[test]
    fn token_file_trims_trailing_newline() {
        let mut path = std::env::temp_dir();
        path.push(format!("mio-token-test-{}", std::process::id()));
        fs::write(&path, "secret-token\n").expect("write token");
        let token = resolve_token(None, Some(&path)).expect("resolve token");
        let _ = fs::remove_file(&path);
        assert_eq!(token.as_deref(), Some(b"secret-token".as_slice()));
    }
}
