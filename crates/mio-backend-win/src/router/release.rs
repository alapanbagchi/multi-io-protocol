//! Dead-man release dispatch for [`super::WindowsBackend`].

use mio_core::{BackendError, BoundTarget};
use mio_proto::{InputOp, KeyState, MouseButton};
use windows::Win32::Foundation::HWND;

use crate::hid_map::hid_to_win_key;
use crate::monitors::region_to_physical;
use crate::raii::u64_to_hwnd;
use crate::tier_cdp::{key_event_params, mouse_button_event, CdpAction};
use crate::tier_serialized::SendAction;
use crate::tier_synthetic::{button_mk_mask, post_key_to_hwnd, post_mouse_button_to_hwnd};
use crate::windows::{find_window_for_pid, resolve_input_child, window_from_physical_point};

use super::WindowsBackend;

impl WindowsBackend {
    pub(super) fn release_inputs_impl(
        &self,
        seat_id: u32,
        target: &BoundTarget,
        release_ops: &[InputOp],
    ) -> Result<(), BackendError> {
        let regions = self.regions.read().clone();
        let (region_id, cx, cy) = self
            .last_cursor
            .lock()
            .get(&seat_id)
            .copied()
            .unwrap_or((0, 0.0, 0.0));
        let bound_hwnd = target
            .window_id
            .and_then(u64_to_hwnd)
            .or_else(|| target.pid.and_then(find_window_for_pid));
        let cdp_url = target.cdp_url.as_deref();
        let mut cdp_actions = Vec::new();
        let mut serial_actions = Vec::new();

        for op in release_ops {
            match op {
                InputOp::TouchContact {
                    contact_id,
                    phase,
                    region_id: rid,
                    x,
                    y,
                    pressure,
                } => {
                    if cdp_url.is_some() {
                        cdp_actions.push(CdpAction::Mouse(mouse_button_event(
                            MouseButton::Left,
                            false,
                            f64::from(*x),
                            f64::from(*y),
                        )));
                    } else if let Some((px, py)) = region_to_physical(&regions, *rid, *x, *y) {
                        let _ = self.synthetic.inject_touch(
                            seat_id,
                            *contact_id,
                            *phase,
                            px,
                            py,
                            *pressure,
                        );
                    }
                }
                InputOp::PointerButton { button, state } => {
                    if cdp_url.is_some() {
                        let down = !matches!(state, KeyState::Up);
                        cdp_actions.push(CdpAction::Mouse(mouse_button_event(
                            *button,
                            down,
                            f64::from(cx),
                            f64::from(cy),
                        )));
                    } else if matches!(state, KeyState::Up) {
                        self.release_pointer_button(
                            seat_id, *button, bound_hwnd, &regions, region_id, cx, cy,
                        );
                    }
                }
                InputOp::KeyEvent {
                    usage,
                    state,
                    modifiers,
                } => {
                    if cdp_url.is_some() {
                        if let Ok(params) = key_event_params(*usage, *state, 0) {
                            cdp_actions.push(CdpAction::Key(params));
                        }
                    } else if let Some(mapping) = hid_to_win_key(*usage) {
                        self.queue_key_release(
                            &regions,
                            region_id,
                            cx,
                            cy,
                            bound_hwnd,
                            *usage,
                            mapping,
                            *state,
                            *modifiers,
                            &mut serial_actions,
                        );
                    }
                }
                _ => {}
            }
        }

        if cdp_url.is_none() {
            self.release_bound_buttons(seat_id, bound_hwnd, &regions, region_id, cx, cy);
        }
        if let Some(url) = cdp_url {
            if !cdp_actions.is_empty() {
                let _ = self.cdp.execute(url, cdp_actions);
            }
        }
        if !serial_actions.is_empty() {
            let _ = self.serialized.execute(&serial_actions, true);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn release_pointer_button(
        &self,
        seat_id: u32,
        button: MouseButton,
        bound_hwnd: Option<HWND>,
        regions: &[mio_proto::Region],
        region_id: u32,
        cx: f32,
        cy: f32,
    ) {
        let Some(root) = bound_hwnd else {
            let _ = self.synthetic.release_button(seat_id, button);
            return;
        };
        let mask = self.synthetic.update_bound_button(seat_id, button, false);
        if let Some((px, py)) = region_to_physical(regions, region_id, cx, cy) {
            let child = resolve_input_child(root, Some((px, py)));
            let _ = post_mouse_button_to_hwnd(child, button, false, px, py, mask);
        }
    }

    fn release_bound_buttons(
        &self,
        seat_id: u32,
        bound_hwnd: Option<HWND>,
        regions: &[mio_proto::Region],
        region_id: u32,
        cx: f32,
        cy: f32,
    ) {
        let Some(root) = bound_hwnd else {
            return;
        };
        let mut mask = self.synthetic.take_bound_button_mask(seat_id);
        let Some((px, py)) = region_to_physical(regions, region_id, cx, cy) else {
            return;
        };
        let child = resolve_input_child(root, Some((px, py)));
        for button in [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::X1,
            MouseButton::X2,
        ] {
            let bit = button_mk_mask(button);
            if mask & bit != 0 {
                mask &= !bit;
                let _ = post_mouse_button_to_hwnd(child, button, false, px, py, mask);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn queue_key_release(
        &self,
        regions: &[mio_proto::Region],
        region_id: u32,
        cx: f32,
        cy: f32,
        bound_hwnd: Option<HWND>,
        usage: u32,
        mapping: crate::hid_map::WinKeyMapping,
        state: KeyState,
        modifiers: u16,
        serial_actions: &mut Vec<SendAction>,
    ) {
        let physical = region_to_physical(regions, region_id, cx, cy);
        let hwnd =
            bound_hwnd.or_else(|| physical.and_then(|(px, py)| window_from_physical_point(px, py)));
        let posted = hwnd.is_some_and(|hwnd| {
            let child = resolve_input_child(hwnd, physical);
            post_key_to_hwnd(child, usage, mapping, state, modifiers).is_ok()
        });
        if !posted {
            serial_actions.push(SendAction::Key { mapping, state });
        }
    }
}
