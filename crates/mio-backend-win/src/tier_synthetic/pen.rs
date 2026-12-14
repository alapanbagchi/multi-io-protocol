//! Pen `POINTER_TYPE_INFO` construction for Tier 3 single-pointer injection.

use mio_proto::MouseButton;
use windows::Win32::Foundation::{HANDLE, HWND, POINT};
use windows::Win32::UI::Controls::{POINTER_TYPE_INFO, POINTER_TYPE_INFO_0};
use windows::Win32::UI::Input::Pointer::{
    POINTER_FLAGS, POINTER_FLAG_DOWN, POINTER_FLAG_FIFTHBUTTON, POINTER_FLAG_FIRSTBUTTON,
    POINTER_FLAG_FOURTHBUTTON, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE, POINTER_FLAG_PRIMARY,
    POINTER_FLAG_SECONDBUTTON, POINTER_FLAG_THIRDBUTTON, POINTER_FLAG_UP, POINTER_FLAG_UPDATE,
    POINTER_INFO, POINTER_PEN_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PEN_FLAG_NONE, PEN_MASK_PRESSURE, POINTER_INPUT_TYPE, PT_PEN,
};

fn pointer_button_flag(button: MouseButton) -> u32 {
    match button {
        MouseButton::Left => POINTER_FLAG_FIRSTBUTTON.0,
        MouseButton::Right => POINTER_FLAG_SECONDBUTTON.0,
        MouseButton::Middle => POINTER_FLAG_THIRDBUTTON.0,
        MouseButton::X1 => POINTER_FLAG_FOURTHBUTTON.0,
        MouseButton::X2 => POINTER_FLAG_FIFTHBUTTON.0,
    }
}

pub(super) fn pen_button_flags(button: MouseButton, down: bool) -> u32 {
    if down {
        POINTER_FLAG_DOWN.0
            | POINTER_FLAG_INRANGE.0
            | POINTER_FLAG_INCONTACT.0
            | POINTER_FLAG_PRIMARY.0
            | pointer_button_flag(button)
    } else {
        POINTER_FLAG_UP.0 | POINTER_FLAG_INRANGE.0
    }
}

/// Builds move flags for a held button bitmask (`bit 0` = Left ... `bit 4` = X2).
pub(super) fn pen_drag_flags(button_mask: u16) -> u32 {
    let mut active = 0u32;
    for button in [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::X1,
        MouseButton::X2,
    ] {
        if button_mask & (1 << (button.as_u16() - 1)) != 0 {
            active |= pointer_button_flag(button);
        }
    }
    POINTER_FLAG_UPDATE.0
        | POINTER_FLAG_INRANGE.0
        | POINTER_FLAG_INCONTACT.0
        | POINTER_FLAG_PRIMARY.0
        | active
}

pub(super) fn build_pen_info(
    pointer_id: u32,
    flags: u32,
    px: i32,
    py: i32,
    pressure: u32,
) -> POINTER_TYPE_INFO {
    let pen = POINTER_PEN_INFO {
        pointerInfo: POINTER_INFO {
            pointerType: POINTER_INPUT_TYPE(PT_PEN.0),
            pointerId: pointer_id,
            pointerFlags: POINTER_FLAGS(flags),
            sourceDevice: HANDLE::default(),
            hwndTarget: HWND::default(),
            ptPixelLocation: POINT { x: px, y: py },
            ptPixelLocationRaw: POINT { x: px, y: py },
            ..Default::default()
        },
        penFlags: PEN_FLAG_NONE,
        penMask: PEN_MASK_PRESSURE,
        pressure,
        rotation: 0,
        tiltX: 0,
        tiltY: 0,
    };
    POINTER_TYPE_INFO {
        r#type: PT_PEN,
        Anonymous: POINTER_TYPE_INFO_0 { penInfo: pen },
    }
}
