//! Multi-seat pointer-frame latency benchmark.

use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use anyhow::{bail, Result};

use crate::commands::bench_worker::{run_bench_worker, BenchWorkerConfig};
use crate::commands::stats::compute_percentiles;
use crate::commands::{connect, resolve_shared_region};

/// Runs `seats` concurrent clients submitting `frames_per_seat` pointer frames each.
pub(crate) fn run_bench(
    endpoint: &str,
    client_name: &str,
    auth_token: &str,
    seats: u32,
    frames_per_seat: u32,
) -> Result<()> {
    if seats == 0 {
        bail!("seats must be at least 1");
    }

    let discovery_name = format!("{client_name}-bench-discover");
    let mut discovery = connect(endpoint, &discovery_name, auth_token)?;
    let (workspace_id, region) = resolve_shared_region(&mut discovery)?;
    if let Err(err) = discovery.goodbye(0) {
        tracing::debug!(error = %err, "bench discovery Goodbye failed");
    }

    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let mut start_senders = Vec::with_capacity(seats as usize);
    let mut handles = Vec::with_capacity(seats as usize);

    for index in 0..seats {
        let (start_tx, start_rx) = mpsc::channel::<()>();
        start_senders.push(start_tx);
        let config = BenchWorkerConfig {
            endpoint: endpoint.to_owned(),
            client_name: format!("{client_name}-bench-{index}"),
            auth_token: auth_token.to_owned(),
            index,
            workspace_id,
            region_id: region.region_id,
            width: region.width.max(1) as f32,
            height: region.height.max(1) as f32,
            frames: frames_per_seat,
        };
        let worker_ready = ready_tx.clone();
        let handle = thread::spawn(move || run_bench_worker(config, worker_ready, start_rx));
        handles.push(handle);
    }
    drop(ready_tx);

    let mut setup_error = None;
    for _ in 0..seats {
        match ready_rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                if setup_error.is_none() {
                    setup_error = Some(message);
                }
            }
            Err(_) => {
                if setup_error.is_none() {
                    setup_error =
                        Some("bench worker exited before signalling readiness".to_owned());
                }
            }
        }
    }

    if let Some(message) = setup_error {
        drop(start_senders);
        for handle in handles {
            let _ = handle.join();
        }
        bail!("bench setup failed: {message}");
    }

    let started = Instant::now();
    for sender in start_senders {
        let _ = sender.send(());
    }

    let mut samples = Vec::new();
    let mut first_error = None;
    for (index, handle) in handles.into_iter().enumerate() {
        match handle.join() {
            Ok(Ok(worker_samples)) => samples.extend(worker_samples),
            Ok(Err(err)) => {
                if first_error.is_none() {
                    first_error = Some(err.context(format!("bench worker {index} failed")));
                }
            }
            Err(_) => {
                if first_error.is_none() {
                    first_error = Some(anyhow::anyhow!("bench worker {index} panicked"));
                }
            }
        }
    }
    let elapsed = started.elapsed();
    if let Some(err) = first_error {
        return Err(err);
    }

    let total_frames = samples.len();
    let elapsed_secs = elapsed.as_secs_f64();
    let throughput = if elapsed_secs > 0.0 {
        total_frames as f64 / elapsed_secs
    } else {
        0.0
    };
    let (p50, p95, p99) = compute_percentiles(&samples);

    println!(
        "Benchmark complete: {seats} seat(s) x {frames_per_seat} frames = {total_frames} frames \
         in {elapsed_secs:.3}s"
    );
    println!("Throughput: {throughput:.1} frames/sec");
    println!("Latency: p50={p50} us p95={p95} us p99={p99} us");
    Ok(())
}
