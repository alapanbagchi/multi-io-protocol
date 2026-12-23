//! USB HID Usage Page `0x07` (Keyboard/Keypad) keycode constants.

mod keypad;
mod keys;
mod letters;

pub use keypad::*;
pub use keys::*;
pub use letters::*;

// Modifier keys (0xE0-0xE7)
/// Left Control modifier key usage.
pub const HID_KEY_LCTRL: u32 = 0xE0;
/// Left Shift modifier key usage.
pub const HID_KEY_LSHIFT: u32 = 0xE1;
/// Left Alt modifier key usage.
pub const HID_KEY_LALT: u32 = 0xE2;
/// Left GUI/Super modifier key usage.
pub const HID_KEY_LGUI: u32 = 0xE3;
/// Right Control modifier key usage.
pub const HID_KEY_RCTRL: u32 = 0xE4;
/// Right Shift modifier key usage.
pub const HID_KEY_RSHIFT: u32 = 0xE5;
/// Right Alt modifier key usage.
pub const HID_KEY_RALT: u32 = 0xE6;
/// Right GUI/Super modifier key usage.
pub const HID_KEY_RGUI: u32 = 0xE7;

// Modifier bitmask values (USB HID boot-keyboard layout).
/// Left Control modifier bit.
pub const HID_MOD_LCTRL: u16 = 1 << 0;
/// Left Shift modifier bit.
pub const HID_MOD_LSHIFT: u16 = 1 << 1;
/// Left Alt modifier bit.
pub const HID_MOD_LALT: u16 = 1 << 2;
/// Left GUI/Super modifier bit.
pub const HID_MOD_LGUI: u16 = 1 << 3;
/// Right Control modifier bit.
pub const HID_MOD_RCTRL: u16 = 1 << 4;
/// Right Shift modifier bit.
pub const HID_MOD_RSHIFT: u16 = 1 << 5;
/// Right Alt modifier bit.
pub const HID_MOD_RALT: u16 = 1 << 6;
/// Right GUI/Super modifier bit.
pub const HID_MOD_RGUI: u16 = 1 << 7;

/// Returns the modifier bit corresponding to a HID modifier usage code,
/// or `0` if `usage` is not a modifier key.
#[must_use]
pub const fn modifier_bit_for_hid(usage: u32) -> u16 {
    match usage {
        HID_KEY_LCTRL => HID_MOD_LCTRL,
        HID_KEY_LSHIFT => HID_MOD_LSHIFT,
        HID_KEY_LALT => HID_MOD_LALT,
        HID_KEY_LGUI => HID_MOD_LGUI,
        HID_KEY_RCTRL => HID_MOD_RCTRL,
        HID_KEY_RSHIFT => HID_MOD_RSHIFT,
        HID_KEY_RALT => HID_MOD_RALT,
        HID_KEY_RGUI => HID_MOD_RGUI,
        _ => 0,
    }
}
