//! One-shot text input command.

use anyhow::{bail, Context, Result};
use mio_client::MioClient;
use mio_proto::{
    BindTarget, CreateSeat, DeliveryTier, InputFrame, InputOp, LeaseMode, OverlayConfig,
    TargetKind, TextCommitMode, CAP_ALL, SHARED_DESKTOP_WORKSPACE_ID,
};

/// Creates a temporary seat, optionally binds a target, commits text, and destroys the seat.
pub(crate) fn run_send_text(
    client: &mut MioClient,
    window_id: Option<u64>,
    cdp_url: Option<&str>,
    text: &str,
    replace: bool,
) -> Result<()> {
    if window_id.is_some() && cdp_url.is_some() {
        bail!("--window-id and --cdp-url cannot be used together");
    }

    let overlay = OverlayConfig {
        visible: false,
        exclude_from_capture: true,
        rgba_color: 0xFF9500FF,
        cursor_style: 0,
        badge_text: "mio-cli".to_owned(),
        theme_json: String::new(),
    };
    let request = CreateSeat {
        workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
        label: "mio-cli-send-text".to_owned(),
        requested_caps: CAP_ALL,
        flags: 0,
        overlay,
    };
    let seat = client
        .create_seat(request)
        .context("failed to create send-text seat")?;
    let seat_id = seat.seat_id;
    println!("Created seat {seat_id}");

    let result = send_text_with_seat(client, seat_id, window_id, cdp_url, text, replace);
    let cleanup = client
        .destroy_seat(seat_id)
        .context("failed to destroy send-text seat");

    result?;
    cleanup?;
    println!("Destroyed seat {seat_id}");
    Ok(())
}

fn send_text_with_seat(
    client: &mut MioClient,
    seat_id: u32,
    window_id: Option<u64>,
    cdp_url: Option<&str>,
    text: &str,
    replace: bool,
) -> Result<()> {
    let bound_tier = if let Some(window_id) = window_id {
        let request = BindTarget {
            seat_id,
            target_kind: TargetKind::WindowId,
            target_ref: window_id.to_le_bytes().to_vec(),
            lease_mode: LeaseMode::Exclusive,
        };
        let bound = client.bind_target(request).with_context(|| {
            format!("failed to bind seat {seat_id} to window 0x{window_id:016X}")
        })?;
        let lease_id = bound.lease_id;
        let tier = bound.resolved_tier;
        println!(
            "Bound seat {seat_id} to window 0x{window_id:016X}: tier={tier:?} lease={lease_id}"
        );
        Some(tier)
    } else if let Some(url) = cdp_url {
        let request = BindTarget {
            seat_id,
            target_kind: TargetKind::CdpEndpoint,
            target_ref: url.as_bytes().to_vec(),
            lease_mode: LeaseMode::Exclusive,
        };
        let bound = client
            .bind_target(request)
            .with_context(|| format!("failed to bind seat {seat_id} to CDP endpoint {url}"))?;
        let lease_id = bound.lease_id;
        let tier = bound.resolved_tier;
        println!("Bound seat {seat_id} to CDP endpoint {url}: tier={tier:?} lease={lease_id}");
        Some(tier)
    } else {
        None
    };

    let mode = if replace {
        TextCommitMode::ReplaceValue
    } else {
        TextCommitMode::Append
    };
    let frame = InputFrame {
        seat_id,
        frame_seq: 1,
        ops: vec![InputOp::TextCommit {
            text: text.to_owned(),
            mode,
        }],
    };
    frame.validate().context("invalid TextCommit frame")?;

    let ack = client
        .submit_frame(frame)
        .context("TextCommit submission failed")?;
    let resolved_tier = bound_tier.unwrap_or(ack.applied_tier);
    let applied_tier: DeliveryTier = ack.applied_tier;
    let latency_us = ack.latency_us;
    let status = ack.status;

    println!("Resolved tier: {resolved_tier:?}");
    println!("Applied tier: {applied_tier:?}");
    println!("Latency: {latency_us} us");
    if status != 0 {
        bail!("TextCommit rejected with status {status}");
    }
    Ok(())
}
