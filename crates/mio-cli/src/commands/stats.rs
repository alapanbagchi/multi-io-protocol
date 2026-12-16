//! Pure math and latency statistics helpers for CLI commands.

use mio_proto::Region;

#[derive(Debug, Clone, Copy)]
pub(crate) struct TrajectoryBounds {
    center_x: f32,
    center_y: f32,
    radius_x: f32,
    radius_y: f32,
}

pub(crate) fn trajectory_bounds(region: &Region) -> TrajectoryBounds {
    let width = if region.width == 0 {
        1920
    } else {
        region.width
    } as f32;
    let height = if region.height == 0 {
        1080
    } else {
        region.height
    } as f32;
    TrajectoryBounds {
        center_x: region.x as f32 + width / 2.0,
        center_y: region.y as f32 + height / 2.0,
        radius_x: (width * 0.30).max(20.0),
        radius_y: (height * 0.30).max(20.0),
    }
}

pub(crate) fn trajectory(
    phase: f32,
    circular: bool,
    elapsed_secs: f32,
    bounds: &TrajectoryBounds,
) -> (f32, f32) {
    let angle = elapsed_secs * 1.6 + phase;
    if circular {
        (
            bounds.center_x + bounds.radius_x * angle.cos(),
            bounds.center_y + bounds.radius_y * angle.sin(),
        )
    } else {
        (
            bounds.center_x + bounds.radius_x * angle.sin(),
            bounds.center_y + bounds.radius_y * 0.55 * (2.0 * angle).sin(),
        )
    }
}

/// Computes nearest-rank p50, p95, and p99 from latency samples without mutating the input.
pub(crate) fn compute_percentiles(samples: &[u32]) -> (u32, u32, u32) {
    if samples.is_empty() {
        return (0, 0, 0);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    (
        percentile(&sorted, 50),
        percentile(&sorted, 95),
        percentile(&sorted, 99),
    )
}

fn percentile(sorted: &[u32], percent: usize) -> u32 {
    let rank = (percent * sorted.len()).div_ceil(100);
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

#[cfg(test)]
mod tests {
    use super::compute_percentiles;

    #[test]
    fn empty_samples_return_zeros() {
        assert_eq!(compute_percentiles(&[]), (0, 0, 0));
    }

    #[test]
    fn single_sample_is_every_percentile() {
        assert_eq!(compute_percentiles(&[42]), (42, 42, 42));
    }

    #[test]
    fn unsorted_samples_are_sorted_without_mutation() {
        let samples = [30, 10, 40, 20];
        assert_eq!(compute_percentiles(&samples), (20, 40, 40));
        assert_eq!(samples, [30, 10, 40, 20]);
    }

    #[test]
    fn hundred_samples_use_nearest_rank() {
        let samples: Vec<u32> = (1..=100).collect();
        assert_eq!(compute_percentiles(&samples), (50, 95, 99));
    }

    #[test]
    fn duplicates_are_preserved() {
        let samples = [5, 1, 3, 3, 2];
        assert_eq!(compute_percentiles(&samples), (3, 5, 5));
    }
}
