//! Nanosecond percentile statistics and JSON reporting for `nanobench`.

use std::time::Instant;

use serde::Serialize;

/// Summary statistics for one benchmark stage in nanoseconds.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct BenchRow {
    pub stage: String,
    pub category: String,
    pub iterations: usize,
    pub min_ns: u64,
    pub p50_ns: u64,
    pub p95_ns: u64,
    pub p99_ns: u64,
    pub max_ns: u64,
    pub mean_ns: u64,
    pub ops_per_sec: f64,
}

/// Runs `warmup` unmeasured iterations followed by `iters` timed iterations.
pub(crate) fn measure_ns(
    stage: &str,
    category: &str,
    warmup: usize,
    iters: usize,
    mut op: impl FnMut(),
) -> BenchRow {
    for _ in 0..warmup {
        op();
    }
    let mut samples = Vec::with_capacity(iters);
    let total_start = Instant::now();
    for _ in 0..iters {
        let t0 = Instant::now();
        op();
        let ns = u64::try_from(t0.elapsed().as_nanos()).unwrap_or(u64::MAX);
        samples.push(ns);
    }
    let total_secs = total_start.elapsed().as_secs_f64();
    summarize(stage, category, samples, total_secs)
}

/// Summarizes pre-collected nanosecond samples into percentiles.
pub(crate) fn summarize(
    stage: &str,
    category: &str,
    mut samples: Vec<u64>,
    total_secs: f64,
) -> BenchRow {
    samples.sort_unstable();
    let n = samples.len().max(1);
    let sum: u128 = samples.iter().map(|v| u128::from(*v)).sum();
    let mean_ns = u64::try_from(sum / n as u128).unwrap_or(u64::MAX);
    let pct = |p: f64| -> u64 {
        if samples.is_empty() {
            return 0;
        }
        let idx = ((p / 100.0) * (samples.len() - 1) as f64).round() as usize;
        samples[idx.min(samples.len() - 1)]
    };
    let ops_per_sec = if total_secs > 0.0 {
        samples.len() as f64 / total_secs
    } else {
        0.0
    };
    BenchRow {
        stage: stage.to_owned(),
        category: category.to_owned(),
        iterations: samples.len(),
        min_ns: samples.first().copied().unwrap_or(0),
        p50_ns: pct(50.0),
        p95_ns: pct(95.0),
        p99_ns: pct(99.0),
        max_ns: samples.last().copied().unwrap_or(0),
        mean_ns,
        ops_per_sec,
    }
}

/// Prints a formatted nanosecond table to stdout.
pub(crate) fn print_table(rows: &[BenchRow]) {
    println!(
        "{:<34} {:>9} {:>10} {:>10} {:>10} {:>10} {:>11}",
        "Stage", "min (ns)", "p50 (ns)", "p95 (ns)", "p99 (ns)", "mean (ns)", "ops/sec"
    );
    println!("{}", "-".repeat(100));
    for r in rows {
        println!(
            "{:<34} {:>9} {:>10} {:>10} {:>10} {:>10} {:>11.0}",
            r.stage, r.min_ns, r.p50_ns, r.p95_ns, r.p99_ns, r.mean_ns, r.ops_per_sec
        );
    }
}
