//! Security policy guard for protected, elevated, and sensitive targets.

use mio_proto::PolicyReason;

use crate::backend::TargetSecurityInfo;

const DEFAULT_DENYLIST: &[&str] = &[
    "1password",
    "bitwarden",
    "keepassxc",
    "keepass",
    "consent.exe",
    "logonui.exe",
    "credentialuibroker.exe",
    "vgtray.exe",
    "vgc.exe",
    "easyanticheat",
    "beservice.exe",
];

/// Configurable policy guard denylist and allowlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyConfig {
    /// Built-in sensitive application denylist.
    pub builtin_denylist: Vec<String>,
    /// User-added denylist entries (case-insensitive substrings).
    pub user_denylist: Vec<String>,
    /// User allowlist entries that bypass sensitive/user denylist checks.
    pub user_allowlist: Vec<String>,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            builtin_denylist: DEFAULT_DENYLIST.iter().map(|s| (*s).to_owned()).collect(),
            user_denylist: Vec::new(),
            user_allowlist: Vec::new(),
        }
    }
}

impl PolicyConfig {
    /// Adds a user denylist entry.
    pub fn add_user_denylist(&mut self, entry: impl Into<String>) {
        self.user_denylist.push(entry.into());
    }

    /// Adds a user allowlist entry.
    pub fn add_user_allowlist(&mut self, entry: impl Into<String>) {
        self.user_allowlist.push(entry.into());
    }
}

/// Evaluates target security metadata against policy rules.
#[derive(Debug, Clone)]
pub struct PolicyGuard {
    config: PolicyConfig,
}

impl PolicyGuard {
    /// Creates a policy guard from configuration.
    #[must_use]
    pub fn new(config: PolicyConfig) -> Self {
        Self { config }
    }

    /// Returns the underlying configuration.
    #[must_use]
    pub const fn config(&self) -> &PolicyConfig {
        &self.config
    }

    /// Evaluates a target in priority order.
    pub fn evaluate(&self, info: &TargetSecurityInfo) -> Result<(), PolicyReason> {
        if info.is_protected_process {
            return Err(PolicyReason::ProtectedProcess);
        }
        if info.is_elevated_uipi {
            return Err(PolicyReason::ElevatedUipi);
        }
        if info.is_fullscreen_exclusive {
            return Err(PolicyReason::FullscreenExclusive);
        }
        if self.matches_any(
            &info.process_name,
            &info.app_id,
            &self.config.user_allowlist,
        ) {
            return Ok(());
        }
        if self.matches_any(
            &info.process_name,
            &info.app_id,
            &self.config.builtin_denylist,
        ) {
            return Err(PolicyReason::SensitiveApp);
        }
        if self.matches_any(&info.process_name, &info.app_id, &self.config.user_denylist) {
            return Err(PolicyReason::UserDenylist);
        }
        Ok(())
    }

    fn matches_any(&self, process_name: &str, app_id: &str, entries: &[String]) -> bool {
        let process_lc = process_name.to_ascii_lowercase();
        let app_lc = app_id.to_ascii_lowercase();
        entries.iter().any(|entry| {
            let needle = entry.trim().to_ascii_lowercase();
            !needle.is_empty() && (process_lc.contains(&needle) || app_lc.contains(&needle))
        })
    }
}
