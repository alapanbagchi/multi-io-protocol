//! Synthetic pointer state and pen/touch injection pipeline.

use std::collections::HashMap;

use mio_core::BackendError;
use mio_proto::MouseButton;
use parking_lot::Mutex;
use windows::Win32::UI::Controls::POINTER_TYPE_INFO;
use windows::Win32::UI::Input::Pointer::{
    InjectSyntheticPointerInput, POINTER_FLAG_CANCELED, POINTER_FLAG_DOWN, POINTER_FLAG_UP,
    POINTER_FLAG_UPDATE,
};
use windows::Win32::UI::WindowsAndMessaging::PT_PEN;

use super::pen::build_pen_info;
use super::touch::build_touch_info;
use crate::raii::SyntheticPointerDevice;

pub(super) const MAX_CONTACTS: u32 = 16;
pub(super) const POINTER_BUTTON_CONTACT_BASE: u16 = 0x4000;
pub(super) const HOVER_CONTACT_ID: u16 = 0x3FFF;
pub(super) const PRESSED_PRESSURE: u16 = 512;

#[derive(Debug, Default)]
pub(super) struct SyntheticState {
    pub(super) devices: HashMap<u32, SyntheticPointerDevice>,
    pub(super) pen_devices: HashMap<u32, Option<SyntheticPointerDevice>>,
    pub(super) active_contacts: HashMap<(u32, u16), (i32, i32)>,
    pub(super) active_buttons: HashMap<u32, u16>,
}

pub(super) const fn button_mio_bit(button: MouseButton) -> u16 {
    1u16 << (button.as_u16() - 1)
}

pub(super) fn first_button(mask: u16) -> Option<MouseButton> {
    [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::X1,
        MouseButton::X2,
    ]
    .into_iter()
    .find(|button| mask & button_mio_bit(*button) != 0)
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PointerContact {
    pub(super) seat_id: u32,
    pub(super) contact_id: u16,
    pub(super) px: i32,
    pub(super) py: i32,
    pub(super) pressure: u16,
}

pub(super) fn send_pen_or_touch(
    shared: &Mutex<SyntheticState>,
    contact: PointerContact,
    pen_flags: u32,
    touch_flags: u32,
) -> Result<(), BackendError> {
    let mut state = shared.lock();
    state
        .pen_devices
        .entry(contact.seat_id)
        .or_insert_with(|| SyntheticPointerDevice::create_with_type(PT_PEN, 1).ok());
    let has_pen = state
        .pen_devices
        .get(&contact.seat_id)
        .is_some_and(|slot| slot.is_some());
    if has_pen {
        track_contact(&mut state, contact, touch_flags);
        let info = build_pen_info(
            u32::from(contact.contact_id),
            pen_flags,
            contact.px,
            contact.py,
            u32::from(contact.pressure),
        );
        let device = state
            .pen_devices
            .get(&contact.seat_id)
            .and_then(|slot| slot.as_ref())
            .ok_or_else(|| BackendError::Fault("synthetic pen device missing".to_owned()))?;
        return inject(device, &[info]);
    }
    drop(state);
    send_touch(shared, contact, touch_flags)
}

pub(super) fn send_touch(
    shared: &Mutex<SyntheticState>,
    contact: PointerContact,
    flags: u32,
) -> Result<(), BackendError> {
    let mut state = shared.lock();
    let info = build_touch_info(
        contact.contact_id,
        flags,
        contact.px,
        contact.py,
        contact.pressure,
    );
    if let std::collections::hash_map::Entry::Vacant(entry) = state.devices.entry(contact.seat_id) {
        let device = SyntheticPointerDevice::create(MAX_CONTACTS).map_err(BackendError::Fault)?;
        entry.insert(device);
    }
    track_contact(&mut state, contact, flags);
    let device = state
        .devices
        .get(&contact.seat_id)
        .ok_or_else(|| BackendError::Fault("synthetic pointer device missing".to_owned()))?;
    inject(device, &[info])
}

fn track_contact(state: &mut SyntheticState, contact: PointerContact, flags: u32) {
    let is_down = flags & POINTER_FLAG_DOWN.0 != 0;
    let is_up = flags & (POINTER_FLAG_UP.0 | POINTER_FLAG_CANCELED.0) != 0;
    if is_down || (flags & POINTER_FLAG_UPDATE.0 != 0 && contact.contact_id != HOVER_CONTACT_ID) {
        state.active_contacts.insert(
            (contact.seat_id, contact.contact_id),
            (contact.px, contact.py),
        );
    } else if is_up {
        state
            .active_contacts
            .remove(&(contact.seat_id, contact.contact_id));
    }
}

fn inject(device: &SyntheticPointerDevice, info: &[POINTER_TYPE_INFO]) -> Result<(), BackendError> {
    // SAFETY: `device` is live and `info` is a valid POINTER_TYPE_INFO slice.
    unsafe { InjectSyntheticPointerInput(device.raw(), info) }
        .map_err(|err| BackendError::Fault(format!("InjectSyntheticPointerInput failed: {err}")))
}
