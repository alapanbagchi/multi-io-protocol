#![forbid(unsafe_code)]
//! Diagnostic CLI for `mio-daemon`: inspection, overlay demo, text input, and benchmarks.

mod args;
mod commands;

use anyhow::{Context, Result};
use args::{Cli, Command};
use clap::Parser;
use mio_client::MioClient;

fn main() {
    init_tracing();
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .try_init();
}

fn run(cli: Cli) -> Result<()> {
    let Cli {
        endpoint,
        client_name,
        auth_token,
        command,
    } = cli;

    match command {
        Command::Ping { count } => with_client(&endpoint, &client_name, &auth_token, |client| {
            commands::inspect::run_ping(client, count)
        }),
        Command::Workspaces => with_client(&endpoint, &client_name, &auth_token, |client| {
            commands::inspect::run_workspaces(client)
        }),
        Command::Windows { workspace_id } => {
            with_client(&endpoint, &client_name, &auth_token, |client| {
                commands::inspect::run_windows(client, workspace_id)
            })
        }
        Command::Inspect {
            window_id,
            workspace_id,
            max_depth,
            max_elements,
        } => with_client(&endpoint, &client_name, &auth_token, |client| {
            commands::inspect::run_inspect_window(
                client,
                workspace_id,
                window_id,
                max_depth,
                max_elements,
            )
        }),
        Command::DemoOverlay {
            seats,
            duration_secs,
            exclude_from_capture,
            theme,
        } => with_client(&endpoint, &client_name, &auth_token, |client| {
            commands::overlay::run_demo_overlay(
                client,
                seats,
                duration_secs,
                exclude_from_capture,
                theme.as_deref(),
            )
        }),
        Command::SendText {
            window_id,
            cdp_url,
            text,
            replace,
        } => with_client(&endpoint, &client_name, &auth_token, |client| {
            commands::input::run_send_text(client, window_id, cdp_url.as_deref(), &text, replace)
        }),
        Command::Bench {
            seats,
            frames_per_seat,
        } => {
            commands::bench::run_bench(&endpoint, &client_name, &auth_token, seats, frames_per_seat)
        }
        Command::Capture {
            window_id,
            region_id,
            workspace_id,
            max_width,
            out,
        } => with_client(&endpoint, &client_name, &auth_token, |client| {
            commands::capture::run_capture(
                client,
                workspace_id,
                window_id,
                region_id,
                max_width,
                &out,
            )
        }),
        Command::CdpTargets { port } => commands::capture::run_cdp_targets(port),
        Command::ResumeStop => with_client(&endpoint, &client_name, &auth_token, |client| {
            commands::capture::run_resume_stop(client)
        }),
    }
}

fn with_client(
    endpoint: &str,
    client_name: &str,
    auth_token: &str,
    operation: impl FnOnce(&mut MioClient) -> Result<()>,
) -> Result<()> {
    let mut client = commands::connect(endpoint, client_name, auth_token)?;
    match operation(&mut client) {
        Ok(()) => {
            client
                .goodbye(0)
                .context("failed to send Goodbye to daemon")?;
            Ok(())
        }
        Err(err) => {
            if let Err(goodbye_err) = client.goodbye(0) {
                tracing::debug!(error = %goodbye_err, "Goodbye after command failure failed");
            }
            Err(err)
        }
    }
}
