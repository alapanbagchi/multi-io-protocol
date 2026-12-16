//! Per-seat worker setup, pointer-frame submission, and cleanup.

use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use mio_client::MioClient;
use mio_proto::{CreateSeat, InputFrame, InputOp, OverlayConfig, CAP_ALL};

use crate::commands::connect;

#[derive(Debug)]
pub(super) struct BenchWorkerConfig {
    pub(super) endpoint: String,
    pub(super) client_name: String,
    pub(super) auth_token: String,
    pub(super) index: u32,
    pub(super) workspace_id: u32,
    pub(super) region_id: u32,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) frames: u32,
}

pub(super) fn run_bench_worker(
    config: BenchWorkerConfig,
    ready_tx: Sender<Result<(), String>>,
    start_rx: Receiver<()>,
) -> Result<Vec<u32>> {
    let mut client = match connect(&config.endpoint, &config.client_name, &config.auth_token) {
        Ok(client) => client,
        Err(err) => {
            let _ = ready_tx.send(Err(format!("{err:#}")));
            return Err(err);
        }
    };

    let overlay = OverlayConfig {
        visible: false,
        exclude_from_capture: true,
        rgba_color: 0x34C759FF,
        cursor_style: 0,
        badge_text: config.client_name.clone(),
        theme_json: String::new(),
    };
    let create = CreateSeat {
        workspace_id: config.workspace_id,
        label: format!("Bench-{}", config.index + 1),
        requested_caps: CAP_ALL,
        flags: 0,
        overlay,
    };
    let seat = match client.create_seat(create) {
        Ok(seat) => seat,
        Err(err) => {
            let err = anyhow::Error::from(err).context("failed to create bench seat");
            let _ = ready_tx.send(Err(format!("{err:#}")));
            let _ = client.goodbye(0);
            return Err(err);
        }
    };
    let seat_id = seat.seat_id;
    if ready_tx.send(Ok(())).is_err() {
        let _ = client.destroy_seat(seat_id);
        let _ = client.goodbye(0);
        return Err(anyhow::anyhow!("bench coordinator disconnected"));
    }
    drop(ready_tx);

    if start_rx.recv().is_err() {
        let _ = client.destroy_seat(seat_id);
        let _ = client.goodbye(0);
        return Err(anyhow::anyhow!("bench start signal cancelled"));
    }

    let result = submit_bench_frames(&mut client, &config, seat_id);
    let cleanup = client
        .destroy_seat(seat_id)
        .context("failed to destroy bench seat");
    if let Err(err) = client.goodbye(0) {
        tracing::debug!(error = %err, "bench worker Goodbye failed");
    }
    let samples = result?;
    cleanup?;
    Ok(samples)
}

fn submit_bench_frames(
    client: &mut MioClient,
    config: &BenchWorkerConfig,
    seat_id: u32,
) -> Result<Vec<u32>> {
    let mut samples = Vec::with_capacity(config.frames as usize);
    let center_x = config.width / 2.0;
    let center_y = config.height / 2.0;
    let radius_x = (config.width * 0.30).max(20.0);
    let radius_y = (config.height * 0.30).max(20.0);
    let phase = config.index as f32 * 0.7;

    for frame_index in 0..config.frames {
        let angle = frame_index as f32 * 0.05 + phase;
        let x = center_x + radius_x * angle.cos();
        let y = center_y + radius_y * angle.sin();
        let frame = InputFrame {
            seat_id,
            frame_seq: frame_index + 1,
            ops: vec![InputOp::PointerMoveAbs {
                region_id: config.region_id,
                x,
                y,
            }],
        };
        frame.validate().context("bench frame failed validation")?;

        let started = Instant::now();
        let ack = client
            .submit_frame(frame)
            .context("bench submit_frame failed")?;
        let elapsed_us = u32::try_from(started.elapsed().as_micros()).unwrap_or(u32::MAX);
        if ack.status != 0 {
            bail!(
                "bench frame {} rejected with status {}",
                frame_index + 1,
                ack.status
            );
        }
        samples.push(elapsed_us);
    }
    Ok(samples)
}
