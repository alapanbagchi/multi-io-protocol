//! USB HID Usage Page `0x07` to US-layout printable character mapping.

use mio_proto::hid as h;

/// Maps a printable HID usage to its US-layout character, honoring Shift.
#[must_use]
pub(crate) fn hid_usage_to_char(usage: u32, shift: bool) -> Option<u16> {
    let letter = match usage {
        h::HID_KEY_A => Some('a'),
        h::HID_KEY_B => Some('b'),
        h::HID_KEY_C => Some('c'),
        h::HID_KEY_D => Some('d'),
        h::HID_KEY_E => Some('e'),
        h::HID_KEY_F => Some('f'),
        h::HID_KEY_G => Some('g'),
        h::HID_KEY_H => Some('h'),
        h::HID_KEY_I => Some('i'),
        h::HID_KEY_J => Some('j'),
        h::HID_KEY_K => Some('k'),
        h::HID_KEY_L => Some('l'),
        h::HID_KEY_M => Some('m'),
        h::HID_KEY_N => Some('n'),
        h::HID_KEY_O => Some('o'),
        h::HID_KEY_P => Some('p'),
        h::HID_KEY_Q => Some('q'),
        h::HID_KEY_R => Some('r'),
        h::HID_KEY_S => Some('s'),
        h::HID_KEY_T => Some('t'),
        h::HID_KEY_U => Some('u'),
        h::HID_KEY_V => Some('v'),
        h::HID_KEY_W => Some('w'),
        h::HID_KEY_X => Some('x'),
        h::HID_KEY_Y => Some('y'),
        h::HID_KEY_Z => Some('z'),
        _ => None,
    };
    if let Some(ch) = letter {
        let code = ch as u32;
        return Some(if shift { code - 32 } else { code } as u16);
    }
    let pair = match usage {
        h::HID_KEY_1 => ('1', '!'),
        h::HID_KEY_2 => ('2', '@'),
        h::HID_KEY_3 => ('3', '#'),
        h::HID_KEY_4 => ('4', '$'),
        h::HID_KEY_5 => ('5', '%'),
        h::HID_KEY_6 => ('6', '^'),
        h::HID_KEY_7 => ('7', '&'),
        h::HID_KEY_8 => ('8', '*'),
        h::HID_KEY_9 => ('9', '('),
        h::HID_KEY_0 => ('0', ')'),
        h::HID_KEY_SPACE => (' ', ' '),
        h::HID_KEY_MINUS => ('-', '_'),
        h::HID_KEY_EQUAL => ('=', '+'),
        h::HID_KEY_LEFT_BRACKET => ('[', '{'),
        h::HID_KEY_RIGHT_BRACKET => (']', '}'),
        h::HID_KEY_BACKSLASH | h::HID_KEY_NON_US_HASH => ('\\', '|'),
        h::HID_KEY_SEMICOLON => (';', ':'),
        h::HID_KEY_APOSTROPHE => ('\'', '"'),
        h::HID_KEY_GRAVE_ACCENT => ('`', '~'),
        h::HID_KEY_COMMA => (',', '<'),
        h::HID_KEY_PERIOD => ('.', '>'),
        h::HID_KEY_SLASH => ('/', '?'),
        h::HID_KEY_KEYPAD_MULTIPLY => ('*', '*'),
        h::HID_KEY_KEYPAD_ADD => ('+', '+'),
        h::HID_KEY_KEYPAD_SUBTRACT => ('-', '-'),
        h::HID_KEY_KEYPAD_DECIMAL => ('.', '.'),
        h::HID_KEY_KEYPAD_DIVIDE => ('/', '/'),
        h::HID_KEY_KEYPAD_0 => ('0', '0'),
        h::HID_KEY_KEYPAD_1 => ('1', '1'),
        h::HID_KEY_KEYPAD_2 => ('2', '2'),
        h::HID_KEY_KEYPAD_3 => ('3', '3'),
        h::HID_KEY_KEYPAD_4 => ('4', '4'),
        h::HID_KEY_KEYPAD_5 => ('5', '5'),
        h::HID_KEY_KEYPAD_6 => ('6', '6'),
        h::HID_KEY_KEYPAD_7 => ('7', '7'),
        h::HID_KEY_KEYPAD_8 => ('8', '8'),
        h::HID_KEY_KEYPAD_9 => ('9', '9'),
        _ => return None,
    };
    let ch = if shift { pair.1 } else { pair.0 };
    Some(ch as u16)
}
