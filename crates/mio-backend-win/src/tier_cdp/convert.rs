//! CDP payload builders converting MIO input types to `mio-bridge-cdp` params.

use mio_bridge_cdp::{
    CdpMouseButton, DispatchKeyEventParams, DispatchMouseEventParams, KeyEventType, MouseEventType,
};
use mio_core::BackendError;
use mio_proto::hid::{
    HID_KEY_ENTER, HID_KEY_TAB, HID_MOD_LALT, HID_MOD_LCTRL, HID_MOD_LGUI, HID_MOD_LSHIFT,
    HID_MOD_RALT, HID_MOD_RCTRL, HID_MOD_RGUI, HID_MOD_RSHIFT,
};
use mio_proto::{KeyState, MouseButton, ScrollUnit, TouchPhase};

use crate::hid_map::{hid_to_cdp_code, hid_usage_to_char};

/// Builds a `mouseMoved` CDP payload.
pub(crate) fn mouse_moved(x: f64, y: f64) -> DispatchMouseEventParams {
    DispatchMouseEventParams::new(MouseEventType::MouseMoved, x, y)
}

/// Builds a `mousePressed`/`mouseReleased` CDP payload for a MIO mouse button.
pub(crate) fn mouse_button_event(
    button: MouseButton,
    down: bool,
    x: f64,
    y: f64,
) -> DispatchMouseEventParams {
    let event = if down {
        MouseEventType::MousePressed
    } else {
        MouseEventType::MouseReleased
    };
    let cdp_button = match button {
        MouseButton::Left => CdpMouseButton::Left,
        MouseButton::Right => CdpMouseButton::Right,
        MouseButton::Middle => CdpMouseButton::Middle,
        MouseButton::X1 => CdpMouseButton::Back,
        MouseButton::X2 => CdpMouseButton::Forward,
    };
    let mut params = DispatchMouseEventParams::new(event, x, y);
    params.button = Some(cdp_button);
    params.click_count = Some(1);
    params
}

/// Builds a `mouseWheel` CDP payload from MIO scroll deltas.
pub(crate) fn mouse_wheel_event(
    x: f64,
    y: f64,
    dx: f32,
    dy: f32,
    unit: ScrollUnit,
) -> DispatchMouseEventParams {
    let scale = match unit {
        ScrollUnit::Lines => 120.0,
        ScrollUnit::Pixels => 1.0,
    };
    let mut params = DispatchMouseEventParams::new(MouseEventType::MouseWheel, x, y);
    params.delta_x = Some(f64::from(dx) * scale);
    params.delta_y = Some(f64::from(dy) * scale);
    params
}

/// Builds a CDP mouse payload for a direct touch contact phase.
pub(crate) fn touch_event(phase: TouchPhase, x: f64, y: f64) -> DispatchMouseEventParams {
    let event = match phase {
        TouchPhase::Down => MouseEventType::MousePressed,
        TouchPhase::Move => MouseEventType::MouseMoved,
        TouchPhase::Up | TouchPhase::Cancel => MouseEventType::MouseReleased,
    };
    let mut params = DispatchMouseEventParams::new(event, x, y);
    if !matches!(phase, TouchPhase::Move) {
        params.button = Some(CdpMouseButton::Left);
        params.click_count = Some(1);
    }
    params
}

/// Builds a CDP key payload from a USB HID usage and modifier mask.
pub(crate) fn key_event_params(
    usage: u32,
    state: KeyState,
    modifiers: u16,
) -> Result<DispatchKeyEventParams, BackendError> {
    let (key, code, vk) = hid_to_cdp_code(usage)
        .ok_or_else(|| BackendError::Unsupported(format!("unmapped HID usage {usage:#x}")))?;
    let event = if matches!(state, KeyState::Up) {
        KeyEventType::KeyUp
    } else {
        KeyEventType::KeyDown
    };
    let mut params = DispatchKeyEventParams::new(event);
    params.modifiers = Some(cdp_modifiers(modifiers));
    let shift = modifiers & (HID_MOD_LSHIFT | HID_MOD_RSHIFT) != 0;
    let shifted_key = (!has_command_modifiers(modifiers))
        .then(|| hid_usage_to_char(usage, shift).map(char_to_string))
        .flatten();
    params.key = Some(shifted_key.unwrap_or_else(|| key.to_owned()));
    params.code = Some(code.to_owned());
    params.windows_virtual_key_code = Some(i64::from(vk));
    params.native_virtual_key_code = Some(i64::from(vk));
    if matches!(state, KeyState::Down) && !has_command_modifiers(modifiers) {
        apply_key_text(&mut params, usage, modifiers);
    }
    Ok(params)
}

fn apply_key_text(params: &mut DispatchKeyEventParams, usage: u32, modifiers: u16) {
    if usage == HID_KEY_ENTER {
        params.text = Some("\r".to_owned());
        params.unmodified_text = Some("\r".to_owned());
    } else if usage == HID_KEY_TAB {
        params.text = Some("\t".to_owned());
        params.unmodified_text = Some("\t".to_owned());
    } else {
        let shift = modifiers & (HID_MOD_LSHIFT | HID_MOD_RSHIFT) != 0;
        params.text = hid_usage_to_char(usage, shift).map(char_to_string);
        params.unmodified_text = hid_usage_to_char(usage, false).map(char_to_string);
    }
}

fn char_to_string(unit: u16) -> String {
    char::from_u32(u32::from(unit)).map_or_else(String::new, |ch| ch.to_string())
}

fn has_command_modifiers(modifiers: u16) -> bool {
    modifiers
        & (HID_MOD_LALT
            | HID_MOD_RALT
            | HID_MOD_LCTRL
            | HID_MOD_RCTRL
            | HID_MOD_LGUI
            | HID_MOD_RGUI)
        != 0
}

fn cdp_modifiers(hid_modifiers: u16) -> u32 {
    let mut modifiers = 0u32;
    if hid_modifiers & (HID_MOD_LALT | HID_MOD_RALT) != 0 {
        modifiers |= 1;
    }
    if hid_modifiers & (HID_MOD_LCTRL | HID_MOD_RCTRL) != 0 {
        modifiers |= 2;
    }
    if hid_modifiers & (HID_MOD_LGUI | HID_MOD_RGUI) != 0 {
        modifiers |= 4;
    }
    if hid_modifiers & (HID_MOD_LSHIFT | HID_MOD_RSHIFT) != 0 {
        modifiers |= 8;
    }
    modifiers
}

#[cfg(test)]
mod tests {
    use mio_proto::hid::{HID_KEY_1, HID_KEY_A, HID_MOD_LCTRL, HID_MOD_LSHIFT};

    use super::*;

    #[test]
    fn cdp_key_event_applies_shifted_dom_key_and_text() {
        let lower = key_event_params(HID_KEY_A, KeyState::Down, 0).expect("lowercase a");
        assert_eq!(lower.key.as_deref(), Some("a"));
        assert_eq!(lower.text.as_deref(), Some("a"));
        assert_eq!(lower.unmodified_text.as_deref(), Some("a"));

        let upper =
            key_event_params(HID_KEY_A, KeyState::Down, HID_MOD_LSHIFT).expect("uppercase A");
        assert_eq!(upper.key.as_deref(), Some("A"));
        assert_eq!(upper.text.as_deref(), Some("A"));
        assert_eq!(upper.unmodified_text.as_deref(), Some("a"));
        assert_eq!(upper.modifiers, Some(8));

        let bang = key_event_params(HID_KEY_1, KeyState::Down, HID_MOD_LSHIFT).expect("shifted 1");
        assert_eq!(bang.key.as_deref(), Some("!"));
        assert_eq!(bang.text.as_deref(), Some("!"));
        assert_eq!(bang.unmodified_text.as_deref(), Some("1"));

        let ctrl_a = key_event_params(HID_KEY_A, KeyState::Down, HID_MOD_LCTRL).expect("ctrl+a");
        assert_eq!(ctrl_a.key.as_deref(), Some("a"));
        assert_eq!(ctrl_a.text, None);
        assert_eq!(ctrl_a.modifiers, Some(2));

        let upper_up =
            key_event_params(HID_KEY_A, KeyState::Up, HID_MOD_LSHIFT).expect("uppercase A up");
        assert_eq!(upper_up.key.as_deref(), Some("A"));
        assert_eq!(upper_up.text, None);
    }
}
