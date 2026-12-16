//! Animated multi-seat overlay demo command.

use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use mio_client::{ClientError, MioClient};
use mio_proto::{
    AnnotationKind, CreateSeat, ErrorCode, InputFrame, InputOp, OverlayConfig, Region, CAP_ALL,
    SEAT_FLAG_AUTO_RESUME,
};

use crate::commands::cleanup::{destroy_best_effort, destroy_demo_seats};
use crate::commands::events::drain_events;
use crate::commands::resolve_shared_region;
use crate::commands::stats::{trajectory, trajectory_bounds};
use crate::commands::theme::ThemeSpec;

const TICK: Duration = Duration::from_millis(16);
const SEAT_COLORS: [u32; 8] = [
    0xFF3B30FF, 0x34C759FF, 0x007AFFFF, 0xFF9500FF, 0xAF52DEFF, 0xFF2D55FF, 0x5AC8FAFF, 0xFFCC00FF,
];

#[derive(Debug)]
pub(super) struct DemoSeat {
    pub(super) seat_id: u32,
    frame_seq: u32,
    phase: f32,
    circular: bool,
}

/// Creates colored seats, animates them while logging arbitration events, then destroys them.
pub(crate) fn run_demo_overlay(
    client: &mut MioClient,
    seats: u32,
    duration_secs: u64,
    exclude_from_capture: bool,
    theme: Option<&str>,
) -> Result<()> {
    if seats == 0 {
        println!("No seats requested; nothing to animate.");
        return Ok(());
    }

    let (workspace_id, region) = resolve_shared_region(client)?;
    let mut demo_seats =
        create_demo_seats(client, workspace_id, seats, exclude_from_capture, theme)?;
    let seat_count = demo_seats.len();
    println!(
        "Animating {seat_count} seat(s) in workspace {workspace_id} region {} for {duration_secs}s \
         (exclude_from_capture={exclude_from_capture})",
        region.region_id
    );

    let animation = animate(
        client,
        &region,
        &mut demo_seats,
        Duration::from_secs(duration_secs),
    );
    let cleanup = destroy_demo_seats(client, &demo_seats);

    animation?;
    cleanup?;
    println!("Demo overlay finished: destroyed {seat_count} seat(s).");
    Ok(())
}

fn create_demo_seats(
    client: &mut MioClient,
    workspace_id: u32,
    seats: u32,
    exclude_from_capture: bool,
    theme: Option<&str>,
) -> Result<Vec<DemoSeat>> {
    let theme_spec = ThemeSpec::from_arg(theme)?;
    let mut created = Vec::with_capacity(seats as usize);

    for index in 0..seats {
        let badge = format!("Agent-{}", index + 1);
        let overlay = OverlayConfig {
            visible: true,
            exclude_from_capture,
            rgba_color: SEAT_COLORS[(index as usize) % SEAT_COLORS.len()],
            cursor_style: 0,
            badge_text: badge.clone(),
            theme_json: theme_spec.for_seat(index),
        };
        let request = CreateSeat {
            workspace_id,
            label: badge.clone(),
            requested_caps: CAP_ALL,
            flags: SEAT_FLAG_AUTO_RESUME,
            overlay,
        };

        match client.create_seat(request) {
            Ok(seat) => {
                let seat_id = seat.seat_id;
                println!("Created seat {seat_id} ({badge})");
                created.push(DemoSeat {
                    seat_id,
                    frame_seq: 0,
                    phase: index as f32 * 0.9,
                    circular: index % 2 == 0,
                });
            }
            Err(err) => {
                destroy_best_effort(client, &created);
                return Err(err).with_context(|| format!("failed to create seat {badge}"));
            }
        }
    }

    Ok(created)
}

fn animate(
    client: &mut MioClient,
    region: &Region,
    seats: &mut [DemoSeat],
    duration: Duration,
) -> Result<()> {
    let started = Instant::now();
    let bounds = trajectory_bounds(region);
    let mut tick_index: u32 = 0;

    while started.elapsed() < duration {
        let tick_started = Instant::now();
        let elapsed_secs = started.elapsed().as_secs_f32();

        for seat in seats.iter_mut() {
            seat.frame_seq = seat.frame_seq.wrapping_add(1).max(1);
            let (px, py) = trajectory(seat.phase, seat.circular, elapsed_secs, &bounds);
            let mut ops = vec![InputOp::PointerMoveAbs {
                region_id: region.region_id,
                x: px,
                y: py,
            }];

            if tick_index.is_multiple_of(15) {
                ops.push(InputOp::OverlayAnnotate {
                    kind: AnnotationKind::HighlightRect,
                    x: px - 28.0,
                    y: py - 28.0,
                    w: 56.0,
                    h: 56.0,
                    ttl_ms: 600,
                    text: String::new(),
                });
            }
            if tick_index.is_multiple_of(30) {
                ops.push(InputOp::OverlayAnnotate {
                    kind: AnnotationKind::PulseClick,
                    x: px,
                    y: py,
                    w: 32.0,
                    h: 32.0,
                    ttl_ms: 350,
                    text: String::new(),
                });
            }

            let seat_id = seat.seat_id;
            let frame = InputFrame {
                seat_id,
                frame_seq: seat.frame_seq,
                ops,
            };
            frame
                .validate()
                .context("demo overlay frame failed validation")?;

            match client.submit_frame(frame) {
                Ok(ack) if ack.status == 0 => {}
                Ok(ack) => {
                    bail!(
                        "seat {} frame {} rejected with status {}",
                        ack.seat_id,
                        ack.frame_seq,
                        ack.status
                    );
                }
                Err(ClientError::DaemonError(ErrorCode::SeatYielded, _)) => {
                    // Human moved the physical mouse/keyboard: pause until auto-resume.
                }
                Err(err) => {
                    return Err(err)
                        .with_context(|| format!("submit_frame failed for seat {seat_id}"));
                }
            }
        }

        drain_events(client)?;
        tick_index = tick_index.wrapping_add(1);

        let tick_elapsed = tick_started.elapsed();
        if tick_elapsed < TICK {
            std::thread::sleep(TICK - tick_elapsed);
        }
    }

    drain_events(client)?;
    Ok(())
}
