//! Broker handlers for window inspection, topology updates, and broker status queries.

use mio_proto::{
    ElementTree, InspectWindow, Message, TargetKind, WorkspaceTopologyChanged, INVALID_ID,
    MAX_INSPECT_DEPTH, MAX_INSPECT_ELEMENTS,
};

use super::{error_message, Broker, OutgoingMessage};
use crate::error::CoreError;
use crate::seat::SeatLifecycle;

const DEFAULT_INSPECT_DEPTH: u8 = 4;
const DEFAULT_INSPECT_ELEMENTS: u16 = 64;

impl Broker {
    pub(super) fn handle_inspect_window(
        &self,
        session_id: u32,
        req_seq: u32,
        req: InspectWindow,
    ) -> Vec<OutgoingMessage> {
        let probe = match self.backend.resolve_target(
            req.workspace_id,
            TargetKind::WindowId,
            &req.window_id.to_le_bytes(),
        ) {
            Ok(probe) => probe,
            Err(err) => {
                return vec![error_message(
                    session_id,
                    req_seq,
                    INVALID_ID,
                    &CoreError::from(err),
                )];
            }
        };
        if let Err(reason) = self.policy.evaluate(&probe.security) {
            let err = CoreError::PolicyBlocked(reason);
            return vec![error_message(session_id, req_seq, INVALID_ID, &err)];
        }

        let depth = if req.max_depth == 0 {
            DEFAULT_INSPECT_DEPTH
        } else {
            req.max_depth.min(MAX_INSPECT_DEPTH)
        };
        let limit = if req.max_elements == 0 {
            DEFAULT_INSPECT_ELEMENTS
        } else {
            req.max_elements.min(MAX_INSPECT_ELEMENTS)
        };
        match self
            .backend
            .inspect_window(req.workspace_id, req.window_id, depth, limit)
        {
            Ok(elements) => vec![OutgoingMessage::response(
                session_id,
                req_seq,
                Message::ElementTree(ElementTree {
                    window_id: req.window_id,
                    elements,
                }),
            )],
            Err(err) => vec![error_message(
                session_id,
                req_seq,
                INVALID_ID,
                &CoreError::from(err),
            )],
        }
    }

    /// Returns the number of seats currently in the active lifecycle state.
    #[must_use]
    pub fn active_seat_count(&self) -> usize {
        self.seats
            .values()
            .filter(|seat| seat.lifecycle == SeatLifecycle::Active)
            .count()
    }

    /// Returns the number of registered sessions.
    #[must_use]
    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    /// Returns whether the global emergency stop is currently active.
    #[must_use]
    pub fn is_emergency_stopped(&self) -> bool {
        self.arbitrator.is_emergency_stopped()
    }

    /// Broadcasts refreshed workspace regions after a hot-plug or DPI change.
    pub fn on_topology_changed(&mut self, workspace_id: u32) -> Vec<OutgoingMessage> {
        let Some(regions) = self.backend.refresh_regions(workspace_id) else {
            return Vec::new();
        };
        let message = Message::WorkspaceTopologyChanged(WorkspaceTopologyChanged {
            workspace_id,
            regions,
        });
        let mut session_ids: Vec<u32> = self.sessions.keys().copied().collect();
        session_ids.sort_unstable();
        session_ids
            .into_iter()
            .map(|session_id| OutgoingMessage::event(session_id, message.clone()))
            .collect()
    }
}
