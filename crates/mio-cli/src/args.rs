//! Command-line argument definitions for the MIO diagnostic CLI.

use clap::{Parser, Subcommand};
use mio_proto::DEFAULT_WINDOWS_PIPE;

/// Diagnostic CLI, overlay demo, and latency profiler for `mio-daemon`.
#[derive(Debug, Parser)]
#[command(
    name = "mio-cli",
    version,
    about = "Diagnostic CLI, overlay demo, and latency profiler for MIO"
)]
pub(crate) struct Cli {
    /// MIO daemon IPC endpoint.
    #[arg(long, default_value = DEFAULT_WINDOWS_PIPE)]
    pub(crate) endpoint: String,
    /// Client name sent in the MIO `Hello` handshake.
    #[arg(long, default_value = "mio-cli")]
    pub(crate) client_name: String,
    /// Optional authentication token sent in the MIO `Hello` handshake.
    #[arg(long, env = "MIO_AUTH_TOKEN", default_value = "")]
    pub(crate) auth_token: String,
    /// Diagnostic subcommand to execute.
    #[command(subcommand)]
    pub(crate) command: Command,
}

fn parse_u64_radix(input: &str) -> Result<u64, String> {
    let trimmed = input.trim();
    let parsed = match trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => trimmed.parse::<u64>(),
    };
    parsed.map_err(|err| format!("invalid window id {input:?}: {err}"))
}

/// Supported diagnostic subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Send heartbeat pings and report RTT statistics in microseconds.
    Ping {
        /// Number of ping requests to send.
        #[arg(default_value_t = 5)]
        count: u32,
    },
    /// List workspaces and their display regions.
    Workspaces,
    /// List top-level windows in a workspace.
    Windows {
        /// Workspace identifier to inspect.
        #[arg(default_value_t = 1)]
        workspace_id: u32,
    },
    /// Inspect a window's semantic UIA element tree.
    Inspect {
        /// Window identifier (decimal or `0x`-prefixed hexadecimal).
        #[arg(value_parser = parse_u64_radix)]
        window_id: u64,
        /// Workspace containing the target window.
        #[arg(long, default_value_t = 1)]
        workspace_id: u32,
        /// Maximum accessibility-tree depth to traverse.
        #[arg(long, default_value_t = 4)]
        max_depth: u8,
        /// Maximum number of elements to return.
        #[arg(long, default_value_t = 64)]
        max_elements: u16,
    },
    /// Animate colored virtual seats with highlight and pulse annotations.
    DemoOverlay {
        /// Number of virtual seats to animate.
        #[arg(default_value_t = 2)]
        seats: u32,
        /// Duration of the animation in seconds.
        #[arg(default_value_t = 5)]
        duration_secs: u64,
        /// Hide overlays from screen capture.
        #[arg(default_value_t = true, action = clap::ArgAction::Set)]
        exclude_from_capture: bool,
        /// Cursor theme preset, inline JSON, or `@path` to a theme JSON file.
        #[arg(long)]
        theme: Option<String>,
    },
    /// Submit a `TextCommit` operation through a temporary seat.
    SendText {
        /// Bind the seat to a window identifier.
        #[arg(long)]
        window_id: Option<u64>,
        /// Bind the seat to a Chrome DevTools Protocol endpoint.
        #[arg(long)]
        cdp_url: Option<String>,
        /// UTF-8 text to commit.
        #[arg(long)]
        text: String,
        /// Replace the focused field value instead of appending.
        #[arg(long, default_value_t = false)]
        replace: bool,
    },
    /// Measure multi-seat pointer-frame throughput and latency percentiles.
    Bench {
        /// Number of concurrent virtual seats.
        #[arg(default_value_t = 4)]
        seats: u32,
        /// Number of pointer frames submitted per seat.
        #[arg(default_value_t = 250)]
        frames_per_seat: u32,
    },
    /// Capture a window or desktop region and write PNG bytes to `--out`.
    Capture {
        /// Window identifier (decimal or `0x`-prefixed hexadecimal); 0 targets a region.
        #[arg(long, value_parser = parse_u64_radix, default_value_t = 0)]
        window_id: u64,
        /// Target region identifier (0 selects the primary region).
        #[arg(long, default_value_t = 0)]
        region_id: u32,
        /// Workspace containing the capture target.
        #[arg(long, default_value_t = 1)]
        workspace_id: u32,
        /// Maximum output width in pixels.
        #[arg(long, default_value_t = 1280)]
        max_width: u32,
        /// Output PNG file path.
        #[arg(long)]
        out: std::path::PathBuf,
    },
    /// Discover local Chromium CDP targets via the loopback `/json/list` endpoint.
    CdpTargets {
        /// Loopback DevTools HTTP port.
        #[arg(long, default_value_t = 9222)]
        port: u16,
    },
    /// Clear an active daemon emergency stop and resume seats.
    ResumeStop,
}
