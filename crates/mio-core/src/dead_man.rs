//! Dead-man release tracker: mirrors every held key, modifier, button, and touch.

use std::collections::{HashMap, HashSet};

use mio_proto::{InputOp, KeyState, MouseButton, TouchPhase};

/// Tracks active input state for a seat so it can be deterministically released.
#[derive(Debug, Clone, Default)]
pub struct DeadManTracker {
    pressed_keys: HashSet<u32>,
    modifiers: u16,
    mouse_buttons: u32,
    touches: HashMap<u16, (u32, f32, f32)>,
}

impl DeadManTracker {
    /// Creates an empty tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one operation into the held-input state.
    pub fn record_op(&mut self, op: &InputOp) {
        match op {
            InputOp::PointerButton { button, state } => {
                let mask = button_mask(*button);
                match state {
                    KeyState::Down | KeyState::Repeat => self.mouse_buttons |= mask,
                    KeyState::Up => self.mouse_buttons &= !mask,
                }
            }
            InputOp::TouchContact {
                contact_id,
                phase,
                region_id,
                x,
                y,
                ..
            } => match phase {
                TouchPhase::Down | TouchPhase::Move => {
                    self.touches.insert(*contact_id, (*region_id, *x, *y));
                }
                TouchPhase::Up | TouchPhase::Cancel => {
                    self.touches.remove(contact_id);
                }
            },
            InputOp::KeyEvent {
                usage,
                state,
                modifiers,
            } => {
                if *state != KeyState::Up {
                    self.pressed_keys.insert(*usage);
                    self.modifiers = *modifiers;
                } else {
                    self.pressed_keys.remove(usage);
                    if self.pressed_keys.is_empty() {
                        self.modifiers = 0;
                    } else {
                        self.modifiers = *modifiers;
                    }
                }
            }
            _ => {}
        }
    }

    /// Drains deterministically ordered release operations and clears state.
    #[must_use]
    pub fn drain_release_ops(&mut self) -> Vec<InputOp> {
        let mut ops = Vec::new();

        let mut contact_ids: Vec<u16> = self.touches.keys().copied().collect();
        contact_ids.sort_unstable();
        for contact_id in contact_ids {
            if let Some((region_id, x, y)) = self.touches.remove(&contact_id) {
                ops.push(InputOp::TouchContact {
                    contact_id,
                    phase: TouchPhase::Cancel,
                    region_id,
                    x,
                    y,
                    pressure: 0,
                });
            }
        }

        for button in [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::X1,
            MouseButton::X2,
        ] {
            let mask = button_mask(button);
            if self.mouse_buttons & mask != 0 {
                ops.push(InputOp::PointerButton {
                    button,
                    state: KeyState::Up,
                });
            }
        }
        self.mouse_buttons = 0;

        let mut keys: Vec<u32> = self.pressed_keys.drain().collect();
        keys.sort_unstable();
        for usage in keys {
            ops.push(InputOp::KeyEvent {
                usage,
                state: KeyState::Up,
                modifiers: 0,
            });
        }
        self.modifiers = 0;
        self.touches.clear();

        ops
    }

    /// Returns whether any key, modifier, button, or touch contact is held.
    #[must_use]
    pub fn has_held_inputs(&self) -> bool {
        !self.pressed_keys.is_empty()
            || self.modifiers != 0
            || self.mouse_buttons != 0
            || !self.touches.is_empty()
    }

    /// Returns the currently active modifier mask.
    #[must_use]
    pub const fn active_modifiers(&self) -> u16 {
        self.modifiers
    }

    /// Returns the currently pressed mouse button bitmask.
    #[must_use]
    pub const fn active_buttons(&self) -> u32 {
        self.mouse_buttons
    }
}

fn button_mask(button: MouseButton) -> u32 {
    1u32 << (button.as_u16() - 1)
}
