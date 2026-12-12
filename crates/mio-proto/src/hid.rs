//! USB HID Usage Page `0x07` (Keyboard/Keypad) keycode constants.

// Letters (0x04-0x1D)
pub const HID_KEY_A: u32 = 0x04;
pub const HID_KEY_B: u32 = 0x05;
pub const HID_KEY_C: u32 = 0x06;
pub const HID_KEY_D: u32 = 0x07;
pub const HID_KEY_E: u32 = 0x08;
pub const HID_KEY_F: u32 = 0x09;
pub const HID_KEY_G: u32 = 0x0A;
pub const HID_KEY_H: u32 = 0x0B;
pub const HID_KEY_I: u32 = 0x0C;
pub const HID_KEY_J: u32 = 0x0D;
pub const HID_KEY_K: u32 = 0x0E;
pub const HID_KEY_L: u32 = 0x0F;
pub const HID_KEY_M: u32 = 0x10;
pub const HID_KEY_N: u32 = 0x11;
pub const HID_KEY_O: u32 = 0x12;
pub const HID_KEY_P: u32 = 0x13;
pub const HID_KEY_Q: u32 = 0x14;
pub const HID_KEY_R: u32 = 0x15;
pub const HID_KEY_S: u32 = 0x16;
pub const HID_KEY_T: u32 = 0x17;
pub const HID_KEY_U: u32 = 0x18;
pub const HID_KEY_V: u32 = 0x19;
pub const HID_KEY_W: u32 = 0x1A;
pub const HID_KEY_X: u32 = 0x1B;
pub const HID_KEY_Y: u32 = 0x1C;
pub const HID_KEY_Z: u32 = 0x1D;

// Digits (0x1E-0x27)
pub const HID_KEY_1: u32 = 0x1E;
pub const HID_KEY_2: u32 = 0x1F;
pub const HID_KEY_3: u32 = 0x20;
pub const HID_KEY_4: u32 = 0x21;
pub const HID_KEY_5: u32 = 0x22;
pub const HID_KEY_6: u32 = 0x23;
pub const HID_KEY_7: u32 = 0x24;
pub const HID_KEY_8: u32 = 0x25;
pub const HID_KEY_9: u32 = 0x26;
pub const HID_KEY_0: u32 = 0x27;

// Editing and whitespace keys
pub const HID_KEY_ENTER: u32 = 0x28;
pub const HID_KEY_ESCAPE: u32 = 0x29;
pub const HID_KEY_BACKSPACE: u32 = 0x2A;
pub const HID_KEY_TAB: u32 = 0x2B;
pub const HID_KEY_SPACE: u32 = 0x2C;

// Punctuation and symbol keys
pub const HID_KEY_MINUS: u32 = 0x2D;
pub const HID_KEY_EQUAL: u32 = 0x2E;
pub const HID_KEY_LEFT_BRACKET: u32 = 0x2F;
pub const HID_KEY_RIGHT_BRACKET: u32 = 0x30;
pub const HID_KEY_BACKSLASH: u32 = 0x31;
pub const HID_KEY_NON_US_HASH: u32 = 0x32;
pub const HID_KEY_SEMICOLON: u32 = 0x33;
pub const HID_KEY_APOSTROPHE: u32 = 0x34;
pub const HID_KEY_GRAVE_ACCENT: u32 = 0x35;
pub const HID_KEY_COMMA: u32 = 0x36;
pub const HID_KEY_PERIOD: u32 = 0x37;
pub const HID_KEY_SLASH: u32 = 0x38;
pub const HID_KEY_CAPS_LOCK: u32 = 0x39;

// Function keys
pub const HID_KEY_F1: u32 = 0x3A;
pub const HID_KEY_F2: u32 = 0x3B;
pub const HID_KEY_F3: u32 = 0x3C;
pub const HID_KEY_F4: u32 = 0x3D;
pub const HID_KEY_F5: u32 = 0x3E;
pub const HID_KEY_F6: u32 = 0x3F;
pub const HID_KEY_F7: u32 = 0x40;
pub const HID_KEY_F8: u32 = 0x41;
pub const HID_KEY_F9: u32 = 0x42;
pub const HID_KEY_F10: u32 = 0x43;
pub const HID_KEY_F11: u32 = 0x44;
pub const HID_KEY_F12: u32 = 0x45;

// Navigation and system keys
pub const HID_KEY_PRINT_SCREEN: u32 = 0x46;
pub const HID_KEY_SCROLL_LOCK: u32 = 0x47;
pub const HID_KEY_PAUSE: u32 = 0x48;
pub const HID_KEY_INSERT: u32 = 0x49;
pub const HID_KEY_HOME: u32 = 0x4A;
pub const HID_KEY_PAGE_UP: u32 = 0x4B;
pub const HID_KEY_DELETE: u32 = 0x4C;
pub const HID_KEY_END: u32 = 0x4D;
pub const HID_KEY_PAGE_DOWN: u32 = 0x4E;

// Arrow keys
pub const HID_KEY_ARROW_RIGHT: u32 = 0x4F;
pub const HID_KEY_ARROW_LEFT: u32 = 0x50;
pub const HID_KEY_ARROW_DOWN: u32 = 0x51;
pub const HID_KEY_ARROW_UP: u32 = 0x52;

// Numeric keypad
pub const HID_KEY_NUM_LOCK: u32 = 0x53;
pub const HID_KEY_KEYPAD_DIVIDE: u32 = 0x54;
pub const HID_KEY_KEYPAD_MULTIPLY: u32 = 0x55;
pub const HID_KEY_KEYPAD_SUBTRACT: u32 = 0x56;
pub const HID_KEY_KEYPAD_ADD: u32 = 0x57;
pub const HID_KEY_KEYPAD_ENTER: u32 = 0x58;
pub const HID_KEY_KEYPAD_1: u32 = 0x59;
pub const HID_KEY_KEYPAD_2: u32 = 0x5A;
pub const HID_KEY_KEYPAD_3: u32 = 0x5B;
pub const HID_KEY_KEYPAD_4: u32 = 0x5C;
pub const HID_KEY_KEYPAD_5: u32 = 0x5D;
pub const HID_KEY_KEYPAD_6: u32 = 0x5E;
pub const HID_KEY_KEYPAD_7: u32 = 0x5F;
pub const HID_KEY_KEYPAD_8: u32 = 0x60;
pub const HID_KEY_KEYPAD_9: u32 = 0x61;
pub const HID_KEY_KEYPAD_0: u32 = 0x62;
pub const HID_KEY_KEYPAD_DECIMAL: u32 = 0x63;

// Modifier keys (0xE0-0xE7)
pub const HID_KEY_LCTRL: u32 = 0xE0;
pub const HID_KEY_LSHIFT: u32 = 0xE1;
pub const HID_KEY_LALT: u32 = 0xE2;
pub const HID_KEY_LGUI: u32 = 0xE3;
pub const HID_KEY_RCTRL: u32 = 0xE4;
pub const HID_KEY_RSHIFT: u32 = 0xE5;
pub const HID_KEY_RALT: u32 = 0xE6;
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
