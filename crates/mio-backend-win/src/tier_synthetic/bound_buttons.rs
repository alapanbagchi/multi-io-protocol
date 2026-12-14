//! Per-seat Win32 button masks for bound-window pointer delivery.

use std::collections::HashMap;

use mio_proto::MouseButton;
use parking_lot::Mutex;

use super::mouse_msg::update_button_mask;

/// Tracks active Win32 `MK_*` button masks for each seat.
#[derive(Debug, Default)]
pub(crate) struct BoundButtonMasks {
    masks: Mutex<HashMap<u32, u32>>,
}

impl BoundButtonMasks {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn mask(&self, seat_id: u32) -> u32 {
        self.masks.lock().get(&seat_id).copied().unwrap_or(0)
    }

    pub(crate) fn update(&self, seat_id: u32, button: MouseButton, down: bool) -> u32 {
        let mut masks = self.masks.lock();
        let current = masks.get(&seat_id).copied().unwrap_or(0);
        let next = update_button_mask(current, button, down);
        if next == 0 {
            masks.remove(&seat_id);
        } else {
            masks.insert(seat_id, next);
        }
        next
    }

    pub(crate) fn clear_button(&self, seat_id: u32, button: MouseButton) {
        let mut masks = self.masks.lock();
        let current = masks.get(&seat_id).copied().unwrap_or(0);
        let next = update_button_mask(current, button, false);
        if next == 0 {
            masks.remove(&seat_id);
        } else {
            masks.insert(seat_id, next);
        }
    }

    pub(crate) fn take(&self, seat_id: u32) -> u32 {
        self.masks.lock().remove(&seat_id).unwrap_or(0)
    }

    pub(crate) fn remove_seat(&self, seat_id: u32) {
        self.masks.lock().remove(&seat_id);
    }
}
