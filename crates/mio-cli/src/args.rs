//! Command-line argument definitions for the MIO diagnostic CLI.

use clap::{Parser, Subcommand};
use mio_proto::DEFAULT_WINDOWS_PIPE;

/// Command-line inspection and diagnostic client for MIO.
#[derive(Debug, Parser)]
#[command(
    name = "mio-cli",
    version,
    about = "Command-line inspection and diagnostic client for MIO"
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{parse_u64_radix, Cli, Command};
    use clap::Parser;

    #[test]
    fn parse_u64_radix_handles_decimal_hex_whitespace_and_invalid() {
        assert_eq!(parse_u64_radix("0"), Ok(0));
        assert_eq!(parse_u64_radix("42"), Ok(42));
        assert_eq!(parse_u64_radix("  12345  "), Ok(12_345));
        assert_eq!(parse_u64_radix("0x1a2b"), Ok(0x1a2b));
        assert_eq!(parse_u64_radix("  0XDEADBEEF "), Ok(0xDEAD_BEEF));
        assert!(parse_u64_radix("").is_err());
        assert!(parse_u64_radix("0x").is_err());
        assert!(parse_u64_radix("0xZZ").is_err());
        assert!(parse_u64_radix("-1").is_err());
    }

    #[test]
    fn cli_parses_protocol_diagnostic_subcommands() {
        let ping = Cli::try_parse_from(["mio-cli", "ping", "3"]).expect("parse ping");
        assert!(matches!(ping.command, Command::Ping { count: 3 }));

        let inspect = Cli::try_parse_from([
            "mio-cli",
            "--endpoint",
            r"\\.\pipe\test",
            "inspect",
            "0x100",
            "--max-depth",
            "6",
            "--max-elements",
            "128",
        ])
        .expect("parse inspect");
        assert_eq!(inspect.endpoint, r"\\.\pipe\test");
        assert!(matches!(
            inspect.command,
            Command::Inspect {
                window_id: 0x100,
                workspace_id: 1,
                max_depth: 6,
                max_elements: 128,
            }
        ));

        let capture = Cli::try_parse_from([
            "mio-cli",
            "capture",
            "--window-id",
            "0X2A",
            "--out",
            "shot.png",
        ])
        .expect("parse capture");
        match capture.command {
            Command::Capture { window_id, out, .. } => {
                assert_eq!(window_id, 0x2A);
                assert_eq!(out, PathBuf::from("shot.png"));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        assert!(Cli::try_parse_from(["mio-cli", "unknown-subcommand"]).is_err());
        assert!(Cli::try_parse_from(["mio-cli", "inspect", "not-a-number"]).is_err());
    }
}
