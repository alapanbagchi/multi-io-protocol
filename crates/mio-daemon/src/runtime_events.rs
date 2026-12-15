//! Human arbitration, tray actions, audit flushing, and SHM draining.

use mio_backend_win::shm_record_to_input_op;
use mio_backend_win::{physical_to_region, HumanWatcherEvent};
use mio_core::OutgoingMessage;
use mio_proto::{InputFrame, Message, SubmitFrame, SHARED_DESKTOP_WORKSPACE_ID};

use crate::runtime_commands::now_ns;
use crate::runtime_state::BrokerEventLoop;
use crate::tray::TrayCommand;

impl BrokerEventLoop {
    pub(crate) fn handle_human(&mut self, event: HumanWatcherEvent) {
        match event {
            HumanWatcherEvent::Activity { kind, x, y } => {
                let coords = {
                    let regions = self.regions.read();
                    physical_to_region(regions.as_slice(), x, y)
                };
                let Some((region_id, lx, ly)) = coords else {
                    tracing::trace!(x, y, "human activity outside known regions");
                    return;
                };
                let outgoing = self.broker.on_human_activity(
                    SHARED_DESKTOP_WORKSPACE_ID,
                    kind,
                    region_id,
                    lx,
                    ly,
                    now_ns(),
                );
                self.route(outgoing);
            }
            HumanWatcherEvent::EmergencyStopHotkey => {
                tracing::warn!("emergency stop hotkey triggered");
                let outgoing = self.broker.trigger_emergency_stop(now_ns());
                self.route(outgoing);
            }
            HumanWatcherEvent::DisplayTopologyChanged => {
                let outgoing = self.broker.on_topology_changed(SHARED_DESKTOP_WORKSPACE_ID);
                let refreshed = outgoing.iter().find_map(|msg| match &msg.message {
                    Message::WorkspaceTopologyChanged(changed)
                        if changed.workspace_id == SHARED_DESKTOP_WORKSPACE_ID =>
                    {
                        Some(changed.regions.clone())
                    }
                    _ => None,
                });
                *self.regions.write() =
                    refreshed.unwrap_or_else(mio_backend_win::enumerate_regions);
                self.route(outgoing);
            }
        }
    }

    pub(crate) fn handle_tray(&mut self, command: TrayCommand) -> bool {
        match command {
            TrayCommand::EmergencyStop => {
                let outgoing = self.broker.trigger_emergency_stop(now_ns());
                self.route(outgoing);
            }
            TrayCommand::ResumeSeats => {
                self.overlay_hidden = false;
                let outgoing = self.broker.reset_emergency_stop();
                self.route(outgoing);
            }
            TrayCommand::ToggleOverlay => {
                self.overlay_hidden = !self.overlay_hidden;
                let outgoing = if self.overlay_hidden {
                    self.broker.trigger_emergency_stop(now_ns())
                } else {
                    self.broker.reset_emergency_stop()
                };
                self.route(outgoing);
            }
            TrayCommand::Quit => return true,
        }
        self.refresh_tray_tip();
        false
    }

    pub(crate) fn handle_tick(&mut self) {
        let now = now_ns();
        let outgoing = self.broker.tick(now);
        self.route(outgoing);
        let expired: Vec<u32> = self
            .sessions
            .iter()
            .filter(|(_, entry)| entry.is_expired(now))
            .map(|(session_id, _)| *session_id)
            .collect();
        for session_id in expired {
            self.sessions.remove(&session_id);
            self.remove_owned_seats(session_id);
        }
        self.drain_shm();
        self.flush_audit();
        self.refresh_tray_tip();
    }

    pub(crate) fn drain_shm(&mut self) {
        if !self.shm_active {
            return;
        }
        let records = (self.drain_shm)();
        for (seat_id, record) in records {
            if record.seat_id != 0 && record.seat_id != seat_id {
                continue;
            }
            let Some(op) = shm_record_to_input_op(&record) else {
                continue;
            };
            let Some(session_id) = self.seat_owners.get(&seat_id).copied() else {
                continue;
            };
            let now = now_ns();
            if let Some(entry) = self.sessions.get_mut(&session_id) {
                entry.last_seen_ns = now;
            }
            let frame = InputFrame {
                seat_id,
                frame_seq: record.frame_seq,
                ops: vec![op],
            };
            let outgoing = self.broker.handle_message(
                session_id,
                0,
                Message::SubmitFrame(SubmitFrame { frame }),
                now,
            );
            let events: Vec<OutgoingMessage> =
                outgoing.into_iter().filter(|msg| msg.is_event).collect();
            self.route(events);
        }
    }

    fn flush_audit(&mut self) {
        let Some(sink) = &mut self.audit_sink else {
            return;
        };
        let entries = self.broker.audit_entries();
        if let Err(err) = sink.flush(&entries) {
            tracing::warn!(error = %err, "failed to flush audit log");
        }
    }

    fn refresh_tray_tip(&self) {
        if let Some(tray) = &self.tray {
            tray.set_active_seats(self.broker.active_seat_count());
        }
    }

    pub(crate) fn shutdown(&mut self) {
        let outgoing = self.broker.trigger_emergency_stop(now_ns());
        self.route(outgoing);
        let session_ids: Vec<u32> = self.sessions.keys().copied().collect();
        for session_id in session_ids {
            let _ = self.broker.disconnect_session(session_id);
        }
        self.sessions.clear();
        self.seat_owners.clear();
        self.flush_audit();
    }

    pub(crate) fn route(&mut self, outgoing: Vec<OutgoingMessage>) {
        let mut failed = Vec::new();
        for message in outgoing {
            let session_id = message.session_id;
            match &message.message {
                Message::SeatCreated(created) => {
                    self.seat_owners.insert(created.seat_id, session_id);
                }
                Message::ShmRingReady(_) => self.shm_active = true,
                _ => {}
            }
            let Some(entry) = self.sessions.get(&session_id) else {
                tracing::debug!(session_id, "dropping message for unknown session");
                continue;
            };
            if entry.tx.send(message).is_err() {
                failed.push(session_id);
            }
        }
        for session_id in failed {
            let _ = self.broker.disconnect_session(session_id);
            self.sessions.remove(&session_id);
            self.remove_owned_seats(session_id);
        }
    }
}
