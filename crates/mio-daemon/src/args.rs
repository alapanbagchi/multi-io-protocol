//! Command-line arguments for the `mio-daemon` executable.

use std::path::PathBuf;

use clap::{ArgAction, Parser};
use mio_proto::DEFAULT_WINDOWS_PIPE;

/// Configuration parsed from the `mio-daemon` command line.
#[derive(Debug, Clone, Parser)]
#[command(
    name = "mio-daemon",
    version,
    about = "Native Windows Multi-IO protocol daemon"
)]
pub struct DaemonArgs {
    /// Named Pipe endpoint to listen on.
    #[arg(long, default_value = DEFAULT_WINDOWS_PIPE)]
    pub pipe: String,

    /// Optional path to a persistent `mio.toml` configuration file.
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Disable the Windows DirectComposition overlay renderer.
    #[arg(long)]
    pub no_overlay: bool,

    /// Disable the passive Raw Input human watcher / hotkey thread.
    #[arg(long)]
    pub no_human_watcher: bool,

    /// Disable the native Win32 system tray icon thread.
    #[arg(long)]
    pub no_tray: bool,

    /// Human idle time in milliseconds before yielded seats may resume.
    #[arg(long, default_value_t = 1500)]
    pub idle_threshold_ms: u64,

    /// UI Automation transaction timeout in milliseconds.
    #[arg(long, default_value_t = 500)]
    pub uia_timeout_ms: u32,

    /// Redact typed text and key payloads from audit summaries.
    #[arg(
        long,
        default_value_t = true,
        num_args = 0..=1,
        default_missing_value = "true",
        action = ArgAction::Set
    )]
    pub privacy_redact: bool,

    /// Default tracing log level when `RUST_LOG` is not set.
    #[arg(long, default_value = "info")]
    pub log_level: String,

    /// Default cursor theme preset name or inline JSON specification.
    #[arg(long, default_value = "figma-dart")]
    pub cursor_theme: String,

    /// Path to a JSON cursor theme file; overrides `--cursor-theme` when set.
    #[arg(long)]
    pub cursor_theme_file: Option<PathBuf>,

    /// Local bearer token required in `Hello.auth_token`.
    #[arg(long, env = "MIO_AUTH_TOKEN")]
    pub auth_token: Option<String>,

    /// Path to a file containing the required local bearer token.
    #[arg(long)]
    pub auth_token_file: Option<PathBuf>,

    /// Path to a rotated JSON Lines audit log sink.
    #[arg(long)]
    pub audit_log: Option<PathBuf>,
}

impl DaemonArgs {
    /// Builds minimal headless daemon arguments for integration tests.
    #[must_use]
    pub fn for_test(pipe: impl Into<String>) -> Self {
        Self {
            pipe: pipe.into(),
            config: None,
            no_overlay: true,
            no_human_watcher: true,
            no_tray: true,
            idle_threshold_ms: 1500,
            uia_timeout_ms: 500,
            privacy_redact: true,
            log_level: "warn".to_owned(),
            cursor_theme: "figma-dart".to_owned(),
            cursor_theme_file: None,
            auth_token: None,
            auth_token_file: None,
            audit_log: None,
        }
    }
}
