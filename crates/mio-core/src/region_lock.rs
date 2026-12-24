//! Per-window sub-region locks for multi-agent swarm coordination.

use std::collections::HashMap;

use mio_proto::Rect;

/// One seat's reserved sub-rectangle inside a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionLockEntry {
    /// Assigned lock handle (never zero).
    pub lock_id: u32,
    /// Seat owning the reservation.
    pub seat_id: u32,
    /// Reserved sub-rectangle.
    pub rect: Rect,
}

/// Returns whether two rectangles overlap in positive area.
///
/// Uses 64-bit arithmetic so extreme coordinates cannot overflow.
#[must_use]
pub fn rects_overlap(a: &Rect, b: &Rect) -> bool {
    let ax1 = i64::from(a.x);
    let ay1 = i64::from(a.y);
    let ax2 = ax1 + i64::from(a.width);
    let ay2 = ay1 + i64::from(a.height);
    let bx1 = i64::from(b.x);
    let by1 = i64::from(b.y);
    let bx2 = bx1 + i64::from(b.width);
    let by2 = by1 + i64::from(b.height);
    ax1 < bx2 && bx1 < ax2 && ay1 < by2 && by1 < ay2
}

fn rect_contains(rect: &Rect, x: i32, y: i32) -> bool {
    let px = i64::from(x);
    let py = i64::from(y);
    let left = i64::from(rect.x);
    let top = i64::from(rect.y);
    px >= left
        && px < left + i64::from(rect.width)
        && py >= top
        && py < top + i64::from(rect.height)
}

/// Tracks non-overlapping sub-window region locks held by seats.
#[derive(Debug)]
pub struct RegionLockManager {
    windows: HashMap<u64, Vec<RegionLockEntry>>,
    next_lock_id: u32,
}

impl Default for RegionLockManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RegionLockManager {
    /// Creates an empty region lock manager.
    #[must_use]
    pub fn new() -> Self {
        Self {
            windows: HashMap::new(),
            next_lock_id: 1,
        }
    }

    fn allocate_lock_id(&mut self) -> u32 {
        let id = self.next_lock_id;
        self.next_lock_id = self.next_lock_id.wrapping_add(1).max(1);
        id
    }

    /// Reserves `rect` on `window_id` for `seat_id`.
    ///
    /// An empty rectangle releases any existing lock held by `seat_id` on the
    /// window and returns `Ok(0)`. Returns `Err(holder_seat_id)` when the
    /// rectangle overlaps another seat's reservation.
    pub fn acquire(&mut self, seat_id: u32, window_id: u64, rect: Rect) -> Result<u32, u32> {
        if rect.width == 0 || rect.height == 0 {
            self.remove_seat_from_window(seat_id, window_id);
            return Ok(0);
        }
        if let Some(entries) = self.windows.get(&window_id) {
            for entry in entries {
                if entry.seat_id != seat_id && rects_overlap(&entry.rect, &rect) {
                    return Err(entry.seat_id);
                }
            }
        }
        let lock_id = self.allocate_lock_id();
        let entries = self.windows.entry(window_id).or_default();
        entries.retain(|entry| entry.seat_id != seat_id);
        entries.push(RegionLockEntry {
            lock_id,
            seat_id,
            rect,
        });
        Ok(lock_id)
    }

    /// Checks whether `seat_id` may act at `(x, y)` inside `window_id`.
    pub fn check_point_access(
        &self,
        seat_id: u32,
        window_id: u64,
        x: i32,
        y: i32,
    ) -> Result<(), u32> {
        let Some(entries) = self.windows.get(&window_id) else {
            return Ok(());
        };
        for entry in entries {
            if entry.seat_id != seat_id && rect_contains(&entry.rect, x, y) {
                return Err(entry.seat_id);
            }
        }
        Ok(())
    }

    /// Releases every region lock held by `seat_id`.
    pub fn release_seat(&mut self, seat_id: u32) {
        self.windows.retain(|_, entries| {
            entries.retain(|entry| entry.seat_id != seat_id);
            !entries.is_empty()
        });
    }

    /// Releases any region lock held by `seat_id` on `window_id`.
    pub fn release_seat_window(&mut self, seat_id: u32, window_id: u64) {
        self.remove_seat_from_window(seat_id, window_id);
    }

    fn remove_seat_from_window(&mut self, seat_id: u32, window_id: u64) {
        let is_empty = match self.windows.get_mut(&window_id) {
            Some(entries) => {
                entries.retain(|entry| entry.seat_id != seat_id);
                entries.is_empty()
            }
            None => false,
        };
        if is_empty {
            self.windows.remove(&window_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn overlap_uses_safe_i64_arithmetic_and_rejects_touching_edges() {
        assert!(rects_overlap(&rect(0, 0, 10, 10), &rect(5, 5, 10, 10)));
        assert!(!rects_overlap(&rect(0, 0, 10, 10), &rect(10, 0, 10, 10)));
        assert!(!rects_overlap(&rect(0, 0, 10, 10), &rect(0, 10, 10, 10)));
        assert!(!rects_overlap(&rect(0, 0, 0, 10), &rect(0, 0, 10, 10)));
        let extreme = rect(i32::MAX - 1, i32::MIN, u32::MAX, u32::MAX);
        assert!(rects_overlap(&extreme, &extreme));
    }

    #[test]
    fn acquire_checks_conflicts_replaces_own_lock_and_releases_on_empty() {
        let mut manager = RegionLockManager::new();
        let left = rect(0, 0, 100, 100);
        let right = rect(100, 0, 100, 100);

        let lock_a = manager.acquire(1, 7, left).expect("seat 1 lock");
        let lock_b = manager.acquire(2, 7, right).expect("seat 2 lock");
        assert_eq!(lock_a, 1);
        assert_eq!(lock_b, 2);
        assert_eq!(manager.acquire(2, 7, rect(50, 0, 100, 100)), Err(1));

        let replacement = manager.acquire(1, 7, rect(0, 0, 50, 100)).expect("replace");
        assert!(replacement > lock_b);
        assert_eq!(manager.acquire(2, 7, rect(25, 0, 100, 100)), Err(1));

        assert_eq!(manager.acquire(2, 7, rect(0, 0, 0, 0)), Ok(0));
        assert!(manager.acquire(2, 7, rect(50, 0, 50, 100)).is_ok());

        manager.release_seat(1);
        assert!(manager.acquire(2, 7, rect(0, 0, 50, 100)).is_ok());
    }

    #[test]
    fn check_point_access_honors_owner_and_half_open_bounds() {
        let mut manager = RegionLockManager::new();
        manager.acquire(1, 9, rect(10, 20, 30, 40)).expect("lock");
        assert_eq!(manager.check_point_access(1, 9, 10, 20), Ok(()));
        assert_eq!(manager.check_point_access(2, 9, 10, 20), Err(1));
        assert_eq!(manager.check_point_access(2, 9, 39, 59), Err(1));
        assert_eq!(manager.check_point_access(2, 9, 40, 20), Ok(()));
        assert_eq!(manager.check_point_access(2, 9, 10, 60), Ok(()));
        assert_eq!(manager.check_point_access(2, 8, 10, 20), Ok(()));
    }
}
