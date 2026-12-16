//! Inspection commands: ping, workspace listing, and window listing.

use std::time::Instant;

use anyhow::{Context, Result};
use mio_client::MioClient;
use mio_proto::{
    Region, UiElementInfo, WorkspaceInfo, REGION_FLAG_CAPTURE_AVAILABLE, REGION_FLAG_PRIMARY,
    REGION_FLAG_VIRTUAL, UI_PATTERN_INVOKE, UI_PATTERN_SCROLL, UI_PATTERN_SELECT,
    UI_PATTERN_TOGGLE, UI_PATTERN_VALUE,
};

/// Sends `count` pings and prints per-ping RTT plus min/avg/max in microseconds.
pub(crate) fn run_ping(client: &mut MioClient, count: u32) -> Result<()> {
    if count == 0 {
        println!("No pings requested (count=0).");
        return Ok(());
    }

    let mut min_us = u128::MAX;
    let mut max_us = 0u128;
    let mut total_us = 0u128;

    for index in 0..count {
        let nonce = u64::from(index) + 1;
        let started = Instant::now();
        client
            .ping(nonce)
            .with_context(|| format!("ping {nonce} failed"))?;
        let elapsed_us = started.elapsed().as_micros();

        min_us = min_us.min(elapsed_us);
        max_us = max_us.max(elapsed_us);
        total_us += elapsed_us;

        let number = index + 1;
        println!("Ping {number}/{count}: {elapsed_us} us");
    }

    let avg_us = total_us / u128::from(count);
    println!("RTT min/avg/max over {count} pings: {min_us}/{avg_us}/{max_us} us");
    Ok(())
}

/// Lists all workspaces and their regions with geometry, DPI, and flags.
pub(crate) fn run_workspaces(client: &mut MioClient) -> Result<()> {
    let workspaces = client
        .list_workspaces()
        .context("failed to list workspaces")?;
    let count = workspaces.len();
    println!("Workspaces: {count}");

    for workspace in &workspaces {
        print_workspace(workspace);
        for region in &workspace.regions {
            print_region(region);
        }
    }
    Ok(())
}

/// Lists top-level windows in `workspace_id` with tier, policy, and bounds details.
pub(crate) fn run_windows(client: &mut MioClient, workspace_id: u32) -> Result<()> {
    let windows = client
        .list_windows(workspace_id)
        .with_context(|| format!("failed to list windows in workspace {workspace_id}"))?;
    let count = windows.len();
    println!("Windows in workspace {workspace_id}: {count}");

    for window in &windows {
        let window_id = window.window_id;
        let pid = window.pid;
        let tier = window.resolved_tier;
        let policy_flags = window.policy_flags;
        let app_id = &window.app_id;
        let title = &window.title;
        let bounds = window.bounds;
        println!(
            "HWND 0x{window_id:016X} pid={pid} tier={tier:?} policy=0x{policy_flags:08X} \
             bounds=({}, {}, {}x{}) app_id={app_id:?} title={title:?}",
            bounds.x, bounds.y, bounds.width, bounds.height
        );
    }
    Ok(())
}

/// Inspects a window's semantic UIA tree and prints indented elements.
pub(crate) fn run_inspect_window(
    client: &mut MioClient,
    workspace_id: u32,
    window_id: u64,
    max_depth: u8,
    max_elements: u16,
) -> Result<()> {
    let tree = client
        .inspect_window(workspace_id, window_id, max_depth, max_elements)
        .with_context(|| {
            format!("failed to inspect window 0x{window_id:016X} in workspace {workspace_id}")
        })?;
    let count = tree.elements.len();
    println!(
        "Window 0x{:016X} in workspace {workspace_id}: {count} element(s)",
        tree.window_id
    );
    for element in &tree.elements {
        print_element(element);
    }
    Ok(())
}

fn print_element(element: &UiElementInfo) {
    let depth = element.depth;
    let indent = "  ".repeat(usize::from(depth));
    let control_type = &element.control_type;
    let name = &element.name;
    let automation_id = &element.automation_id;
    let bounds = element.bounds;
    let patterns = format_patterns(element.patterns);
    println!(
        "{indent}depth={depth} control_type={control_type:?} name={name:?} \
         automation_id={automation_id:?} bounds=({}, {}, {}x{}) [{patterns}]",
        bounds.x, bounds.y, bounds.width, bounds.height
    );
}

fn format_patterns(patterns: u32) -> String {
    let mut names = Vec::new();
    if patterns & UI_PATTERN_INVOKE != 0 {
        names.push("INVOKE");
    }
    if patterns & UI_PATTERN_VALUE != 0 {
        names.push("VALUE");
    }
    if patterns & UI_PATTERN_TOGGLE != 0 {
        names.push("TOGGLE");
    }
    if patterns & UI_PATTERN_SELECT != 0 {
        names.push("SELECT");
    }
    if patterns & UI_PATTERN_SCROLL != 0 {
        names.push("SCROLL");
    }
    if names.is_empty() {
        "NONE".to_owned()
    } else {
        names.join("|")
    }
}

fn print_workspace(workspace: &WorkspaceInfo) {
    let workspace_id = workspace.workspace_id;
    let kind = workspace.kind;
    let capabilities = workspace.capabilities;
    let capture = workspace.capture_descriptor.as_deref().unwrap_or("-");
    println!("Workspace {workspace_id}: kind={kind:?} capabilities=0x{capabilities:016X} capture={capture}");
}

fn print_region(region: &Region) {
    let region_id = region.region_id;
    let width = region.width;
    let height = region.height;
    let x = region.x;
    let y = region.y;
    let scale_x = f64::from(region.scale_x_fp16) / 65_536.0;
    let scale_y = f64::from(region.scale_y_fp16) / 65_536.0;
    let refresh_hz = f64::from(region.refresh_mhz) / 1_000.0;
    let flags = region.flags;
    let flag_names = format_region_flags(flags);
    let name = &region.name;
    println!(
        "  Region {region_id}: {width}x{height} at ({x}, {y}) scale={scale_x:.3}x{scale_y:.3} \
         refresh={refresh_hz:.3}Hz flags=0x{flags:08X} [{flag_names}] name={name:?}"
    );
}

fn format_region_flags(flags: u32) -> String {
    let mut names = Vec::new();
    if flags & REGION_FLAG_PRIMARY != 0 {
        names.push("PRIMARY");
    }
    if flags & REGION_FLAG_VIRTUAL != 0 {
        names.push("VIRTUAL");
    }
    if flags & REGION_FLAG_CAPTURE_AVAILABLE != 0 {
        names.push("CAPTURE_AVAILABLE");
    }
    if names.is_empty() {
        "NONE".to_owned()
    } else {
        names.join("|")
    }
}
