//! Pure-safe USB HID Usage Page `0x07` to Windows virtual-key and CDP tables.

mod cdp;
mod printable;

use mio_proto::hid as h;

pub use cdp::hid_to_cdp_code;
pub(crate) use printable::hid_usage_to_char;

/// Windows virtual-key mapping for one USB HID usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinKeyMapping {
    /// Windows virtual-key code (`VK_*`).
    pub vk: u16,
    /// PS/2 Set 1 scan code.
    pub scan_code: u16,
    /// Whether the key carries the extended (`E0`) prefix.
    pub extended: bool,
}

const fn key(vk: u16, scan_code: u16, extended: bool) -> WinKeyMapping {
    WinKeyMapping {
        vk,
        scan_code,
        extended,
    }
}

const fn plain(vk: u16, scan_code: u16) -> Option<WinKeyMapping> {
    Some(key(vk, scan_code, false))
}

const fn ext(vk: u16, scan_code: u16) -> Option<WinKeyMapping> {
    Some(key(vk, scan_code, true))
}

/// Maps a USB HID Usage Page `0x07` code to a Windows virtual key and scan code.
#[must_use]
pub const fn hid_to_win_key(usage: u32) -> Option<WinKeyMapping> {
    match usage {
        h::HID_KEY_A => plain(0x41, 0x1E),
        h::HID_KEY_B => plain(0x42, 0x30),
        h::HID_KEY_C => plain(0x43, 0x2E),
        h::HID_KEY_D => plain(0x44, 0x20),
        h::HID_KEY_E => plain(0x45, 0x12),
        h::HID_KEY_F => plain(0x46, 0x21),
        h::HID_KEY_G => plain(0x47, 0x22),
        h::HID_KEY_H => plain(0x48, 0x23),
        h::HID_KEY_I => plain(0x49, 0x17),
        h::HID_KEY_J => plain(0x4A, 0x24),
        h::HID_KEY_K => plain(0x4B, 0x25),
        h::HID_KEY_L => plain(0x4C, 0x26),
        h::HID_KEY_M => plain(0x4D, 0x32),
        h::HID_KEY_N => plain(0x4E, 0x31),
        h::HID_KEY_O => plain(0x4F, 0x18),
        h::HID_KEY_P => plain(0x50, 0x19),
        h::HID_KEY_Q => plain(0x51, 0x10),
        h::HID_KEY_R => plain(0x52, 0x13),
        h::HID_KEY_S => plain(0x53, 0x1F),
        h::HID_KEY_T => plain(0x54, 0x14),
        h::HID_KEY_U => plain(0x55, 0x16),
        h::HID_KEY_V => plain(0x56, 0x2F),
        h::HID_KEY_W => plain(0x57, 0x11),
        h::HID_KEY_X => plain(0x58, 0x2D),
        h::HID_KEY_Y => plain(0x59, 0x15),
        h::HID_KEY_Z => plain(0x5A, 0x2C),
        h::HID_KEY_1 => plain(0x31, 0x02),
        h::HID_KEY_2 => plain(0x32, 0x03),
        h::HID_KEY_3 => plain(0x33, 0x04),
        h::HID_KEY_4 => plain(0x34, 0x05),
        h::HID_KEY_5 => plain(0x35, 0x06),
        h::HID_KEY_6 => plain(0x36, 0x07),
        h::HID_KEY_7 => plain(0x37, 0x08),
        h::HID_KEY_8 => plain(0x38, 0x09),
        h::HID_KEY_9 => plain(0x39, 0x0A),
        h::HID_KEY_0 => plain(0x30, 0x0B),
        h::HID_KEY_ENTER => plain(0x0D, 0x1C),
        h::HID_KEY_ESCAPE => plain(0x1B, 0x01),
        h::HID_KEY_BACKSPACE => plain(0x08, 0x0E),
        h::HID_KEY_TAB => plain(0x09, 0x0F),
        h::HID_KEY_SPACE => plain(0x20, 0x39),
        h::HID_KEY_MINUS => plain(0xBD, 0x0C),
        h::HID_KEY_EQUAL => plain(0xBB, 0x0D),
        h::HID_KEY_LEFT_BRACKET => plain(0xDB, 0x1A),
        h::HID_KEY_RIGHT_BRACKET => plain(0xDD, 0x1B),
        h::HID_KEY_BACKSLASH => plain(0xDC, 0x2B),
        h::HID_KEY_NON_US_HASH => plain(0xE2, 0x56),
        h::HID_KEY_SEMICOLON => plain(0xBA, 0x27),
        h::HID_KEY_APOSTROPHE => plain(0xDE, 0x28),
        h::HID_KEY_GRAVE_ACCENT => plain(0xC0, 0x29),
        h::HID_KEY_COMMA => plain(0xBC, 0x33),
        h::HID_KEY_PERIOD => plain(0xBE, 0x34),
        h::HID_KEY_SLASH => plain(0xBF, 0x35),
        h::HID_KEY_CAPS_LOCK => plain(0x14, 0x3A),
        h::HID_KEY_F1 => plain(0x70, 0x3B),
        h::HID_KEY_F2 => plain(0x71, 0x3C),
        h::HID_KEY_F3 => plain(0x72, 0x3D),
        h::HID_KEY_F4 => plain(0x73, 0x3E),
        h::HID_KEY_F5 => plain(0x74, 0x3F),
        h::HID_KEY_F6 => plain(0x75, 0x40),
        h::HID_KEY_F7 => plain(0x76, 0x41),
        h::HID_KEY_F8 => plain(0x77, 0x42),
        h::HID_KEY_F9 => plain(0x78, 0x43),
        h::HID_KEY_F10 => plain(0x79, 0x44),
        h::HID_KEY_F11 => plain(0x7A, 0x57),
        h::HID_KEY_F12 => plain(0x7B, 0x58),
        h::HID_KEY_PRINT_SCREEN => ext(0x2C, 0x37),
        h::HID_KEY_SCROLL_LOCK => plain(0x91, 0x46),
        h::HID_KEY_PAUSE => plain(0x13, 0x45),
        h::HID_KEY_INSERT => ext(0x2D, 0x52),
        h::HID_KEY_HOME => ext(0x24, 0x47),
        h::HID_KEY_PAGE_UP => ext(0x21, 0x49),
        h::HID_KEY_DELETE => ext(0x2E, 0x53),
        h::HID_KEY_END => ext(0x23, 0x4F),
        h::HID_KEY_PAGE_DOWN => ext(0x22, 0x51),
        h::HID_KEY_ARROW_RIGHT => ext(0x27, 0x4D),
        h::HID_KEY_ARROW_LEFT => ext(0x25, 0x4B),
        h::HID_KEY_ARROW_DOWN => ext(0x28, 0x50),
        h::HID_KEY_ARROW_UP => ext(0x26, 0x48),
        h::HID_KEY_NUM_LOCK => ext(0x90, 0x45),
        h::HID_KEY_KEYPAD_DIVIDE => ext(0x6F, 0x35),
        h::HID_KEY_KEYPAD_MULTIPLY => plain(0x6A, 0x37),
        h::HID_KEY_KEYPAD_SUBTRACT => plain(0x6D, 0x4A),
        h::HID_KEY_KEYPAD_ADD => plain(0x6B, 0x4E),
        h::HID_KEY_KEYPAD_ENTER => ext(0x0D, 0x1C),
        h::HID_KEY_KEYPAD_1 => plain(0x61, 0x4F),
        h::HID_KEY_KEYPAD_2 => plain(0x62, 0x50),
        h::HID_KEY_KEYPAD_3 => plain(0x63, 0x51),
        h::HID_KEY_KEYPAD_4 => plain(0x64, 0x4B),
        h::HID_KEY_KEYPAD_5 => plain(0x65, 0x4C),
        h::HID_KEY_KEYPAD_6 => plain(0x66, 0x4D),
        h::HID_KEY_KEYPAD_7 => plain(0x67, 0x47),
        h::HID_KEY_KEYPAD_8 => plain(0x68, 0x48),
        h::HID_KEY_KEYPAD_9 => plain(0x69, 0x49),
        h::HID_KEY_KEYPAD_0 => plain(0x60, 0x52),
        h::HID_KEY_KEYPAD_DECIMAL => plain(0x6E, 0x53),
        h::HID_KEY_LCTRL => plain(0xA2, 0x1D),
        h::HID_KEY_LSHIFT => plain(0xA0, 0x2A),
        h::HID_KEY_LALT => plain(0xA4, 0x38),
        h::HID_KEY_LGUI => ext(0x5B, 0x5B),
        h::HID_KEY_RCTRL => ext(0xA3, 0x1D),
        h::HID_KEY_RSHIFT => plain(0xA1, 0x36),
        h::HID_KEY_RALT => ext(0xA5, 0x38),
        h::HID_KEY_RGUI => ext(0x5C, 0x5C),
        _ => None,
    }
}
