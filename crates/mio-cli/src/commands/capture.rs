//! Screen capture, CDP target discovery, and emergency-stop reset commands.

use std::path::Path;

use anyhow::{Context, Result};
use mio_client::MioClient;

/// Captures a window or region and writes the encoded PNG bytes to `out`.
pub(crate) fn run_capture(
    client: &mut MioClient,
    workspace_id: u32,
    window_id: u64,
    region_id: u32,
    max_width: u32,
    out: &Path,
) -> Result<()> {
    let frame = client
        .capture_target(workspace_id, window_id, region_id, max_width)
        .with_context(|| {
            format!(
                "failed to capture window 0x{window_id:016X} / region {region_id} \
                 in workspace {workspace_id}"
            )
        })?;
    std::fs::write(out, &frame.data)
        .with_context(|| format!("failed to write capture to {}", out.display()))?;
    println!(
        "Captured {}x{} {} ({} bytes) -> {}",
        frame.width,
        frame.height,
        frame.mime_type,
        frame.data.len(),
        out.display()
    );
    Ok(())
}

/// Queries the loopback CDP `/json/list` endpoint and prints discovered targets.
pub(crate) fn run_cdp_targets(port: u16) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("failed to build tokio runtime for CDP discovery")?;
    let targets = runtime
        .block_on(mio_bridge_cdp::fetch_target_list(port))
        .with_context(|| format!("failed to discover CDP targets on port {port}"))?;
    println!("CDP targets on 127.0.0.1:{port}: {}", targets.len());
    for target in &targets {
        let ws = target.web_socket_debugger_url.as_deref().unwrap_or("-");
        println!(
            "id={} type={} title={:?} url={:?} webSocketDebuggerUrl={ws}",
            target.id, target.target_type, target.title, target.url
        );
    }
    Ok(())
}

/// Clears daemon emergency-stop state and resumes seats.
pub(crate) fn run_resume_stop(client: &mut MioClient) -> Result<()> {
    client
        .resume_emergency_stop()
        .context("failed to resume from emergency stop")?;
    println!("Emergency stop cleared; seats resumed.");
    Ok(())
}
