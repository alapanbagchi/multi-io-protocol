//! Touch `POINTER_TYPE_INFO` construction for Tier 3 injection.

use windows::Win32::Foundation::{HANDLE, HWND, POINT, RECT};
use windows::Win32::UI::Controls::{POINTER_TYPE_INFO, POINTER_TYPE_INFO_0};
use windows::Win32::UI::Input::Pointer::{POINTER_INFO, POINTER_TOUCH_INFO};
use windows::Win32::UI::WindowsAndMessaging::{
    POINTER_INPUT_TYPE, PT_TOUCH, TOUCH_FLAG_NONE, TOUCH_MASK_CONTACTAREA, TOUCH_MASK_PRESSURE,
};

pub(super) fn build_touch_info(
    contact_id: u16,
    flags: u32,
    px: i32,
    py: i32,
    pressure: u16,
) -> POINTER_TYPE_INFO {
    let contact = RECT {
        left: px.saturating_sub(2),
        top: py.saturating_sub(2),
        right: px.saturating_add(2),
        bottom: py.saturating_add(2),
    };
    let touch = POINTER_TOUCH_INFO {
        pointerInfo: POINTER_INFO {
            pointerType: POINTER_INPUT_TYPE(PT_TOUCH.0),
            pointerId: u32::from(contact_id),
            pointerFlags: windows::Win32::UI::Input::Pointer::POINTER_FLAGS(flags),
            sourceDevice: HANDLE::default(),
            hwndTarget: HWND::default(),
            ptPixelLocation: POINT { x: px, y: py },
            ptPixelLocationRaw: POINT { x: px, y: py },
            ..Default::default()
        },
        touchFlags: TOUCH_FLAG_NONE,
        touchMask: TOUCH_MASK_CONTACTAREA | TOUCH_MASK_PRESSURE,
        rcContact: contact,
        rcContactRaw: contact,
        orientation: 0,
        pressure: u32::from(pressure),
    };
    POINTER_TYPE_INFO {
        r#type: POINTER_TYPE_INFO_TYPE,
        Anonymous: POINTER_TYPE_INFO_0 { touchInfo: touch },
    }
}

// Keep the pointer type expression readable without widening the type alias.
const POINTER_TYPE_INFO_TYPE: POINTER_INPUT_TYPE = PT_TOUCH;
