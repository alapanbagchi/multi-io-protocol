//! Per-seat synthetic pointer coordinator.

use mio_core::BackendError;
use mio_proto::{MouseButton, TouchPhase};
use parking_lot::Mutex;
use windows::Win32::UI::Input::Pointer::{
    POINTER_FLAG_CANCELED, POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE,
    POINTER_FLAG_PRIMARY, POINTER_FLAG_UP, POINTER_FLAG_UPDATE,
};

use super::bound_buttons::BoundButtonMasks;
use super::pen::{pen_button_flags, pen_drag_flags};
use super::state::{
    button_mio_bit, first_button, send_pen_or_touch, send_touch, PointerContact, SyntheticState,
    HOVER_CONTACT_ID, POINTER_BUTTON_CONTACT_BASE, PRESSED_PRESSURE,
};

/// Per-seat synthetic touch pointer manager.
#[derive(Debug, Default)]
pub(crate) struct SyntheticPointerManager {
    state: Mutex<SyntheticState>,
    bound_buttons: BoundButtonMasks,
}

impl SyntheticPointerManager {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(SyntheticState::default()),
            bound_buttons: BoundButtonMasks::new(),
        }
    }

    pub(crate) fn bound_button_mask(&self, seat_id: u32) -> u32 {
        self.bound_buttons.mask(seat_id)
    }

    pub(crate) fn update_bound_button(&self, seat_id: u32, button: MouseButton, down: bool) -> u32 {
        self.bound_buttons.update(seat_id, button, down)
    }

    pub(crate) fn take_bound_button_mask(&self, seat_id: u32) -> u32 {
        self.bound_buttons.take(seat_id)
    }

    /// Releases all synthetic pointer resources owned by a destroyed seat.
    pub(crate) fn remove_seat(&self, seat_id: u32) {
        self.bound_buttons.remove_seat(seat_id);
        let mut state = self.state.lock();
        state.devices.remove(&seat_id);
        state.pen_devices.remove(&seat_id);
        state.active_buttons.remove(&seat_id);
        state
            .active_contacts
            .retain(|(seat, _), _| *seat != seat_id);
    }

    /// Injects one direct touch contact transition at a physical screen point.
    pub(crate) fn inject_touch(
        &self,
        seat_id: u32,
        contact_id: u16,
        phase: TouchPhase,
        px: i32,
        py: i32,
        pressure: u16,
    ) -> Result<(), BackendError> {
        let mut flags = POINTER_FLAG_INRANGE.0;
        let primary = contact_id == 0;
        match phase {
            TouchPhase::Down => {
                flags |= POINTER_FLAG_DOWN.0 | POINTER_FLAG_INCONTACT.0;
                if primary {
                    flags |= POINTER_FLAG_PRIMARY.0;
                }
            }
            TouchPhase::Move => {
                flags |= POINTER_FLAG_UPDATE.0 | POINTER_FLAG_INCONTACT.0;
                if primary {
                    flags |= POINTER_FLAG_PRIMARY.0;
                }
            }
            TouchPhase::Up => flags |= POINTER_FLAG_UP.0,
            TouchPhase::Cancel => flags |= POINTER_FLAG_CANCELED.0,
        }
        send_touch(
            &self.state,
            PointerContact {
                seat_id,
                contact_id,
                px,
                py,
                pressure,
            },
            flags,
        )
    }

    /// Injects a pointer hover/drag update without moving the physical cursor.
    pub(crate) fn pointer_move(&self, seat_id: u32, px: i32, py: i32) -> Result<(), BackendError> {
        let active = self
            .state
            .lock()
            .active_buttons
            .get(&seat_id)
            .copied()
            .unwrap_or(0);
        let Some(button) = first_button(active) else {
            let flags = POINTER_FLAG_UPDATE.0 | POINTER_FLAG_INRANGE.0;
            return send_pen_or_touch(
                &self.state,
                PointerContact {
                    seat_id,
                    contact_id: HOVER_CONTACT_ID,
                    px,
                    py,
                    pressure: 0,
                },
                flags,
                flags,
            );
        };
        let contact_id = POINTER_BUTTON_CONTACT_BASE + button.as_u16();
        let touch_flags = POINTER_FLAG_UPDATE.0
            | POINTER_FLAG_INRANGE.0
            | POINTER_FLAG_INCONTACT.0
            | POINTER_FLAG_PRIMARY.0;
        send_pen_or_touch(
            &self.state,
            PointerContact {
                seat_id,
                contact_id,
                px,
                py,
                pressure: PRESSED_PRESSURE,
            },
            pen_drag_flags(active),
            touch_flags,
        )
    }

    /// Presses or releases a synthetic pointer button at a physical point.
    pub(crate) fn pointer_button(
        &self,
        seat_id: u32,
        button: MouseButton,
        down: bool,
        px: i32,
        py: i32,
    ) -> Result<(), BackendError> {
        self.update_synthetic_button(seat_id, button, down);
        let contact_id = POINTER_BUTTON_CONTACT_BASE + button.as_u16();
        let touch_flags = if down {
            POINTER_FLAG_DOWN.0
                | POINTER_FLAG_INRANGE.0
                | POINTER_FLAG_INCONTACT.0
                | POINTER_FLAG_PRIMARY.0
        } else {
            POINTER_FLAG_UP.0 | POINTER_FLAG_INRANGE.0
        };
        let pen_flags = pen_button_flags(button, down);
        send_pen_or_touch(
            &self.state,
            PointerContact {
                seat_id,
                contact_id,
                px,
                py,
                pressure: if down { PRESSED_PRESSURE } else { 0 },
            },
            pen_flags,
            touch_flags,
        )
    }

    /// Releases a synthetic button using its last pressed position, if tracked.
    pub(crate) fn release_button(
        &self,
        seat_id: u32,
        button: MouseButton,
    ) -> Result<(), BackendError> {
        self.bound_buttons.clear_button(seat_id, button);
        self.update_synthetic_button(seat_id, button, false);
        let contact_id = POINTER_BUTTON_CONTACT_BASE + button.as_u16();
        let position = self
            .state
            .lock()
            .active_contacts
            .get(&(seat_id, contact_id))
            .copied();
        if let Some((px, py)) = position {
            send_pen_or_touch(
                &self.state,
                PointerContact {
                    seat_id,
                    contact_id,
                    px,
                    py,
                    pressure: 0,
                },
                pen_button_flags(button, false),
                POINTER_FLAG_UP.0 | POINTER_FLAG_INRANGE.0,
            )?;
        }
        Ok(())
    }

    fn update_synthetic_button(&self, seat_id: u32, button: MouseButton, down: bool) {
        let bit = button_mio_bit(button);
        let mut state = self.state.lock();
        let current = state.active_buttons.get(&seat_id).copied().unwrap_or(0);
        let next = if down { current | bit } else { current & !bit };
        if next == 0 {
            state.active_buttons.remove(&seat_id);
        } else {
            state.active_buttons.insert(seat_id, next);
        }
    }
}
