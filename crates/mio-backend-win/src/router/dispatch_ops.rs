//! Helpers and shared frame state for dispatch.

use mio_core::BackendError;
use mio_proto::{DeliveryTier, KeyState, Region, ScrollUnit, TextCommitMode};
use windows::Win32::Foundation::HWND;

use crate::hid_map::hid_to_win_key;
use crate::monitors::region_to_physical;
use crate::tier_cdp::{key_event_params, mouse_moved, mouse_wheel_event, CdpAction};
use crate::tier_serialized::SendAction;
use crate::tier_synthetic::{post_key_to_hwnd, post_mouse_move_to_hwnd, post_mouse_wheel_to_hwnd};
use crate::windows::{resolve_input_child_cached, window_from_physical_point};

use super::WindowsBackend;

/// Mutable dispatch state for one input frame.
pub(super) struct FrameState<'a> {
    pub(super) regions: &'a [Region],
    pub(super) bound_hwnd: Option<HWND>,
    pub(super) cdp_url: Option<&'a str>,
    pub(super) allow_serialized: bool,
    pub(super) seat_id: u32,
    pub(super) region_id: u32,
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) applied: Option<DeliveryTier>,
    pub(super) cdp_actions: Vec<CdpAction>,
    pub(super) serial_actions: Vec<SendAction>,
    pub(super) used_serial: bool,
}

impl FrameState<'_> {
    pub(super) fn physical(&self) -> Option<(i32, i32)> {
        region_to_physical(self.regions, self.region_id, self.cx, self.cy)
    }

    fn window_and_point(&self) -> Option<(HWND, i32, i32)> {
        let (px, py) = self.physical()?;
        let hwnd = self
            .bound_hwnd
            .or_else(|| window_from_physical_point(px, py))?;
        Some((hwnd, px, py))
    }

    pub(super) fn keyboard_hwnd(&self, backend: &WindowsBackend) -> Option<HWND> {
        backend.resolve_keyboard_hwnd(
            self.bound_hwnd,
            self.regions,
            self.region_id,
            self.cx,
            self.cy,
        )
    }
}

impl WindowsBackend {
    pub(super) fn dispatch_pointer_move(
        &self,
        frame: &mut FrameState<'_>,
    ) -> Result<(), BackendError> {
        if frame.cdp_url.is_some() {
            frame.cdp_actions.push(CdpAction::Mouse(mouse_moved(
                f64::from(frame.cx),
                f64::from(frame.cy),
            )));
            merge_tier(&mut frame.applied, DeliveryTier::SemanticDirect);
        } else if let Some((px, py)) = frame.physical() {
            if let Some(root) = frame.bound_hwnd {
                let (child, _) = resolve_input_child_cached(root, Some((px, py)));
                let mask = self.synthetic.bound_button_mask(frame.seat_id);
                post_mouse_move_to_hwnd(child, px, py, mask)?;
            } else {
                let _ = self.synthetic.pointer_move(frame.seat_id, px, py);
            }
            merge_tier(&mut frame.applied, DeliveryTier::SyntheticPointer);
        }
        Ok(())
    }

    pub(super) fn dispatch_scroll(
        &self,
        frame: &mut FrameState<'_>,
        dx: f32,
        dy: f32,
        unit: ScrollUnit,
    ) -> Result<(), BackendError> {
        if frame.cdp_url.is_some() {
            let params = mouse_wheel_event(f64::from(frame.cx), f64::from(frame.cy), dx, dy, unit);
            frame.cdp_actions.push(CdpAction::Mouse(params));
            merge_tier(&mut frame.applied, DeliveryTier::SemanticDirect);
        } else if let Some(root) = frame.bound_hwnd {
            let (px, py) = frame
                .physical()
                .ok_or_else(|| unsupported("scroll requires a target region"))?;
            let (child, _) = resolve_input_child_cached(root, Some((px, py)));
            post_mouse_wheel_to_hwnd(child, px, py, dx, dy, unit)?;
            merge_tier(&mut frame.applied, DeliveryTier::SyntheticPointer);
        } else if let Some((hwnd, px, py)) = frame.window_and_point() {
            let (child, _) = resolve_input_child_cached(hwnd, Some((px, py)));
            post_mouse_wheel_to_hwnd(child, px, py, dx, dy, unit)?;
            merge_tier(&mut frame.applied, DeliveryTier::SyntheticPointer);
        } else if frame.allow_serialized {
            frame
                .serial_actions
                .push(SendAction::Scroll { dx, dy, unit });
            frame.used_serial = true;
            merge_tier(&mut frame.applied, DeliveryTier::CooperativeSerialized);
        } else {
            return Err(unsupported("scroll requires a target window"));
        }
        Ok(())
    }

    pub(super) fn dispatch_key_event(
        &self,
        frame: &mut FrameState<'_>,
        usage: u32,
        state: KeyState,
        modifiers: u16,
    ) -> Result<(), BackendError> {
        if frame.cdp_url.is_some() {
            let params = key_event_params(usage, state, modifiers)?;
            frame.cdp_actions.push(CdpAction::Key(params));
            merge_tier(&mut frame.applied, DeliveryTier::SemanticDirect);
        } else {
            let mapping = hid_to_win_key(usage).ok_or_else(|| {
                BackendError::Unsupported(format!("unmapped HID usage {usage:#x}"))
            })?;
            if let Some(hwnd) = frame.keyboard_hwnd(self) {
                let (child, _) = resolve_input_child_cached(hwnd, frame.physical());
                post_key_to_hwnd(child, usage, mapping, state, modifiers)?;
                merge_tier(&mut frame.applied, DeliveryTier::SyntheticPointer);
            } else if frame.allow_serialized {
                frame
                    .serial_actions
                    .push(SendAction::Key { mapping, state });
                frame.used_serial = true;
                merge_tier(&mut frame.applied, DeliveryTier::CooperativeSerialized);
            } else {
                return Err(unsupported(
                    "keyboard requires a target window or serialized fallback",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn try_uia_replace(
        &self,
        frame: &FrameState<'_>,
        text: &str,
        mode: TextCommitMode,
    ) -> bool {
        if !matches!(mode, TextCommitMode::ReplaceValue) {
            return false;
        }
        let Some((px, py)) = frame.physical() else {
            return false;
        };
        self.uia.set_value_at_point(px, py, text, true).is_ok()
    }
}

pub(super) fn blocked_outcome(region_id: u32, cx: f32, cy: f32) -> mio_core::DispatchOutcome {
    mio_core::DispatchOutcome {
        applied_tier: DeliveryTier::BlockedByPolicy,
        new_cursor_region_id: region_id,
        new_cursor_x: cx,
        new_cursor_y: cy,
        dispatch_latency_us: 0,
    }
}

pub(super) fn unsupported(message: &str) -> BackendError {
    BackendError::Unsupported(message.to_owned())
}

pub(super) fn logical_size(regions: &[Region], region_id: u32) -> (f32, f32) {
    regions
        .iter()
        .find(|region| region.region_id == region_id)
        .map_or((1920.0, 1080.0), |region| {
            (region.width as f32, region.height as f32)
        })
}

pub(super) fn merge_tier(current: &mut Option<DeliveryTier>, next: DeliveryTier) {
    match current {
        Some(existing) if existing.as_u8() >= next.as_u8() => {}
        _ => *current = Some(next),
    }
}

#[cfg(test)]
mod tests {
    use mio_proto::DeliveryTier;

    use super::merge_tier;

    #[test]
    fn merge_tier_keeps_worst_numeric_tier() {
        let mut tier = Some(DeliveryTier::SyntheticPointer);
        merge_tier(&mut tier, DeliveryTier::CooperativeSerialized);
        assert_eq!(tier, Some(DeliveryTier::CooperativeSerialized));

        let mut tier = Some(DeliveryTier::SemanticDirect);
        merge_tier(&mut tier, DeliveryTier::SyntheticPointer);
        assert_eq!(tier, Some(DeliveryTier::SyntheticPointer));
    }
}
