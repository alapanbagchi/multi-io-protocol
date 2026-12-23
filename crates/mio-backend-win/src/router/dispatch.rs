//! Input frame dispatch for [`super::WindowsBackend`].

use std::time::Instant;

use mio_core::{BackendError, DispatchContext, DispatchOutcome};
use mio_proto::{DeliveryTier, InputOp, KeyState, SHARED_DESKTOP_WORKSPACE_ID};

use crate::policy_cache::is_hwnd_security_blocked_fast;
use crate::raii::{hwnd_to_u64, u64_to_hwnd};
use crate::tier_cdp::{mouse_button_event, touch_event, CdpAction};
use crate::tier_serialized::SendAction;
use crate::tier_synthetic::{post_mouse_button_to_hwnd, post_text_commit_with_hint};
use crate::windows::{find_window_for_pid, resolve_input_child_cached};

use super::dispatch_ops::{blocked_outcome, logical_size, merge_tier, unsupported, FrameState};
use super::WindowsBackend;

impl WindowsBackend {
    pub(super) fn dispatch_frame_impl(
        &self,
        ctx: &DispatchContext<'_>,
        ops: &[InputOp],
    ) -> Result<DispatchOutcome, BackendError> {
        if ctx.workspace_id != SHARED_DESKTOP_WORKSPACE_ID {
            return Err(BackendError::NotFound(format!(
                "workspace {}",
                ctx.workspace_id
            )));
        }
        let started = Instant::now();
        let regions = self.regions.read();
        let bound = ctx.bound_target;
        let bound_hwnd = bound
            .window_id
            .and_then(u64_to_hwnd)
            .or_else(|| bound.pid.and_then(find_window_for_pid));

        if let Some(hwnd) = bound_hwnd {
            if is_hwnd_security_blocked_fast(hwnd) {
                return Ok(blocked_outcome(
                    ctx.cursor_region_id,
                    ctx.cursor_x,
                    ctx.cursor_y,
                ));
            }
        }

        let mut frame = FrameState {
            regions: regions.as_slice(),
            bound_hwnd,
            cdp_url: bound.cdp_url.as_deref(),
            allow_serialized: ctx.allow_serialized_fallback,
            seat_id: ctx.seat_id,
            region_id: ctx.cursor_region_id,
            cx: ctx.cursor_x,
            cy: ctx.cursor_y,
            applied: None,
            cdp_actions: Vec::new(),
            serial_actions: Vec::new(),
            used_serial: false,
        };

        for op in ops {
            match op {
                InputOp::PointerMoveAbs { region_id, x, y } => {
                    frame.region_id = *region_id;
                    frame.cx = *x;
                    frame.cy = *y;
                    self.dispatch_pointer_move(&mut frame)?;
                }
                InputOp::PointerMoveRel { dx, dy } => {
                    let (width, height) = logical_size(regions.as_slice(), frame.region_id);
                    frame.cx = (frame.cx + *dx).clamp(0.0, width.max(0.0));
                    frame.cy = (frame.cy + *dy).clamp(0.0, height.max(0.0));
                    self.dispatch_pointer_move(&mut frame)?;
                }
                InputOp::PointerButton { button, state } => {
                    let down = !matches!(state, KeyState::Up);
                    if frame.cdp_url.is_some() {
                        frame.cdp_actions.push(CdpAction::Mouse(mouse_button_event(
                            *button,
                            down,
                            f64::from(frame.cx),
                            f64::from(frame.cy),
                        )));
                        merge_tier(&mut frame.applied, DeliveryTier::SemanticDirect);
                    } else if let Some(root) = frame.bound_hwnd {
                        let (px, py) = frame.physical().ok_or_else(|| {
                            BackendError::NotFound(format!("region {}", frame.region_id))
                        })?;
                        let mask = self
                            .synthetic
                            .update_bound_button(frame.seat_id, *button, down);
                        let (child, _) = resolve_input_child_cached(root, Some((px, py)));
                        post_mouse_button_to_hwnd(child, *button, down, px, py, mask)?;
                        merge_tier(&mut frame.applied, DeliveryTier::SyntheticPointer);
                    } else {
                        let (px, py) = frame.physical().ok_or_else(|| {
                            BackendError::NotFound(format!("region {}", frame.region_id))
                        })?;
                        self.synthetic
                            .pointer_button(frame.seat_id, *button, down, px, py)?;
                        merge_tier(&mut frame.applied, DeliveryTier::SyntheticPointer);
                    }
                }
                InputOp::PointerScroll { dx, dy, unit } => {
                    self.dispatch_scroll(&mut frame, *dx, *dy, *unit)?;
                }
                InputOp::TouchContact {
                    contact_id,
                    phase,
                    region_id,
                    x,
                    y,
                    pressure,
                } => {
                    frame.region_id = *region_id;
                    frame.cx = *x;
                    frame.cy = *y;
                    if frame.cdp_url.is_some() {
                        frame.cdp_actions.push(CdpAction::Mouse(touch_event(
                            *phase,
                            f64::from(frame.cx),
                            f64::from(frame.cy),
                        )));
                        merge_tier(&mut frame.applied, DeliveryTier::SemanticDirect);
                    } else if let Some((px, py)) = frame.physical() {
                        self.synthetic.inject_touch(
                            frame.seat_id,
                            *contact_id,
                            *phase,
                            px,
                            py,
                            *pressure,
                        )?;
                        merge_tier(&mut frame.applied, DeliveryTier::SyntheticPointer);
                    }
                }
                InputOp::KeyEvent {
                    usage,
                    state,
                    modifiers,
                } => {
                    self.dispatch_key_event(&mut frame, *usage, *state, *modifiers)?;
                }
                InputOp::TextCommit { text, mode } => {
                    if frame.cdp_url.is_some() {
                        frame.cdp_actions.push(CdpAction::Text(text.clone()));
                        merge_tier(&mut frame.applied, DeliveryTier::SemanticDirect);
                    } else {
                        let child = frame
                            .keyboard_hwnd(self)
                            .map(|hwnd| resolve_input_child_cached(hwnd, frame.physical()));
                        let skip_uia = child.is_some_and(|(_, is_edit)| is_edit);
                        if !skip_uia && self.try_uia_replace(&frame, text, *mode) {
                            merge_tier(&mut frame.applied, DeliveryTier::SemanticDirect);
                        } else if let Some((child, is_edit)) = child {
                            post_text_commit_with_hint(child, is_edit, text, *mode)?;
                            merge_tier(&mut frame.applied, DeliveryTier::SyntheticPointer);
                        } else if frame.allow_serialized {
                            frame.serial_actions.push(SendAction::Text(text.clone()));
                            frame.used_serial = true;
                            merge_tier(&mut frame.applied, DeliveryTier::CooperativeSerialized);
                        } else {
                            return Err(unsupported(
                                "text requires a target window or serialized fallback",
                            ));
                        }
                    }
                }
                InputOp::SemanticAction {
                    action,
                    element_locator,
                } => {
                    let hwnd = frame.keyboard_hwnd(self);
                    let (px, py) = frame.physical().unwrap_or((0, 0));
                    self.uia.semantic_action(
                        hwnd.map(hwnd_to_u64),
                        px,
                        py,
                        *action,
                        element_locator,
                    )?;
                    merge_tier(&mut frame.applied, DeliveryTier::SemanticDirect);
                }
                InputOp::OverlayAnnotate { .. } => {}
            }
        }

        if let Some(url) = frame.cdp_url {
            if !frame.cdp_actions.is_empty() {
                self.cdp.execute(url, frame.cdp_actions)?;
            }
        }
        if frame.used_serial {
            self.serialized.execute(&frame.serial_actions, false)?;
        }

        let applied_tier = frame.applied.unwrap_or(ctx.resolved_tier);
        self.last_cursor
            .lock()
            .insert(ctx.seat_id, (frame.region_id, frame.cx, frame.cy));
        Ok(DispatchOutcome {
            applied_tier,
            new_cursor_region_id: frame.region_id,
            new_cursor_x: frame.cx,
            new_cursor_y: frame.cy,
            dispatch_latency_us: u32::try_from(started.elapsed().as_micros()).unwrap_or(u32::MAX),
        })
    }
}
