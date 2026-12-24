//! Integration tests for the MIO core broker, leases, region locks, and dead-man release.

use std::collections::HashMap;
use std::sync::Arc;

use mio_core::{
    BackendError, BoundTarget, Broker, BrokerConfig, DispatchContext, DispatchOutcome,
    NoopOverlaySink, OverlayAnnotation, OverlaySink, PlatformBackend, PolicyConfig,
    RateLimitConfig, TargetProbe, TargetSecurityInfo,
};
use mio_proto::{
    AcquireRegionLock, AnnotationKind, BindTarget, CaptureFrame, CaptureTarget, CreateSeat,
    CreateWorkspace, DeliveryTier, DestroySeat, DestroyWorkspace, ErrorCode, Hello, InputFrame,
    InputOp, KeyState, LeaseMode, Message, MouseButton, OpenShmRing, OsKind, OverlayConfig, Rect,
    Region, RegionLockAck, ShmRingReady, TargetKind, TextCommitMode, TouchPhase, TransferLease,
    UiElementInfo, WindowInfo, WorkspaceInfo, WorkspaceKind, CAP_ALL, CAP_POINTER_ABS,
    DEFAULT_SHM_CAPACITY, MAX_SHM_CAPACITY, SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK,
    SEAT_FLAG_AUTO_RESUME, SEAT_FLAG_REQUIRE_CONCURRENT_FOCUS, SHARED_DESKTOP_WORKSPACE_ID,
};
use parking_lot::Mutex;

#[derive(Debug, Clone, PartialEq)]
struct DispatchRecord {
    seat_id: u32,
    tier: DeliveryTier,
    ops: Vec<InputOp>,
}

#[derive(Debug, Clone, PartialEq)]
struct ReleaseRecord {
    seat_id: u32,
    workspace_id: u32,
    target: BoundTarget,
    ops: Vec<InputOp>,
}

#[derive(Debug)]
struct MockInner {
    workspaces: Vec<WorkspaceInfo>,
    windows: Vec<WindowInfo>,
    probes: HashMap<Vec<u8>, TargetProbe>,
    point_probe: Option<TargetProbe>,
    dispatches: Vec<DispatchRecord>,
    releases: Vec<ReleaseRecord>,
    destroyed_seats: Vec<u32>,
    inspect_elements: Vec<UiElementInfo>,
    inspect_calls: Vec<(u32, u64, u8, u16)>,
    refreshed_regions: Option<Vec<Region>>,
    applied_tier_override: Option<DeliveryTier>,
    dispatch_latency_us: u32,
    capture_frame: CaptureFrame,
    capture_calls: Vec<(u32, u64, u32, u32)>,
    shm_calls: Vec<(u32, u32)>,
    created_workspaces: Vec<CreateWorkspace>,
    destroyed_workspaces: Vec<u32>,
    next_workspace_id: u32,
}

#[derive(Debug)]
struct MockBackend {
    inner: Mutex<MockInner>,
}

impl MockBackend {
    fn new() -> Self {
        let workspaces = vec![WorkspaceInfo {
            workspace_id: 1,
            kind: WorkspaceKind::SharedDesktop,
            capabilities: CAP_ALL,
            regions: vec![Region {
                region_id: 1,
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
                scale_x_fp16: 0x0001_0000,
                scale_y_fp16: 0x0001_0000,
                refresh_mhz: 60_000,
                flags: 0x1,
                name: "DISPLAY-1".to_owned(),
            }],
            capture_descriptor: None,
        }];
        let windows = vec![WindowInfo {
            window_id: 100,
            pid: 42,
            title: "Benign Window".to_owned(),
            app_id: "benign.exe".to_owned(),
            bounds: Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            resolved_tier: DeliveryTier::SyntheticPointer,
            policy_flags: 0,
        }];
        Self {
            inner: Mutex::new(MockInner {
                workspaces,
                windows,
                probes: HashMap::new(),
                point_probe: None,
                dispatches: Vec::new(),
                releases: Vec::new(),
                destroyed_seats: Vec::new(),
                inspect_elements: Vec::new(),
                inspect_calls: Vec::new(),
                refreshed_regions: None,
                applied_tier_override: None,
                dispatch_latency_us: 0,
                capture_frame: CaptureFrame {
                    width: 64,
                    height: 48,
                    mime_type: "image/png".to_owned(),
                    data: vec![1, 2, 3],
                },
                capture_calls: Vec::new(),
                shm_calls: Vec::new(),
                created_workspaces: Vec::new(),
                destroyed_workspaces: Vec::new(),
                next_workspace_id: 2,
            }),
        }
    }

    fn set_probe(&self, key: &[u8], probe: TargetProbe) {
        self.inner.lock().probes.insert(key.to_vec(), probe);
    }

    fn set_point_probe(&self, probe: Option<TargetProbe>) {
        self.inner.lock().point_probe = probe;
    }

    fn dispatches(&self) -> Vec<DispatchRecord> {
        self.inner.lock().dispatches.clone()
    }

    fn releases(&self) -> Vec<ReleaseRecord> {
        self.inner.lock().releases.clone()
    }

    fn destroyed_seats(&self) -> Vec<u32> {
        self.inner.lock().destroyed_seats.clone()
    }

    fn set_inspect_elements(&self, elements: Vec<UiElementInfo>) {
        self.inner.lock().inspect_elements = elements;
    }

    fn inspect_calls(&self) -> Vec<(u32, u64, u8, u16)> {
        self.inner.lock().inspect_calls.clone()
    }

    fn set_refreshed_regions(&self, regions: Option<Vec<Region>>) {
        self.inner.lock().refreshed_regions = regions;
    }

    fn set_dispatch_result(&self, tier: Option<DeliveryTier>, latency_us: u32) {
        let mut inner = self.inner.lock();
        inner.applied_tier_override = tier;
        inner.dispatch_latency_us = latency_us;
    }

    fn capture_calls(&self) -> Vec<(u32, u64, u32, u32)> {
        self.inner.lock().capture_calls.clone()
    }

    fn shm_calls(&self) -> Vec<(u32, u32)> {
        self.inner.lock().shm_calls.clone()
    }

    fn created_workspaces(&self) -> Vec<CreateWorkspace> {
        self.inner.lock().created_workspaces.clone()
    }

    fn destroyed_workspaces(&self) -> Vec<u32> {
        self.inner.lock().destroyed_workspaces.clone()
    }
}

impl PlatformBackend for MockBackend {
    fn os_kind(&self) -> OsKind {
        OsKind::Windows
    }

    fn daemon_capabilities(&self) -> u64 {
        CAP_ALL
    }

    fn list_workspaces(&self) -> Result<Vec<WorkspaceInfo>, BackendError> {
        Ok(self.inner.lock().workspaces.clone())
    }

    fn list_windows(&self, workspace_id: u32) -> Result<Vec<WindowInfo>, BackendError> {
        let inner = self.inner.lock();
        if inner
            .workspaces
            .iter()
            .any(|workspace| workspace.workspace_id == workspace_id)
        {
            Ok(inner.windows.clone())
        } else {
            Err(BackendError::NotFound(format!("workspace {workspace_id}")))
        }
    }

    fn resolve_target(
        &self,
        _workspace_id: u32,
        kind: TargetKind,
        target_ref: &[u8],
    ) -> Result<TargetProbe, BackendError> {
        if kind == TargetKind::None {
            return Ok(TargetProbe {
                target: BoundTarget::workspace_wide(),
                security: TargetSecurityInfo::default(),
                suggested_tier: DeliveryTier::SyntheticPointer,
                capabilities: CAP_ALL,
            });
        }
        self.inner
            .lock()
            .probes
            .get(target_ref)
            .cloned()
            .ok_or_else(|| BackendError::NotFound("target".to_owned()))
    }

    fn probe_point(
        &self,
        _workspace_id: u32,
        _region_id: u32,
        _x: f32,
        _y: f32,
    ) -> Option<TargetProbe> {
        self.inner.lock().point_probe.clone()
    }

    fn dispatch_frame(
        &self,
        ctx: &DispatchContext<'_>,
        ops: &[InputOp],
    ) -> Result<DispatchOutcome, BackendError> {
        let mut inner = self.inner.lock();
        inner.dispatches.push(DispatchRecord {
            seat_id: ctx.seat_id,
            tier: ctx.resolved_tier,
            ops: ops.to_vec(),
        });
        let mut region_id = ctx.cursor_region_id;
        let mut x = ctx.cursor_x;
        let mut y = ctx.cursor_y;
        for op in ops {
            if let InputOp::PointerMoveAbs {
                region_id: r,
                x: nx,
                y: ny,
            } = op
            {
                region_id = *r;
                x = *nx;
                y = *ny;
            }
        }
        let applied_tier = inner.applied_tier_override.unwrap_or(ctx.resolved_tier);
        let dispatch_latency_us = inner.dispatch_latency_us;
        Ok(DispatchOutcome {
            applied_tier,
            new_cursor_region_id: region_id,
            new_cursor_x: x,
            new_cursor_y: y,
            dispatch_latency_us,
        })
    }

    fn release_inputs(
        &self,
        seat_id: u32,
        workspace_id: u32,
        target: &BoundTarget,
        release_ops: &[InputOp],
    ) -> Result<(), BackendError> {
        self.inner.lock().releases.push(ReleaseRecord {
            seat_id,
            workspace_id,
            target: target.clone(),
            ops: release_ops.to_vec(),
        });
        Ok(())
    }

    fn on_seat_destroyed(&self, seat_id: u32) {
        self.inner.lock().destroyed_seats.push(seat_id);
    }

    fn inspect_window(
        &self,
        workspace_id: u32,
        window_id: u64,
        max_depth: u8,
        max_elements: u16,
    ) -> Result<Vec<UiElementInfo>, BackendError> {
        let mut inner = self.inner.lock();
        inner
            .inspect_calls
            .push((workspace_id, window_id, max_depth, max_elements));
        Ok(inner.inspect_elements.clone())
    }

    fn refresh_regions(&self, _workspace_id: u32) -> Option<Vec<Region>> {
        self.inner.lock().refreshed_regions.clone()
    }

    fn capture_target(
        &self,
        workspace_id: u32,
        window_id: u64,
        region_id: u32,
        max_width: u32,
    ) -> Result<CaptureFrame, BackendError> {
        let mut inner = self.inner.lock();
        inner
            .capture_calls
            .push((workspace_id, window_id, region_id, max_width));
        Ok(inner.capture_frame.clone())
    }

    fn open_shm_ring(
        &self,
        seat_id: u32,
        capacity_entries: u32,
    ) -> Result<ShmRingReady, BackendError> {
        self.inner
            .lock()
            .shm_calls
            .push((seat_id, capacity_entries));
        Ok(ShmRingReady {
            seat_id,
            shm_descriptor: format!("shm-{seat_id}"),
            ring_bytes: capacity_entries * 64,
            signal_handle: 42,
        })
    }

    fn create_workspace(&self, req: &CreateWorkspace) -> Result<WorkspaceInfo, BackendError> {
        let mut inner = self.inner.lock();
        let workspace_id = inner.next_workspace_id;
        inner.next_workspace_id += 1;
        inner.created_workspaces.push(req.clone());
        let workspace = WorkspaceInfo {
            workspace_id,
            kind: req.kind,
            capabilities: CAP_ALL,
            regions: Vec::new(),
            capture_descriptor: Some(format!("mock-capture-{workspace_id}")),
        };
        inner.workspaces.push(workspace.clone());
        Ok(workspace)
    }

    fn destroy_workspace(&self, workspace_id: u32) -> Result<(), BackendError> {
        let mut inner = self.inner.lock();
        inner
            .workspaces
            .retain(|workspace| workspace.workspace_id != workspace_id);
        inner.destroyed_workspaces.push(workspace_id);
        Ok(())
    }
}

type CursorRecord = (u32, u32, f32, f32, u32);

#[derive(Debug, Default)]
struct RecordingOverlay {
    cursors: Mutex<Vec<CursorRecord>>,
    annotations: Mutex<Vec<(u32, u32)>>,
}

impl RecordingOverlay {
    fn cursors(&self) -> Vec<CursorRecord> {
        self.cursors.lock().clone()
    }

    fn annotations(&self) -> Vec<(u32, u32)> {
        self.annotations.lock().clone()
    }
}

impl OverlaySink for RecordingOverlay {
    fn upsert_seat(&self, _seat_id: u32, _config: &OverlayConfig) {}

    fn update_cursor(&self, seat_id: u32, region_id: u32, x: f32, y: f32, buttons: u32) {
        self.cursors
            .lock()
            .push((seat_id, region_id, x, y, buttons));
    }

    fn update_status(&self, _seat_id: u32, _yielded: bool, _policy_blocked: bool) {}

    fn annotate(&self, annotation: OverlayAnnotation<'_>) {
        self.annotations
            .lock()
            .push((annotation.seat_id, annotation.region_id));
    }

    fn remove_seat(&self, _seat_id: u32) {}

    fn clear_all(&self) {}
}

fn probe(window_id: u64, process: &str, app: &str) -> TargetProbe {
    TargetProbe {
        target: BoundTarget {
            kind: TargetKind::WindowId,
            window_id: Some(window_id),
            pid: Some(42),
            cdp_url: None,
        },
        security: TargetSecurityInfo {
            is_protected_process: false,
            is_elevated_uipi: false,
            is_fullscreen_exclusive: false,
            process_name: process.to_owned(),
            window_title: format!("{process} window"),
            app_id: app.to_owned(),
        },
        suggested_tier: DeliveryTier::SyntheticPointer,
        capabilities: CAP_ALL,
    }
}

fn broker_with(config: BrokerConfig, backend: &Arc<MockBackend>) -> Broker {
    Broker::new(
        config,
        Arc::clone(backend) as Arc<dyn PlatformBackend>,
        Arc::new(NoopOverlaySink),
    )
}

fn connect(
    broker: &mut Broker,
    heartbeat_ms: u32,
    now_ns: u64,
) -> (u32, Vec<mio_core::OutgoingMessage>) {
    let hello = Hello {
        client_name: "test-agent".to_owned(),
        client_pid: 1234,
        requested_caps: CAP_ALL,
        heartbeat_ms,
        auth_token: Vec::new(),
    };
    let (session_id, out) = broker.register_session(1, hello, now_ns);
    (session_id.expect("session registered"), out)
}

fn create_seat(broker: &mut Broker, session_id: u32, flags: u32, now_ns: u64) -> u32 {
    let msg = Message::CreateSeat(CreateSeat {
        workspace_id: 1,
        label: "agent-seat".to_owned(),
        requested_caps: CAP_ALL,
        flags,
        overlay: OverlayConfig::default(),
    });
    let out = broker.handle_message(session_id, 2, msg, now_ns);
    out.iter()
        .find_map(|m| match &m.message {
            Message::SeatCreated(created) => Some(created.seat_id),
            _ => None,
        })
        .expect("seat created")
}

fn bind_window(
    broker: &mut Broker,
    session_id: u32,
    req_seq: u32,
    seat_id: u32,
    key: &[u8],
    mode: LeaseMode,
    now_ns: u64,
) -> Vec<mio_core::OutgoingMessage> {
    let msg = Message::BindTarget(BindTarget {
        seat_id,
        target_kind: TargetKind::WindowId,
        target_ref: key.to_vec(),
        lease_mode: mode,
    });
    broker.handle_message(session_id, req_seq, msg, now_ns)
}

fn acquire_region(
    broker: &mut Broker,
    session_id: u32,
    req_seq: u32,
    seat_id: u32,
    window_id: u64,
    rect: Rect,
    now_ns: u64,
) -> Vec<mio_core::OutgoingMessage> {
    let msg = Message::AcquireRegionLock(AcquireRegionLock {
        seat_id,
        window_id,
        rect,
    });
    broker.handle_message(session_id, req_seq, msg, now_ns)
}

fn submit(
    broker: &mut Broker,
    session_id: u32,
    req_seq: u32,
    seat_id: u32,
    ops: Vec<InputOp>,
    now_ns: u64,
) -> Vec<mio_core::OutgoingMessage> {
    let msg = Message::SubmitFrame(mio_proto::SubmitFrame {
        frame: InputFrame {
            seat_id,
            frame_seq: req_seq,
            ops,
        },
    });
    broker.handle_message(session_id, req_seq, msg, now_ns)
}

fn wire_error(out: &[mio_core::OutgoingMessage]) -> Option<ErrorCode> {
    out.iter().find_map(|m| match &m.message {
        Message::Error(err) => Some(err.error_code),
        _ => None,
    })
}

fn held_key_and_button_ops() -> Vec<InputOp> {
    vec![
        InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0x02,
        },
        InputOp::PointerButton {
            button: MouseButton::Left,
            state: KeyState::Down,
        },
        InputOp::TouchContact {
            contact_id: 7,
            phase: TouchPhase::Down,
            region_id: 1,
            x: 10.0,
            y: 20.0,
            pressure: 500,
        },
    ]
}

fn expected_release_ops() -> Vec<InputOp> {
    vec![
        InputOp::TouchContact {
            contact_id: 7,
            phase: TouchPhase::Cancel,
            region_id: 1,
            x: 10.0,
            y: 20.0,
            pressure: 0,
        },
        InputOp::PointerButton {
            button: MouseButton::Left,
            state: KeyState::Up,
        },
        InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Up,
            modifiers: 0,
        },
    ]
}

#[test]
fn handshake_ping_and_workspace_listing() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, out) = connect(&mut broker, 5000, 10);
    assert_ne!(session_id, 0);
    match &out[0].message {
        Message::HelloAck(ack) => {
            assert_eq!(ack.session_id, session_id);
            assert_eq!(ack.os_kind, OsKind::Windows);
            assert_eq!(ack.granted_caps, CAP_ALL);
            assert_eq!(ack.heartbeat_ms, 5000);
            assert!(!ack.daemon_version.is_empty());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    let pong = broker.handle_message(
        session_id,
        2,
        Message::Ping(mio_proto::Ping { nonce: 42 }),
        20,
    );
    match &pong[0].message {
        Message::Pong(pong) => {
            assert_eq!(pong.nonce, 42);
            assert_eq!(pong.daemon_time_ns, 20);
        }
        other => panic!("unexpected pong: {other:?}"),
    }

    let workspaces = broker.handle_message(session_id, 3, Message::ListWorkspaces, 30);
    match &workspaces[0].message {
        Message::WorkspaceList(list) => {
            assert_eq!(list.workspaces.len(), 1);
            assert_eq!(list.workspaces[0].workspace_id, 1);
        }
        other => panic!("unexpected workspace list: {other:?}"),
    }

    let windows = broker.handle_message(
        session_id,
        4,
        Message::ListWindows(mio_proto::ListWindows { workspace_id: 1 }),
        40,
    );
    match &windows[0].message {
        Message::WindowList(list) => {
            assert_eq!(list.windows.len(), 1);
            assert_eq!(list.windows[0].window_id, 100);
        }
        other => panic!("unexpected window list: {other:?}"),
    }

    let missing = broker.handle_message(
        session_id,
        5,
        Message::ListWindows(mio_proto::ListWindows { workspace_id: 99 }),
        50,
    );
    assert_eq!(wire_error(&missing), Some(ErrorCode::UnknownHandle));
}

#[test]
fn dead_man_release_on_disconnect_and_destroy_seat() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let ack = submit(
        &mut broker,
        session_id,
        10,
        seat_id,
        held_key_and_button_ops(),
        100,
    );
    assert!(matches!(ack[0].message, Message::FrameAck(_)));
    broker.disconnect_session(session_id);
    let releases = backend.releases();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].seat_id, seat_id);
    assert_eq!(releases[0].ops, expected_release_ops());

    let (session_b, _) = connect(&mut broker, 60_000, 0);
    let seat_b = create_seat(&mut broker, session_b, 0, 0);
    let _ = submit(
        &mut broker,
        session_b,
        11,
        seat_b,
        held_key_and_button_ops(),
        200,
    );
    let _ = broker.handle_message(
        session_b,
        12,
        Message::DestroySeat(mio_proto::DestroySeat { seat_id: seat_b }),
        300,
    );
    let releases = backend.releases();
    assert_eq!(releases.len(), 2);
    assert_eq!(releases[1].seat_id, seat_b);
    assert_eq!(releases[1].ops, expected_release_ops());
    let after_destroy = submit(
        &mut broker,
        session_b,
        13,
        seat_b,
        vec![InputOp::KeyEvent {
            usage: 0x05,
            state: KeyState::Down,
            modifiers: 0,
        }],
        400,
    );
    assert_eq!(wire_error(&after_destroy), Some(ErrorCode::UnknownHandle));
}

#[test]
fn dead_man_release_on_human_activity_yield() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let _ = submit(
        &mut broker,
        session_id,
        10,
        seat_id,
        held_key_and_button_ops(),
        100,
    );

    let out = broker.on_human_activity(1, mio_proto::HumanActivityKind::Pointer, 1, 5.0, 6.0, 200);
    assert!(out
        .iter()
        .any(|m| matches!(m.message, Message::HumanActivity(_))));
    let yield_event = out.iter().find_map(|m| match &m.message {
        Message::SeatYield(y) if y.seat_id == seat_id => Some(*y),
        _ => None,
    });
    let yield_event = yield_event.expect("seat yield event");
    assert_eq!(yield_event.reason, mio_proto::YieldReason::HumanPreempt);
    assert_eq!(yield_event.resume_after_ms, 1500);

    let releases = backend.releases();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].ops, expected_release_ops());
    let rejected = submit(
        &mut broker,
        session_id,
        11,
        seat_id,
        vec![InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0,
        }],
        300,
    );
    assert_eq!(wire_error(&rejected), Some(ErrorCode::SeatYielded));
}

#[test]
fn dead_man_release_on_policy_blocked() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"benign", probe(100, "editor.exe", "editor.exe"));
    backend.set_probe(b"protected", {
        let mut p = probe(101, "game.exe", "game.exe");
        p.security.is_protected_process = true;
        p
    });
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let bound = bind_window(
        &mut broker,
        session_id,
        2,
        seat_id,
        b"benign",
        LeaseMode::None,
        10,
    );
    assert!(matches!(bound[0].message, Message::TargetBound(_)));
    let _ = submit(
        &mut broker,
        session_id,
        3,
        seat_id,
        held_key_and_button_ops(),
        20,
    );

    let blocked = bind_window(
        &mut broker,
        session_id,
        4,
        seat_id,
        b"protected",
        LeaseMode::None,
        30,
    );
    let event = blocked.iter().find_map(|m| match &m.message {
        Message::PolicyBlocked(p) => Some(*p),
        _ => None,
    });
    let event = event.expect("policy blocked event");
    assert_eq!(event.seat_id, seat_id);
    assert_eq!(event.window_id, 101);
    assert_eq!(
        event.policy_reason,
        mio_proto::PolicyReason::ProtectedProcess
    );
    assert_eq!(wire_error(&blocked), Some(ErrorCode::PolicyBlocked));
    assert!(blocked
        .iter()
        .all(|m| !matches!(m.message, Message::TargetBound(_))));

    let releases = backend.releases();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].ops, expected_release_ops());

    let rejected = submit(
        &mut broker,
        session_id,
        5,
        seat_id,
        vec![InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0,
        }],
        40,
    );
    assert_eq!(wire_error(&rejected), Some(ErrorCode::PolicyBlocked));
}

#[test]
fn dead_man_release_on_emergency_stop_broadcast() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_a, _) = connect(&mut broker, 60_000, 0);
    let (session_b, _) = connect(&mut broker, 60_000, 0);
    let seat_a = create_seat(&mut broker, session_a, 0, 0);
    let seat_b = create_seat(&mut broker, session_b, 0, 0);
    let _ = submit(
        &mut broker,
        session_a,
        3,
        seat_a,
        vec![InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0,
        }],
        100,
    );
    let _ = submit(
        &mut broker,
        session_b,
        4,
        seat_b,
        vec![InputOp::PointerButton {
            button: MouseButton::Right,
            state: KeyState::Down,
        }],
        100,
    );

    let out = broker.trigger_emergency_stop(200);
    assert_eq!(out.len(), 2);
    assert!(out
        .iter()
        .all(|m| matches!(m.message, Message::EmergencyStop) && m.is_event));
    let recipients: Vec<u32> = out.iter().map(|m| m.session_id).collect();
    assert!(recipients.contains(&session_a));
    assert!(recipients.contains(&session_b));

    let releases = backend.releases();
    assert_eq!(releases.len(), 2);
    let release_a = releases.iter().find(|r| r.seat_id == seat_a).unwrap();
    let release_b = releases.iter().find(|r| r.seat_id == seat_b).unwrap();
    assert_eq!(
        release_a.ops,
        vec![InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Up,
            modifiers: 0,
        }]
    );
    assert_eq!(
        release_b.ops,
        vec![InputOp::PointerButton {
            button: MouseButton::Right,
            state: KeyState::Up,
        }]
    );
}

#[test]
fn dead_man_release_on_heartbeat_timeout() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 1000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let _ = submit(
        &mut broker,
        session_id,
        3,
        seat_id,
        vec![InputOp::KeyEvent {
            usage: 0x06,
            state: KeyState::Down,
            modifiers: 0,
        }],
        0,
    );

    let before = broker.tick(3_000_000_000);
    assert!(before.is_empty());
    let after = broker.tick(3_000_000_001);
    assert!(after.is_empty());
    let releases = backend.releases();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].seat_id, seat_id);
    assert_eq!(
        releases[0].ops,
        vec![InputOp::KeyEvent {
            usage: 0x06,
            state: KeyState::Up,
            modifiers: 0,
        }]
    );
    let ping = broker.handle_message(
        session_id,
        4,
        Message::Ping(mio_proto::Ping { nonce: 1 }),
        3_000_000_002,
    );
    assert!(ping.is_empty());
}

#[test]
fn lease_contention_and_exclusive_preempt_revocation() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"win100", probe(100, "editor.exe", "editor.exe"));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_a, _) = connect(&mut broker, 60_000, 0);
    let (session_b, _) = connect(&mut broker, 60_000, 0);
    let seat_a = create_seat(&mut broker, session_a, 0, 0);
    let seat_b = create_seat(&mut broker, session_b, 0, 0);

    let bound_a = bind_window(
        &mut broker,
        session_a,
        3,
        seat_a,
        b"win100",
        LeaseMode::Exclusive,
        10,
    );
    let lease_a = match &bound_a[0].message {
        Message::TargetBound(bound) => bound.lease_id,
        other => panic!("unexpected: {other:?}"),
    };
    assert_ne!(lease_a, 0);

    let contested = bind_window(
        &mut broker,
        session_b,
        4,
        seat_b,
        b"win100",
        LeaseMode::Exclusive,
        20,
    );
    assert_eq!(wire_error(&contested), Some(ErrorCode::LeaseContested));

    let _ = submit(
        &mut broker,
        session_a,
        5,
        seat_a,
        vec![InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0,
        }],
        30,
    );

    let preempted = bind_window(
        &mut broker,
        session_b,
        6,
        seat_b,
        b"win100",
        LeaseMode::ExclusivePreempt,
        40,
    );
    let yield_event = preempted.iter().find_map(|m| match &m.message {
        Message::SeatYield(y) => Some((m.session_id, *y)),
        _ => None,
    });
    let (victim_session, yield_event) = yield_event.expect("preempted seat yield");
    assert_eq!(victim_session, session_a);
    assert_eq!(yield_event.seat_id, seat_a);
    assert_eq!(yield_event.reason, mio_proto::YieldReason::LeaseRevoked);
    let new_lease = preempted.iter().find_map(|m| match &m.message {
        Message::TargetBound(bound) if bound.seat_id == seat_b => Some(bound.lease_id),
        _ => None,
    });
    assert!(new_lease.is_some_and(|id| id != 0 && id != lease_a));

    let releases = backend.releases();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].seat_id, seat_a);
    assert_eq!(
        releases[0].ops,
        vec![InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Up,
            modifiers: 0,
        }]
    );

    let rejected = submit(
        &mut broker,
        session_a,
        7,
        seat_a,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 1.0,
            y: 1.0,
        }],
        50,
    );
    assert_eq!(wire_error(&rejected), Some(ErrorCode::SeatYielded));
}

#[test]
fn policy_guard_blocks_protected_elevated_fullscreen_and_sensitive_targets() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"protected", {
        let mut p = probe(101, "game.exe", "game.exe");
        p.security.is_protected_process = true;
        p
    });
    backend.set_probe(b"elevated", {
        let mut p = probe(102, "admin.exe", "admin.exe");
        p.security.is_elevated_uipi = true;
        p
    });
    backend.set_probe(b"fullscreen", {
        let mut p = probe(103, "full.exe", "full.exe");
        p.security.is_fullscreen_exclusive = true;
        p
    });
    backend.set_probe(b"password", probe(104, "1Password.exe", "1Password"));
    backend.set_probe(b"userbad", probe(105, "MyBadApp.exe", "mybadapp.exe"));

    let mut policy = PolicyConfig::default();
    policy.add_user_denylist("mybadapp.exe");
    let config = BrokerConfig {
        policy,
        ..BrokerConfig::default()
    };
    let mut broker = broker_with(config, &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let targets: [(&[u8], u64, mio_proto::PolicyReason); 5] = [
        (b"protected", 101, mio_proto::PolicyReason::ProtectedProcess),
        (b"elevated", 102, mio_proto::PolicyReason::ElevatedUipi),
        (
            b"fullscreen",
            103,
            mio_proto::PolicyReason::FullscreenExclusive,
        ),
        (b"password", 104, mio_proto::PolicyReason::SensitiveApp),
        (b"userbad", 105, mio_proto::PolicyReason::UserDenylist),
    ];

    for (index, (key, window_id, expected_reason)) in targets.into_iter().enumerate() {
        let seat_id = create_seat(&mut broker, session_id, 0, 0);
        let req_seq = u32::try_from(10 + index).unwrap();
        let out = bind_window(
            &mut broker,
            session_id,
            req_seq,
            seat_id,
            key,
            LeaseMode::None,
            100,
        );
        let event = out
            .iter()
            .find_map(|m| match &m.message {
                Message::PolicyBlocked(p) => Some(*p),
                _ => None,
            })
            .expect("policy blocked event");
        assert_eq!(event.seat_id, seat_id);
        assert_eq!(event.window_id, window_id);
        assert_eq!(event.policy_reason, expected_reason);
        assert_eq!(wire_error(&out), Some(ErrorCode::PolicyBlocked));
        assert!(out
            .iter()
            .all(|m| !matches!(m.message, Message::TargetBound(_))));
    }
}

#[test]
fn rate_limit_rejects_excess_pointer_frames_and_key_events() {
    let backend = Arc::new(MockBackend::new());
    let config = BrokerConfig {
        rate_limit: RateLimitConfig {
            pointer_frames_per_sec: 2,
            key_events_per_sec: 2,
        },
        ..BrokerConfig::default()
    };
    let mut broker = broker_with(config, &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let pointer = vec![InputOp::PointerMoveRel { dx: 1.0, dy: 0.0 }];

    assert!(matches!(
        submit(&mut broker, session_id, 10, seat_id, pointer.clone(), 100)[0].message,
        Message::FrameAck(_)
    ));
    assert!(matches!(
        submit(&mut broker, session_id, 11, seat_id, pointer.clone(), 100)[0].message,
        Message::FrameAck(_)
    ));
    let limited = submit(&mut broker, session_id, 12, seat_id, pointer, 100);
    assert_eq!(wire_error(&limited), Some(ErrorCode::RateLimited));

    let three_keys = vec![
        InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0,
        };
        3
    ];
    let limited_keys = submit(&mut broker, session_id, 13, seat_id, three_keys, 100);
    assert_eq!(wire_error(&limited_keys), Some(ErrorCode::RateLimited));
    let two_keys = vec![
        InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0,
        };
        2
    ];
    assert!(matches!(
        submit(&mut broker, session_id, 14, seat_id, two_keys, 100)[0].message,
        Message::FrameAck(_)
    ));
    let limited_key = submit(
        &mut broker,
        session_id,
        15,
        seat_id,
        vec![InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0,
        }],
        100,
    );
    assert_eq!(wire_error(&limited_key), Some(ErrorCode::RateLimited));
    assert_eq!(backend.dispatches().len(), 3);
}

#[test]
fn auto_resume_after_human_idle_threshold() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let auto_seat = create_seat(&mut broker, session_id, SEAT_FLAG_AUTO_RESUME, 0);
    let manual_seat = create_seat(&mut broker, session_id, 0, 0);
    let key_down = vec![InputOp::KeyEvent {
        usage: 0x04,
        state: KeyState::Down,
        modifiers: 0,
    }];
    let _ = submit(
        &mut broker,
        session_id,
        10,
        auto_seat,
        key_down.clone(),
        100,
    );
    let _ = submit(&mut broker, session_id, 11, manual_seat, key_down, 100);

    let t0 = 1_000_000_000u64;
    let yielded =
        broker.on_human_activity(1, mio_proto::HumanActivityKind::Pointer, 1, 10.0, 10.0, t0);
    assert_eq!(
        yielded
            .iter()
            .filter(|m| matches!(m.message, Message::SeatYield(_)))
            .count(),
        2
    );

    let early = broker.tick(t0 + 1_000_000_000);
    assert!(early
        .iter()
        .all(|m| !matches!(m.message, Message::SeatResume(_))));

    let resumed = broker.tick(t0 + 1_500_000_000);
    let resume_ids: Vec<u32> = resumed
        .iter()
        .filter_map(|m| match &m.message {
            Message::SeatResume(resume) => Some(resume.seat_id),
            _ => None,
        })
        .collect();
    assert_eq!(resume_ids, vec![auto_seat]);

    let ack = submit(
        &mut broker,
        session_id,
        12,
        auto_seat,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 5.0,
            y: 6.0,
        }],
        t0 + 1_500_000_000,
    );
    assert!(matches!(ack[0].message, Message::FrameAck(_)));
    let manual_rejected = submit(
        &mut broker,
        session_id,
        13,
        manual_seat,
        vec![InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0,
        }],
        t0 + 1_500_000_000,
    );
    assert_eq!(wire_error(&manual_rejected), Some(ErrorCode::SeatYielded));
}

#[test]
fn audit_log_redacts_text_and_keystrokes() {
    let backend = Arc::new(MockBackend::new());
    let config = BrokerConfig {
        privacy_redact: true,
        audit_capacity: 8,
        ..BrokerConfig::default()
    };
    let mut broker = broker_with(config, &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let secret = "correct-horse-battery-staple";
    let out = submit(
        &mut broker,
        session_id,
        10,
        seat_id,
        vec![
            InputOp::TextCommit {
                text: secret.to_owned(),
                mode: TextCommitMode::Append,
            },
            InputOp::KeyEvent {
                usage: 0x1E,
                state: KeyState::Down,
                modifiers: 0,
            },
        ],
        500,
    );
    assert!(matches!(out[0].message, Message::FrameAck(_)));
    let entries = broker.audit_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].seat_id, seat_id);
    assert!(!entries[0].op_summary.contains(secret));
    assert!(entries[0].op_summary.contains("TextCommit(redacted)"));
    assert!(entries[0].op_summary.contains("KeyEvent(redacted)"));
}

#[test]
fn point_probe_policy_block_on_unbound_submit() {
    let backend = Arc::new(MockBackend::new());
    let mut locked = probe(200, "LogonUI.exe", "logonui.exe");
    locked.security.is_fullscreen_exclusive = true;
    locked.security.is_protected_process = true;
    backend.set_point_probe(Some(locked));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let out = submit(
        &mut broker,
        session_id,
        10,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 100.0,
            y: 200.0,
        }],
        500,
    );
    assert_eq!(wire_error(&out), Some(ErrorCode::PolicyBlocked));
    assert!(out
        .iter()
        .any(|m| matches!(m.message, Message::PolicyBlocked(_))));
    assert!(backend.dispatches().is_empty());
}

#[test]
fn seat_destroyed_hook_called_on_destroy_and_disconnect() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);

    let explicit_seat = create_seat(&mut broker, session_id, 0, 0);
    let out = broker.handle_message(
        session_id,
        3,
        Message::DestroySeat(mio_proto::DestroySeat {
            seat_id: explicit_seat,
        }),
        100,
    );
    assert!(out.is_empty());
    assert_eq!(backend.destroyed_seats(), vec![explicit_seat]);

    let abrupt_seat = create_seat(&mut broker, session_id, 0, 100);
    let out = broker.disconnect_session(session_id);
    assert!(out.is_empty());
    assert_eq!(backend.destroyed_seats(), vec![explicit_seat, abrupt_seat]);
}

#[test]
fn inspect_window_allowed_returns_element_tree_with_clamped_limits() {
    let backend = Arc::new(MockBackend::new());
    let allowed = probe(100, "benign.exe", "benign.exe");
    backend.set_probe(&100u64.to_le_bytes(), allowed);
    let element = UiElementInfo {
        automation_id: "okButton".to_owned(),
        name: "OK".to_owned(),
        control_type: "Button".to_owned(),
        bounds: Rect {
            x: 10,
            y: 20,
            width: 80,
            height: 24,
        },
        patterns: mio_proto::UI_PATTERN_INVOKE,
        depth: 1,
    };
    backend.set_inspect_elements(vec![element.clone()]);
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);

    let out = broker.handle_message(
        session_id,
        10,
        Message::InspectWindow(mio_proto::InspectWindow {
            workspace_id: 1,
            window_id: 100,
            max_depth: 0,
            max_elements: 0,
        }),
        100,
    );
    let tree = out
        .iter()
        .find_map(|m| match &m.message {
            Message::ElementTree(tree) => Some(tree.clone()),
            _ => None,
        })
        .expect("element tree response");
    assert_eq!(tree.window_id, 100);
    assert_eq!(tree.elements, vec![element]);
    assert_eq!(backend.inspect_calls(), vec![(1, 100, 4, 64)]);

    let out = broker.handle_message(
        session_id,
        11,
        Message::InspectWindow(mio_proto::InspectWindow {
            workspace_id: 1,
            window_id: 100,
            max_depth: 99,
            max_elements: 9000,
        }),
        100,
    );
    assert!(matches!(out[0].message, Message::ElementTree(_)));
    assert_eq!(
        backend.inspect_calls(),
        vec![
            (1, 100, 4, 64),
            (
                1,
                100,
                mio_proto::MAX_INSPECT_DEPTH,
                mio_proto::MAX_INSPECT_ELEMENTS
            )
        ]
    );
}

#[test]
fn inspect_window_blocked_by_policy_never_calls_backend_inspect() {
    let backend = Arc::new(MockBackend::new());
    let blocked = probe(100, "1password.exe", "1password");
    backend.set_probe(&100u64.to_le_bytes(), blocked);
    backend.set_inspect_elements(vec![UiElementInfo {
        automation_id: "secret".to_owned(),
        name: "Password".to_owned(),
        control_type: "Edit".to_owned(),
        bounds: Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 20,
        },
        patterns: mio_proto::UI_PATTERN_VALUE,
        depth: 1,
    }]);
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);

    let out = broker.handle_message(
        session_id,
        10,
        Message::InspectWindow(mio_proto::InspectWindow {
            workspace_id: 1,
            window_id: 100,
            max_depth: 4,
            max_elements: 64,
        }),
        100,
    );
    assert_eq!(wire_error(&out), Some(ErrorCode::PolicyBlocked));
    assert!(out
        .iter()
        .all(|m| !matches!(m.message, Message::ElementTree(_))));
    assert!(backend.inspect_calls().is_empty());
}

#[test]
fn topology_changed_broadcasts_to_all_sessions_in_order() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (first_session, _) = connect(&mut broker, 60_000, 0);
    let (second_session, _) = connect(&mut broker, 60_000, 0);
    let regions = vec![Region {
        region_id: 2,
        x: 0,
        y: 0,
        width: 2560,
        height: 1440,
        scale_x_fp16: 0x0001_0000,
        scale_y_fp16: 0x0001_0000,
        refresh_mhz: 144_000,
        flags: 0x1,
        name: "DISPLAY-2".to_owned(),
    }];
    backend.set_refreshed_regions(Some(regions.clone()));

    let events = broker.on_topology_changed(1);
    let ids: Vec<u32> = events.iter().map(|m| m.session_id).collect();
    assert_eq!(ids, vec![first_session, second_session]);
    assert!(events.iter().all(|m| m.is_event));
    for event in events {
        match event.message {
            Message::WorkspaceTopologyChanged(changed) => {
                assert_eq!(changed.workspace_id, 1);
                assert_eq!(changed.regions, regions);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    backend.set_refreshed_regions(None);
    assert!(broker.on_topology_changed(1).is_empty());
}

#[test]
fn auth_token_accepts_matching_and_rejects_mismatch() {
    let backend = Arc::new(MockBackend::new());
    let config = BrokerConfig {
        expected_auth_token: Some(b"correct-token".to_vec()),
        ..BrokerConfig::default()
    };
    let mut broker = broker_with(config, &backend);
    for token in [b"wrong-token".as_slice(), b"correct-toke".as_slice()] {
        let hello = Hello {
            client_name: "test-agent".to_owned(),
            client_pid: 1234,
            requested_caps: CAP_ALL,
            heartbeat_ms: 1000,
            auth_token: token.to_vec(),
        };
        let (session_id, out) = broker.register_session(9, hello, 10);
        assert_eq!(session_id, None);
        assert_eq!(wire_error(&out), Some(ErrorCode::Unauthorized));
        match &out[0].message {
            Message::Error(err) => {
                assert_eq!(err.ref_seq_id, 9);
                assert_eq!(err.seat_id, mio_proto::INVALID_ID);
            }
            other => panic!("unexpected auth failure: {other:?}"),
        }
    }
    assert_eq!(broker.session_count(), 0);

    let hello = Hello {
        client_name: "test-agent".to_owned(),
        client_pid: 1234,
        requested_caps: CAP_ALL,
        heartbeat_ms: 1000,
        auth_token: b"correct-token".to_vec(),
    };
    let (session_id, out) = broker.register_session(10, hello, 20);
    let session_id = session_id.expect("authorized session");
    assert!(matches!(out[0].message, Message::HelloAck(_)));
    assert_eq!(broker.session_count(), 1);
    let pong = broker.handle_message(
        session_id,
        11,
        Message::Ping(mio_proto::Ping { nonce: 5 }),
        30,
    );
    assert!(matches!(pong[0].message, Message::Pong(_)));
}

#[test]
fn policy_blocked_recovers_when_pointer_moves_to_benign_destination() {
    let backend = Arc::new(MockBackend::new());
    let mut locked = probe(200, "LogonUI.exe", "logonui.exe");
    locked.security.is_protected_process = true;
    backend.set_point_probe(Some(locked));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);

    let blocked = submit(
        &mut broker,
        session_id,
        10,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 10.0,
            y: 10.0,
        }],
        100,
    );
    assert_eq!(wire_error(&blocked), Some(ErrorCode::PolicyBlocked));
    assert_eq!(broker.active_seat_count(), 0);

    let still_blocked = submit(
        &mut broker,
        session_id,
        11,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 20.0,
            y: 20.0,
        }],
        110,
    );
    assert_eq!(wire_error(&still_blocked), Some(ErrorCode::PolicyBlocked));
    assert_eq!(broker.active_seat_count(), 0);

    backend.set_point_probe(None);
    let recovered = submit(
        &mut broker,
        session_id,
        12,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 300.0,
            y: 400.0,
        }],
        120,
    );
    assert!(matches!(recovered[0].message, Message::FrameAck(_)));
    assert_eq!(broker.active_seat_count(), 1);
    assert_eq!(backend.dispatches().len(), 1);
}

#[test]
fn resume_emergency_stop_resumes_yielded_seats_and_emits_seat_resume() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let moved = submit(
        &mut broker,
        session_id,
        10,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 5.0,
            y: 6.0,
        }],
        100,
    );
    assert!(matches!(moved[0].message, Message::FrameAck(_)));

    let stopped = broker.trigger_emergency_stop(200);
    assert!(stopped
        .iter()
        .all(|m| matches!(m.message, Message::EmergencyStop)));
    assert!(broker.is_emergency_stopped());
    assert_eq!(broker.active_seat_count(), 0);

    let resumed = broker.handle_message(session_id, 11, Message::ResumeEmergencyStop, 300);
    assert!(!broker.is_emergency_stopped());
    assert_eq!(broker.active_seat_count(), 1);
    let event = resumed
        .iter()
        .find_map(|m| match &m.message {
            Message::SeatResume(resume) => Some((m.session_id, *resume)),
            _ => None,
        })
        .expect("seat resume event");
    assert_eq!(event.0, session_id);
    assert_eq!(event.1.seat_id, seat_id);
    assert!(resumed.iter().all(|m| m.is_event));

    let ack = submit(
        &mut broker,
        session_id,
        12,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 7.0,
            y: 8.0,
        }],
        400,
    );
    assert!(matches!(ack[0].message, Message::FrameAck(_)));
}

#[test]
fn frame_ack_latency_and_delivery_tier_changed_before_ack() {
    let backend = Arc::new(MockBackend::new());
    backend.set_dispatch_result(Some(DeliveryTier::SemanticDirect), 4321);
    let overlay = Arc::new(RecordingOverlay::default());
    let mut broker = Broker::new(
        BrokerConfig::default(),
        Arc::clone(&backend) as Arc<dyn PlatformBackend>,
        Arc::clone(&overlay) as Arc<dyn OverlaySink>,
    );
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);
    let out = submit(
        &mut broker,
        session_id,
        10,
        seat_id,
        vec![
            InputOp::PointerMoveAbs {
                region_id: 1,
                x: 25.0,
                y: 35.0,
            },
            InputOp::OverlayAnnotate {
                kind: AnnotationKind::Label,
                x: 1.0,
                y: 2.0,
                w: 3.0,
                h: 4.0,
                ttl_ms: 500,
                text: "hi".to_owned(),
            },
        ],
        100,
    );
    assert_eq!(out.len(), 2);
    assert!(out[0].is_event);
    let event = match &out[0].message {
        Message::DeliveryTierChanged(event) => *event,
        other => panic!("expected tier change event, got {other:?}"),
    };
    assert_eq!(event.seat_id, seat_id);
    assert_eq!(event.window_id, 0);
    assert_eq!(event.new_tier, DeliveryTier::SemanticDirect);
    assert_eq!(event.reason, mio_proto::TierChangeReason::FallbackActivated);
    let ack = match &out[1].message {
        Message::FrameAck(ack) => *ack,
        other => panic!("expected frame ack, got {other:?}"),
    };
    assert_eq!(ack.latency_us, 4321);
    assert_eq!(ack.applied_tier, DeliveryTier::SemanticDirect);
    assert_eq!(
        overlay.cursors().last().copied(),
        Some((seat_id, 1, 25.0, 35.0, 0))
    );
    assert_eq!(overlay.annotations(), vec![(seat_id, 1)]);

    let second = submit(
        &mut broker,
        session_id,
        11,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 30.0,
            y: 40.0,
        }],
        200,
    );
    assert_eq!(second.len(), 1);
    assert!(matches!(second[0].message, Message::FrameAck(_)));
}

#[test]
fn capture_target_is_policy_gated_and_routed() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(
        &100u64.to_le_bytes(),
        probe(100, "editor.exe", "editor.exe"),
    );
    backend.set_probe(
        &101u64.to_le_bytes(),
        probe(101, "1Password.exe", "1Password"),
    );
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);

    let allowed = broker.handle_message(
        session_id,
        10,
        Message::CaptureTarget(CaptureTarget {
            workspace_id: 1,
            window_id: 100,
            region_id: 1,
            max_width: 640,
        }),
        100,
    );
    let frame = allowed
        .iter()
        .find_map(|m| match &m.message {
            Message::CaptureFrame(frame) => Some(frame.clone()),
            _ => None,
        })
        .expect("capture frame");
    assert_eq!(frame.width, 64);
    assert_eq!(frame.height, 48);
    assert_eq!(frame.mime_type, "image/png");
    assert_eq!(backend.capture_calls(), vec![(1, 100, 1, 640)]);

    let rejected = broker.handle_message(
        session_id,
        11,
        Message::CaptureTarget(CaptureTarget {
            workspace_id: 1,
            window_id: 101,
            region_id: 0,
            max_width: 0,
        }),
        110,
    );
    assert_eq!(wire_error(&rejected), Some(ErrorCode::PolicyBlocked));
    assert!(rejected
        .iter()
        .all(|m| !matches!(m.message, Message::CaptureFrame(_))));
    assert_eq!(backend.capture_calls().len(), 1);

    let region = broker.handle_message(
        session_id,
        12,
        Message::CaptureTarget(CaptureTarget {
            workspace_id: 1,
            window_id: 0,
            region_id: 1,
            max_width: 0,
        }),
        120,
    );
    assert!(matches!(region[0].message, Message::CaptureFrame(_)));
    assert_eq!(
        backend.capture_calls(),
        vec![(1, 100, 1, 640), (1, 0, 1, 0)]
    );
}

#[test]
fn open_shm_ring_and_workspace_lifecycle_routing() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let (other_session, _) = connect(&mut broker, 60_000, 0);
    let seat_id = create_seat(&mut broker, session_id, 0, 0);

    let denied = broker.handle_message(
        other_session,
        5,
        Message::OpenShmRing(OpenShmRing {
            seat_id,
            capacity_entries: 0,
        }),
        10,
    );
    assert_eq!(wire_error(&denied), Some(ErrorCode::UnknownHandle));
    assert!(backend.shm_calls().is_empty());

    let default_out = broker.handle_message(
        session_id,
        10,
        Message::OpenShmRing(OpenShmRing {
            seat_id,
            capacity_entries: 0,
        }),
        20,
    );
    let ready = match &default_out[0].message {
        Message::ShmRingReady(ready) => ready.clone(),
        other => panic!("expected shm ring ready, got {other:?}"),
    };
    assert_eq!(ready.seat_id, seat_id);
    assert_eq!(ready.shm_descriptor, format!("shm-{seat_id}"));
    assert_eq!(ready.ring_bytes, DEFAULT_SHM_CAPACITY * 64);
    assert_eq!(backend.shm_calls(), vec![(seat_id, DEFAULT_SHM_CAPACITY)]);

    let _ = broker.handle_message(
        session_id,
        11,
        Message::OpenShmRing(OpenShmRing {
            seat_id,
            capacity_entries: 300,
        }),
        30,
    );
    let _ = broker.handle_message(
        session_id,
        12,
        Message::OpenShmRing(OpenShmRing {
            seat_id,
            capacity_entries: 9999,
        }),
        40,
    );
    assert_eq!(
        backend.shm_calls(),
        vec![
            (seat_id, DEFAULT_SHM_CAPACITY),
            (seat_id, 512),
            (seat_id, MAX_SHM_CAPACITY)
        ]
    );

    let req = CreateWorkspace {
        kind: WorkspaceKind::IsolatedVisual,
        width: 1280,
        height: 720,
        scale_fp16: 0x0001_0000,
        label: "iso".to_owned(),
    };
    let created = broker.handle_message(session_id, 20, Message::CreateWorkspace(req.clone()), 50);
    let workspace = created
        .iter()
        .find_map(|m| match &m.message {
            Message::WorkspaceCreated(created) => Some(created.workspace.clone()),
            _ => None,
        })
        .expect("workspace created");
    assert_eq!(workspace.workspace_id, 2);
    assert_eq!(workspace.kind, WorkspaceKind::IsolatedVisual);
    assert_eq!(backend.created_workspaces(), vec![req]);

    let shared = broker.handle_message(
        session_id,
        21,
        Message::DestroyWorkspace(DestroyWorkspace {
            workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
        }),
        60,
    );
    assert_eq!(wire_error(&shared), Some(ErrorCode::InvalidPayload));
    assert!(backend.destroyed_workspaces().is_empty());

    let destroyed = broker.handle_message(
        session_id,
        22,
        Message::DestroyWorkspace(DestroyWorkspace { workspace_id: 2 }),
        70,
    );
    assert!(destroyed.is_empty());
    assert_eq!(backend.destroyed_workspaces(), vec![2]);
}

#[test]
fn atomic_transfer_lease_hands_exclusive_window_between_seats() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"win100", probe(100, "editor.exe", "editor.exe"));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_a, _) = connect(&mut broker, 60_000, 0);
    let (session_b, _) = connect(&mut broker, 60_000, 0);
    let (session_c, _) = connect(&mut broker, 60_000, 0);
    let seat_a = create_seat(&mut broker, session_a, 0, 0);
    let seat_b = create_seat(&mut broker, session_b, 0, 0);
    let seat_c = create_seat(&mut broker, session_c, 0, 0);

    let bound_a = bind_window(
        &mut broker,
        session_a,
        3,
        seat_a,
        b"win100",
        LeaseMode::Exclusive,
        10,
    );
    let lease_a = match &bound_a[0].message {
        Message::TargetBound(bound) => bound.lease_id,
        other => panic!("unexpected: {other:?}"),
    };
    assert_ne!(lease_a, 0);

    let transferred = broker.handle_message(
        session_a,
        4,
        Message::TransferLease(TransferLease {
            from_seat_id: seat_a,
            to_seat_id: seat_b,
            window_id: 100,
        }),
        20,
    );
    let bound_b = transferred
        .iter()
        .find_map(|m| match &m.message {
            Message::TargetBound(bound) if bound.seat_id == seat_b => Some(*bound),
            _ => None,
        })
        .expect("transfer target bound");
    assert_ne!(bound_b.lease_id, 0);
    assert_ne!(bound_b.lease_id, lease_a);

    let denied_a = submit(
        &mut broker,
        session_a,
        5,
        seat_a,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 10.0,
            y: 10.0,
        }],
        30,
    );
    assert_eq!(wire_error(&denied_a), Some(ErrorCode::LeaseContested));

    let allowed_b = submit(
        &mut broker,
        session_b,
        6,
        seat_b,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 10.0,
            y: 10.0,
        }],
        40,
    );
    assert_eq!(wire_error(&allowed_b), None);
    assert!(allowed_b
        .iter()
        .any(|m| matches!(m.message, Message::FrameAck(_))));

    let contested_c = bind_window(
        &mut broker,
        session_c,
        7,
        seat_c,
        b"win100",
        LeaseMode::Exclusive,
        50,
    );
    assert_eq!(wire_error(&contested_c), Some(ErrorCode::LeaseContested));
}

#[test]
fn region_locks_partition_window_and_release_on_empty_and_destroy() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"win100", probe(100, "editor.exe", "editor.exe"));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_a, _) = connect(&mut broker, 60_000, 0);
    let (session_b, _) = connect(&mut broker, 60_000, 0);
    let seat_a = create_seat(&mut broker, session_a, 0, 0);
    let seat_b = create_seat(&mut broker, session_b, 0, 0);
    let _ = bind_window(
        &mut broker,
        session_a,
        3,
        seat_a,
        b"win100",
        LeaseMode::None,
        10,
    );
    let _ = bind_window(
        &mut broker,
        session_b,
        4,
        seat_b,
        b"win100",
        LeaseMode::None,
        10,
    );

    let left = Rect {
        x: 0,
        y: 0,
        width: 400,
        height: 600,
    };
    let right = Rect {
        x: 400,
        y: 0,
        width: 400,
        height: 600,
    };
    let ack = |out: &[mio_core::OutgoingMessage]| match out[0].message {
        Message::RegionLockAck(RegionLockAck { lock_id, .. }) => lock_id,
        _ => panic!("expected RegionLockAck"),
    };
    let lock_a = ack(&acquire_region(
        &mut broker,
        session_a,
        5,
        seat_a,
        100,
        left,
        20,
    ));
    let lock_b = ack(&acquire_region(
        &mut broker,
        session_b,
        6,
        seat_b,
        100,
        right,
        20,
    ));
    assert_ne!(lock_a, 0);
    assert_ne!(lock_b, 0);
    assert_ne!(lock_a, lock_b);

    let overlap = acquire_region(
        &mut broker,
        session_b,
        7,
        seat_b,
        100,
        Rect {
            x: 350,
            y: 0,
            width: 200,
            height: 600,
        },
        30,
    );
    assert_eq!(wire_error(&overlap), Some(ErrorCode::LeaseContested));

    let move_b = submit(
        &mut broker,
        session_b,
        8,
        seat_b,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 450.0,
            y: 50.0,
        }],
        40,
    );
    assert_eq!(wire_error(&move_b), None);
    let cross_a = submit(
        &mut broker,
        session_a,
        9,
        seat_a,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 450.0,
            y: 50.0,
        }],
        50,
    );
    assert_eq!(wire_error(&cross_a), Some(ErrorCode::LeaseContested));
    let own_a = submit(
        &mut broker,
        session_a,
        10,
        seat_a,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 50.0,
            y: 50.0,
        }],
        60,
    );
    assert_eq!(wire_error(&own_a), None);

    let released = acquire_region(&mut broker, session_b, 11, seat_b, 100, Rect::default(), 70);
    assert_eq!(ack(&released), 0);
    let lock_a_right = ack(&acquire_region(
        &mut broker,
        session_a,
        12,
        seat_a,
        100,
        right,
        80,
    ));
    assert_ne!(lock_a_right, 0);

    let denied_button = submit(
        &mut broker,
        session_b,
        13,
        seat_b,
        vec![InputOp::PointerButton {
            button: MouseButton::Left,
            state: KeyState::Down,
        }],
        90,
    );
    assert_eq!(wire_error(&denied_button), Some(ErrorCode::LeaseContested));

    let destroyed = broker.handle_message(
        session_a,
        14,
        Message::DestroySeat(DestroySeat { seat_id: seat_a }),
        100,
    );
    assert!(destroyed.is_empty());
    let lock_b_again = ack(&acquire_region(
        &mut broker,
        session_b,
        15,
        seat_b,
        100,
        right,
        110,
    ));
    assert_ne!(lock_b_again, 0);
}

#[test]
fn emergency_stop_blocks_new_seats_and_bind_target() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"win100", probe(100, "editor.exe", "editor.exe"));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);

    let _ = broker.trigger_emergency_stop(10);

    let seat_id = create_seat(&mut broker, session_id, 0, 20);
    let denied = submit(
        &mut broker,
        session_id,
        3,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 10.0,
            y: 10.0,
        }],
        30,
    );
    assert_eq!(wire_error(&denied), Some(ErrorCode::SeatYielded));

    let bound = bind_window(
        &mut broker,
        session_id,
        4,
        seat_id,
        b"win100",
        LeaseMode::Exclusive,
        40,
    );
    assert_eq!(wire_error(&bound), None);

    let still_denied = submit(
        &mut broker,
        session_id,
        5,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 15.0,
            y: 15.0,
        }],
        50,
    );
    assert_eq!(wire_error(&still_denied), Some(ErrorCode::SeatYielded));

    let _ = broker.reset_emergency_stop();
    let allowed = submit(
        &mut broker,
        session_id,
        6,
        seat_id,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 20.0,
            y: 20.0,
        }],
        60,
    );
    assert_eq!(wire_error(&allowed), None);
}

#[test]
fn rebind_preserves_base_caps_and_releases_previous_window_lease() {
    let backend = Arc::new(MockBackend::new());
    let mut narrow = probe(100, "editor.exe", "editor.exe");
    narrow.capabilities = CAP_POINTER_ABS;
    let full = probe(200, "editor.exe", "editor.exe");
    backend.set_probe(b"narrow", narrow);
    backend.set_probe(b"full", full);

    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_a, _) = connect(&mut broker, 60_000, 0);
    let (session_b, _) = connect(&mut broker, 60_000, 0);
    let seat_a = create_seat(&mut broker, session_a, 0, 0);
    let seat_b = create_seat(&mut broker, session_b, 0, 0);

    let bound_narrow = bind_window(
        &mut broker,
        session_a,
        3,
        seat_a,
        b"narrow",
        LeaseMode::Exclusive,
        10,
    );
    match &bound_narrow[0].message {
        Message::TargetBound(bound) => assert_eq!(bound.granted_caps, CAP_POINTER_ABS),
        other => panic!("unexpected: {other:?}"),
    }

    // Rebind seat_a to full-capability window 200; must regain full base caps
    // and release its exclusive lease on window 100.
    let bound_full = bind_window(
        &mut broker,
        session_a,
        4,
        seat_a,
        b"full",
        LeaseMode::Exclusive,
        20,
    );
    match &bound_full[0].message {
        Message::TargetBound(bound) => assert_eq!(bound.granted_caps, CAP_ALL),
        other => panic!("unexpected: {other:?}"),
    }

    // Seat B can now acquire exclusive lease on window 100 without conflict.
    let bound_b = bind_window(
        &mut broker,
        session_b,
        5,
        seat_b,
        b"narrow",
        LeaseMode::Exclusive,
        30,
    );
    assert_eq!(wire_error(&bound_b), None);

    // Unbinding seat_a (TargetKind::None) must release its lease on window 200.
    let unbind = broker.handle_message(
        session_a,
        6,
        Message::BindTarget(BindTarget {
            seat_id: seat_a,
            target_kind: TargetKind::None,
            target_ref: Vec::new(),
            lease_mode: LeaseMode::None,
        }),
        40,
    );
    assert_eq!(wire_error(&unbind), None);

    let bound_b_full = bind_window(
        &mut broker,
        session_b,
        7,
        seat_b,
        b"full",
        LeaseMode::Exclusive,
        50,
    );
    assert_eq!(wire_error(&bound_b_full), None);
}

#[test]
fn shared_read_only_blocks_exclusive_and_is_evicted_by_preempt() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"win100", probe(100, "editor.exe", "editor.exe"));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_a, _) = connect(&mut broker, 60_000, 0);
    let (session_b, _) = connect(&mut broker, 60_000, 0);
    let seat_a = create_seat(&mut broker, session_a, 0, 0);
    let seat_b = create_seat(&mut broker, session_b, 0, 0);

    let shared_a = bind_window(
        &mut broker,
        session_a,
        3,
        seat_a,
        b"win100",
        LeaseMode::SharedReadOnly,
        10,
    );
    assert_eq!(wire_error(&shared_a), None);

    let blocked_b = bind_window(
        &mut broker,
        session_b,
        4,
        seat_b,
        b"win100",
        LeaseMode::Exclusive,
        20,
    );
    assert_eq!(wire_error(&blocked_b), Some(ErrorCode::LeaseContested));

    let preempt_b = bind_window(
        &mut broker,
        session_b,
        5,
        seat_b,
        b"win100",
        LeaseMode::ExclusivePreempt,
        30,
    );
    assert_eq!(wire_error(&preempt_b), None);
    assert!(preempt_b.iter().any(|msg| matches!(
        msg.message,
        Message::SeatYield(mio_proto::SeatYield {
            seat_id,
            reason: mio_proto::YieldReason::LeaseRevoked,
            ..
        }) if seat_id == seat_a
    )));
}

#[test]
fn conflicting_serialized_and_concurrent_seat_flags_are_rejected() {
    let backend = Arc::new(MockBackend::new());
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);
    let out = broker.handle_message(
        session_id,
        2,
        Message::CreateSeat(CreateSeat {
            workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
            label: "conflicting".to_owned(),
            requested_caps: CAP_ALL,
            flags: SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK | SEAT_FLAG_REQUIRE_CONCURRENT_FOCUS,
            overlay: OverlayConfig::default(),
        }),
        10,
    );
    assert_eq!(wire_error(&out), Some(ErrorCode::InvalidPayload));
}

#[test]
fn region_access_tracks_pointer_move_rel_and_button_in_single_frame() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"win100", probe(100, "editor.exe", "editor.exe"));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_a, _) = connect(&mut broker, 60_000, 0);
    let (session_b, _) = connect(&mut broker, 60_000, 0);
    let seat_a = create_seat(&mut broker, session_a, 0, 0);
    let seat_b = create_seat(&mut broker, session_b, 0, 0);

    let _ = bind_window(
        &mut broker,
        session_a,
        3,
        seat_a,
        b"win100",
        LeaseMode::None,
        10,
    );
    let _ = bind_window(
        &mut broker,
        session_b,
        4,
        seat_b,
        b"win100",
        LeaseMode::None,
        10,
    );

    // Seat A locks x in [100, 200), y in [0, 200).
    let lock = acquire_region(
        &mut broker,
        session_a,
        5,
        seat_a,
        100,
        Rect {
            x: 100,
            y: 0,
            width: 100,
            height: 200,
        },
        20,
    );
    assert_eq!(wire_error(&lock), None);

    // Move Seat B to (50, 50) outside Seat A's lock.
    let ok_move = submit(
        &mut broker,
        session_b,
        6,
        seat_b,
        vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: 50.0,
            y: 50.0,
        }],
        30,
    );
    assert_eq!(wire_error(&ok_move), None);

    // Relative move by (+80, 0) lands at (130, 50) inside Seat A's lock,
    // followed by a button press in the same atomic frame: must be rejected.
    let rel_into_lock = submit(
        &mut broker,
        session_b,
        7,
        seat_b,
        vec![
            InputOp::PointerMoveRel { dx: 80.0, dy: 0.0 },
            InputOp::PointerButton {
                button: MouseButton::Left,
                state: KeyState::Down,
            },
        ],
        40,
    );
    assert_eq!(wire_error(&rel_into_lock), Some(ErrorCode::LeaseContested));
}

#[test]
fn transfer_lease_rejects_cross_workspace_and_flushes_recipient_old_target() {
    let backend = Arc::new(MockBackend::new());
    backend.set_probe(b"win100", probe(100, "editor.exe", "editor.exe"));
    backend.set_probe(b"win200", probe(200, "browser.exe", "browser.exe"));
    let mut broker = broker_with(BrokerConfig::default(), &backend);
    let (session_id, _) = connect(&mut broker, 60_000, 0);

    // Creating a second SharedDesktop workspace must be rejected.
    let bad_shared = broker.handle_message(
        session_id,
        1,
        Message::CreateWorkspace(CreateWorkspace {
            kind: WorkspaceKind::SharedDesktop,
            width: 1280,
            height: 720,
            scale_fp16: 65_536,
            label: "dup-shared".to_owned(),
        }),
        2,
    );
    assert_eq!(wire_error(&bad_shared), Some(ErrorCode::InvalidPayload));

    // Provision a second isolated workspace.
    let created = broker.handle_message(
        session_id,
        2,
        Message::CreateWorkspace(CreateWorkspace {
            kind: WorkspaceKind::IsolatedSession,
            width: 1280,
            height: 720,
            scale_fp16: 65_536,
            label: "iso".to_owned(),
        }),
        5,
    );
    let iso_ws = created
        .iter()
        .find_map(|m| match &m.message {
            Message::WorkspaceCreated(ws) => Some(ws.workspace.workspace_id),
            _ => None,
        })
        .expect("isolated workspace created");

    let seat_shared = create_seat(&mut broker, session_id, 0, 10);
    let seat_other_shared = create_seat(&mut broker, session_id, 0, 10);
    let iso_seat_out = broker.handle_message(
        session_id,
        3,
        Message::CreateSeat(CreateSeat {
            workspace_id: iso_ws,
            label: "iso-seat".to_owned(),
            requested_caps: CAP_ALL,
            flags: 0,
            overlay: OverlayConfig::default(),
        }),
        10,
    );
    let seat_iso = iso_seat_out
        .iter()
        .find_map(|m| match &m.message {
            Message::SeatCreated(s) => Some(s.seat_id),
            _ => None,
        })
        .expect("iso seat");

    let _ = bind_window(
        &mut broker,
        session_id,
        4,
        seat_shared,
        b"win100",
        LeaseMode::Exclusive,
        15,
    );
    let cross_ws = broker.handle_message(
        session_id,
        5,
        Message::TransferLease(TransferLease {
            from_seat_id: seat_shared,
            to_seat_id: seat_iso,
            window_id: 100,
        }),
        20,
    );
    assert_eq!(wire_error(&cross_ws), Some(ErrorCode::InvalidPayload));

    // Bind recipient to win200 and hold a button down; transferring win100 to it
    // must flush dead-man release on win200 before rebinding it to win100.
    let _ = bind_window(
        &mut broker,
        session_id,
        6,
        seat_other_shared,
        b"win200",
        LeaseMode::Exclusive,
        25,
    );
    let _ = submit(
        &mut broker,
        session_id,
        7,
        seat_other_shared,
        vec![InputOp::PointerButton {
            button: MouseButton::Left,
            state: KeyState::Down,
        }],
        30,
    );
    let transferred = broker.handle_message(
        session_id,
        8,
        Message::TransferLease(TransferLease {
            from_seat_id: seat_shared,
            to_seat_id: seat_other_shared,
            window_id: 100,
        }),
        35,
    );
    assert_eq!(wire_error(&transferred), None);
    let releases = backend.releases();
    assert!(releases
        .iter()
        .any(|r| r.seat_id == seat_other_shared && r.target.window_id == Some(200)));

    // Destroying the isolated workspace tears down its hosted seats.
    let _ = broker.handle_message(
        session_id,
        9,
        Message::DestroyWorkspace(DestroyWorkspace {
            workspace_id: iso_ws,
        }),
        40,
    );
    assert!(backend.destroyed_seats().contains(&seat_iso));
}
