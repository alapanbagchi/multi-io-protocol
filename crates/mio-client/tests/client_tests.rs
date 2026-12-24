//! Integration tests for `mio-client` using an in-memory mock transport.

use std::cell::RefCell;
use std::io::{self, Cursor, Read, Write};
use std::rc::Rc;

use mio_client::{read_envelope, ClientConfig, ClientError, FrameStream, MioClient};
use mio_proto::{
    encode_envelope, AcquireRegionLock, BindTarget, CaptureFrame, CaptureTarget, CreateSeat,
    CreateWorkspace, DeliveryTier, DestroyWorkspace, ElementTree, Envelope, Error as ProtoErrorMsg,
    ErrorCode, FrameAck, Hello, HelloAck, HumanActivity, HumanActivityKind, InputFrame, InputOp,
    KeyState, KeymapFormat, LeaseMode, Message, MessageHeader, OpenShmRing, OsKind, OverlayConfig,
    Pong, ProtoError, Rect, Region, RegionLockAck, SeatCreated, SeatYield, ShmRingReady,
    TargetBound, TargetKind, TransferLease, UiElementInfo, WindowInfo, WindowList,
    WorkspaceCreated, WorkspaceInfo, WorkspaceKind, WorkspaceList, YieldReason, CAP_ALL,
    FLAG_IS_EVENT, FLAG_IS_RESPONSE, MAX_PAYLOAD_LEN, UI_PATTERN_INVOKE,
};

#[derive(Debug)]
struct MockStream {
    inbound: Cursor<Vec<u8>>,
    outbound: Rc<RefCell<Vec<u8>>>,
}

impl MockStream {
    fn new(inbound: Vec<u8>) -> (Self, Rc<RefCell<Vec<u8>>>) {
        let outbound = Rc::new(RefCell::new(Vec::new()));
        (
            Self {
                inbound: Cursor::new(inbound),
                outbound: Rc::clone(&outbound),
            },
            outbound,
        )
    }
}

impl Read for MockStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inbound.read(buf)
    }
}

impl Write for MockStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.outbound.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl FrameStream for MockStream {}

fn server_frame(seq_id: u32, flags: u16, message: Message) -> Vec<u8> {
    let mut header = MessageHeader::new(message.opcode(), seq_id, 1);
    header.flags = flags;
    encode_envelope(&Envelope { header, message }).expect("encode server frame")
}

fn hello_ack() -> HelloAck {
    HelloAck {
        session_id: 7,
        daemon_version: "0.1.0-test".to_owned(),
        os_kind: OsKind::Windows,
        granted_caps: CAP_ALL,
        heartbeat_ms: 2000,
    }
}

fn sent_envelopes(outbound: &Rc<RefCell<Vec<u8>>>) -> Vec<Envelope> {
    let bytes = outbound.borrow();
    let mut cursor = Cursor::new(bytes.as_slice());
    let mut envelopes = Vec::new();
    while (cursor.position() as usize) < bytes.len() {
        envelopes.push(read_envelope(&mut cursor).expect("decode client frame"));
    }
    envelopes
}

fn config() -> ClientConfig {
    ClientConfig {
        client_name: "test-client".to_owned(),
        auth_token: b"secret".to_vec(),
        ..ClientConfig::default()
    }
}

#[test]
fn handshake_and_request_response_lifecycle() {
    let workspace = WorkspaceInfo {
        workspace_id: 1,
        kind: WorkspaceKind::SharedDesktop,
        capabilities: CAP_ALL,
        regions: vec![Region {
            region_id: 10,
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale_x_fp16: 0x1_0000,
            scale_y_fp16: 0x1_0000,
            refresh_mhz: 60_000,
            flags: 0,
            name: "TEST-0".to_owned(),
        }],
        capture_descriptor: None,
    };
    let window = WindowInfo {
        window_id: 0x1234,
        pid: 42,
        title: "Test Window".to_owned(),
        app_id: "test.exe".to_owned(),
        bounds: Rect::default(),
        resolved_tier: DeliveryTier::SemanticDirect,
        policy_flags: 0,
    };
    let seat = SeatCreated {
        seat_id: 5,
        granted_caps: CAP_ALL,
        default_tier: DeliveryTier::CooperativeSerialized,
        keymap_format: KeymapFormat::HidUsagePage07,
        keymap_fd_or_bytes: vec![1, 2, 3],
    };
    let bound = TargetBound {
        seat_id: 5,
        resolved_tier: DeliveryTier::SemanticDirect,
        granted_caps: CAP_ALL,
        lease_id: 9,
    };
    let ack = FrameAck {
        seat_id: 5,
        frame_seq: 1,
        applied_tier: DeliveryTier::CooperativeSerialized,
        latency_us: 120,
        status: 0,
    };
    let frame = InputFrame {
        seat_id: 5,
        frame_seq: 1,
        ops: vec![
            InputOp::PointerMoveAbs {
                region_id: 10,
                x: 12.5,
                y: 34.5,
            },
            InputOp::KeyEvent {
                usage: 0x04,
                state: KeyState::Down,
                modifiers: 0,
            },
        ],
    };
    let bind = BindTarget {
        seat_id: 5,
        target_kind: TargetKind::WindowId,
        target_ref: 0x1234u64.to_le_bytes().to_vec(),
        lease_mode: LeaseMode::Exclusive,
    };
    let create = CreateSeat {
        workspace_id: 1,
        label: "agent".to_owned(),
        requested_caps: CAP_ALL,
        flags: 0,
        overlay: OverlayConfig::default(),
    };

    let mut inbound = Vec::new();
    inbound.extend(server_frame(
        1,
        FLAG_IS_RESPONSE,
        Message::HelloAck(hello_ack()),
    ));
    inbound.extend(server_frame(
        2,
        FLAG_IS_RESPONSE,
        Message::Pong(Pong {
            nonce: 42,
            daemon_time_ns: 7777,
        }),
    ));
    inbound.extend(server_frame(
        3,
        FLAG_IS_RESPONSE,
        Message::WorkspaceList(WorkspaceList {
            workspaces: vec![workspace.clone()],
        }),
    ));
    inbound.extend(server_frame(
        4,
        FLAG_IS_RESPONSE,
        Message::WindowList(WindowList {
            windows: vec![window.clone()],
        }),
    ));
    inbound.extend(server_frame(
        5,
        FLAG_IS_RESPONSE,
        Message::SeatCreated(seat.clone()),
    ));
    inbound.extend(server_frame(
        6,
        FLAG_IS_RESPONSE,
        Message::TargetBound(bound),
    ));
    inbound.extend(server_frame(7, FLAG_IS_RESPONSE, Message::FrameAck(ack)));

    let (stream, outbound) = MockStream::new(inbound);
    let mut client = MioClient::connect_with_stream(stream, config()).expect("handshake");
    assert_eq!(client.hello_ack(), &hello_ack());
    assert_eq!(client.session_id(), 7);

    assert_eq!(
        client.ping(42).expect("ping"),
        Pong {
            nonce: 42,
            daemon_time_ns: 7777
        }
    );
    assert_eq!(
        client.list_workspaces().expect("workspaces"),
        vec![workspace]
    );
    assert_eq!(client.list_windows(1).expect("windows"), vec![window]);
    assert_eq!(client.create_seat(create.clone()).expect("seat"), seat);
    assert_eq!(client.bind_target(bind.clone()).expect("bind"), bound);
    assert_eq!(client.submit_frame(frame.clone()).expect("frame"), ack);
    client
        .configure_overlay(
            5,
            OverlayConfig {
                visible: true,
                badge_text: "A".to_owned(),
                theme_json: "dart".to_owned(),
                ..OverlayConfig::default()
            },
        )
        .expect("overlay");
    client.destroy_seat(5).expect("destroy");
    client.goodbye(0).expect("goodbye");

    let sent = sent_envelopes(&outbound);
    assert_eq!(sent.len(), 10);
    assert_eq!(sent[0].header.seq_id, 1);
    assert!(matches!(&sent[0].message, Message::Hello(Hello {
        client_name, client_pid, requested_caps, heartbeat_ms, auth_token
    }) if client_name == "test-client"
        && *client_pid == std::process::id()
        && *requested_caps == CAP_ALL
        && *heartbeat_ms == 2000
        && auth_token == b"secret"));
    assert_eq!(
        sent[1].message,
        Message::Ping(mio_proto::Ping { nonce: 42 })
    );
    assert_eq!(sent[2].message, Message::ListWorkspaces);
    assert_eq!(
        sent[3].message,
        Message::ListWindows(mio_proto::ListWindows { workspace_id: 1 })
    );
    assert_eq!(sent[4].message, Message::CreateSeat(create));
    assert_eq!(sent[5].message, Message::BindTarget(bind));
    assert_eq!(
        sent[6].message,
        Message::SubmitFrame(mio_proto::SubmitFrame { frame })
    );
    assert!(matches!(
        &sent[7].message,
        Message::ConfigureOverlay(cfg)
            if cfg.seat_id == 5
                && cfg.overlay.visible
                && cfg.overlay.theme_json == "dart"
    ));
    assert_eq!(
        sent[8].message,
        Message::DestroySeat(mio_proto::DestroySeat { seat_id: 5 })
    );
    assert_eq!(
        sent[9].message,
        Message::Goodbye(mio_proto::Goodbye { reason: 0 })
    );
    for (index, env) in sent.iter().enumerate() {
        assert_eq!(env.header.seq_id, index as u32 + 1);
    }
}

#[test]
fn interleaved_async_events_are_queued_for_poll_event() {
    let yield_event = SeatYield {
        seat_id: 5,
        reason: YieldReason::HumanPreempt,
        resume_after_ms: 250,
    };
    let activity_event = HumanActivity {
        workspace_id: 1,
        kind: HumanActivityKind::Pointer,
        region_id: 10,
        x: 3.5,
        y: 4.5,
    };

    let mut inbound = Vec::new();
    inbound.extend(server_frame(
        1,
        FLAG_IS_RESPONSE,
        Message::HelloAck(hello_ack()),
    ));
    inbound.extend(server_frame(
        50,
        FLAG_IS_EVENT,
        Message::SeatYield(yield_event),
    ));
    inbound.extend(server_frame(
        51,
        FLAG_IS_EVENT,
        Message::HumanActivity(activity_event),
    ));
    inbound.extend(server_frame(
        2,
        FLAG_IS_RESPONSE,
        Message::Pong(Pong {
            nonce: 9,
            daemon_time_ns: 123,
        }),
    ));

    let (stream, _outbound) = MockStream::new(inbound);
    let mut client = MioClient::connect_with_stream(stream, config()).expect("handshake");

    assert_eq!(
        client.ping(9).expect("ping despite events"),
        Pong {
            nonce: 9,
            daemon_time_ns: 123
        }
    );
    assert_eq!(
        client.poll_event(0).expect("poll yield"),
        Some(Message::SeatYield(yield_event))
    );
    assert_eq!(
        client.poll_event(0).expect("poll activity"),
        Some(Message::HumanActivity(activity_event))
    );
    assert_eq!(client.poll_event(0).expect("poll empty"), None);
}

#[test]
fn daemon_error_maps_to_daemon_error_variant() {
    let mut inbound = Vec::new();
    inbound.extend(server_frame(
        1,
        FLAG_IS_RESPONSE,
        Message::HelloAck(hello_ack()),
    ));
    inbound.extend(server_frame(
        2,
        FLAG_IS_RESPONSE,
        Message::Error(ProtoErrorMsg {
            ref_seq_id: 2,
            error_code: ErrorCode::SeatYielded,
            seat_id: 5,
            message: "seat is yielded to the human".to_owned(),
        }),
    ));

    let (stream, _outbound) = MockStream::new(inbound);
    let mut client = MioClient::connect_with_stream(stream, config()).expect("handshake");

    match client.ping(1) {
        Err(ClientError::DaemonError(code, message)) => {
            assert_eq!(code, ErrorCode::SeatYielded);
            assert_eq!(message, "seat is yielded to the human");
        }
        other => panic!("expected DaemonError, got {other:?}"),
    }
}

#[test]
fn inspect_window_sends_request_and_returns_element_tree() {
    let tree = ElementTree {
        window_id: 0x1234,
        elements: vec![UiElementInfo {
            automation_id: "btn-ok".to_owned(),
            name: "OK".to_owned(),
            control_type: "Button".to_owned(),
            bounds: Rect {
                x: 10,
                y: 20,
                width: 80,
                height: 30,
            },
            patterns: UI_PATTERN_INVOKE,
            depth: 1,
        }],
    };

    let mut inbound = Vec::new();
    inbound.extend(server_frame(
        1,
        FLAG_IS_RESPONSE,
        Message::HelloAck(hello_ack()),
    ));
    inbound.extend(server_frame(
        2,
        FLAG_IS_RESPONSE,
        Message::ElementTree(tree.clone()),
    ));

    let (stream, outbound) = MockStream::new(inbound);
    let mut client = MioClient::connect_with_stream(stream, config()).expect("handshake");

    assert_eq!(
        client.inspect_window(1, 0x1234, 4, 50).expect("inspect"),
        tree
    );

    let sent = sent_envelopes(&outbound);
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[1].message,
        Message::InspectWindow(mio_proto::InspectWindow {
            workspace_id: 1,
            window_id: 0x1234,
            max_depth: 4,
            max_elements: 50,
        })
    );
}

#[test]
fn capture_shm_workspace_and_emergency_stop_roundtrip() {
    let frame = CaptureFrame {
        width: 1280,
        height: 720,
        mime_type: "image/png".to_owned(),
        data: vec![0x89, b'P', b'N', b'G'],
    };
    let ready = ShmRingReady {
        seat_id: 5,
        shm_descriptor: "mio-ring-5".to_owned(),
        ring_bytes: 64 + 256 * 64,
        signal_handle: 0x1234,
    };
    let created_workspace = WorkspaceInfo {
        workspace_id: 9,
        kind: WorkspaceKind::IsolatedVisual,
        capabilities: CAP_ALL,
        regions: vec![],
        capture_descriptor: Some("wgc:9".to_owned()),
    };
    let create = CreateWorkspace {
        kind: WorkspaceKind::IsolatedVisual,
        width: 1280,
        height: 720,
        scale_fp16: 0x1_0000,
        label: "agent".to_owned(),
    };

    let mut inbound = Vec::new();
    inbound.extend(server_frame(
        1,
        FLAG_IS_RESPONSE,
        Message::HelloAck(hello_ack()),
    ));
    inbound.extend(server_frame(
        2,
        FLAG_IS_RESPONSE,
        Message::CaptureFrame(frame.clone()),
    ));
    inbound.extend(server_frame(
        3,
        FLAG_IS_RESPONSE,
        Message::ShmRingReady(ready.clone()),
    ));
    inbound.extend(server_frame(
        4,
        FLAG_IS_RESPONSE,
        Message::WorkspaceCreated(WorkspaceCreated {
            workspace: created_workspace.clone(),
        }),
    ));

    let (stream, outbound) = MockStream::new(inbound);
    let mut client = MioClient::connect_with_stream(stream, config()).expect("handshake");

    assert_eq!(
        client.capture_target(1, 0x1234, 10, 1280).expect("capture"),
        frame
    );
    assert_eq!(client.open_shm_ring(5, 256).expect("open shm"), ready);
    assert_eq!(
        client.create_workspace(create.clone()).expect("workspace"),
        created_workspace
    );
    client.destroy_workspace(9).expect("destroy workspace");
    client
        .resume_emergency_stop()
        .expect("resume emergency stop");

    let sent = sent_envelopes(&outbound);
    assert_eq!(sent.len(), 6);
    assert_eq!(
        sent[1].message,
        Message::CaptureTarget(CaptureTarget {
            workspace_id: 1,
            window_id: 0x1234,
            region_id: 10,
            max_width: 1280,
        })
    );
    assert_eq!(
        sent[2].message,
        Message::OpenShmRing(OpenShmRing {
            seat_id: 5,
            capacity_entries: 256,
        })
    );
    assert_eq!(sent[3].message, Message::CreateWorkspace(create));
    assert_eq!(
        sent[4].message,
        Message::DestroyWorkspace(DestroyWorkspace { workspace_id: 9 })
    );
    assert_eq!(sent[5].message, Message::ResumeEmergencyStop);
    for (index, env) in sent.iter().enumerate() {
        assert_eq!(env.header.seq_id, index as u32 + 1);
    }
}

#[test]
fn swarm_lease_transfer_and_region_lock_roundtrip() {
    let bound = TargetBound {
        seat_id: 6,
        resolved_tier: DeliveryTier::SemanticDirect,
        granted_caps: CAP_ALL,
        lease_id: 42,
    };
    let rect = Rect {
        x: 10,
        y: 20,
        width: 300,
        height: 200,
    };
    let lock_ack = RegionLockAck {
        seat_id: 6,
        window_id: 0x1234,
        lock_id: 77,
    };

    let mut inbound = Vec::new();
    inbound.extend(server_frame(
        1,
        FLAG_IS_RESPONSE,
        Message::HelloAck(hello_ack()),
    ));
    inbound.extend(server_frame(
        2,
        FLAG_IS_RESPONSE,
        Message::TargetBound(bound),
    ));
    inbound.extend(server_frame(
        3,
        FLAG_IS_RESPONSE,
        Message::RegionLockAck(lock_ack.clone()),
    ));

    let (stream, outbound) = MockStream::new(inbound);
    let mut client = MioClient::connect_with_stream(stream, config()).expect("handshake");

    assert_eq!(
        client.transfer_lease(5, 6, 0x1234).expect("transfer lease"),
        bound
    );
    assert_eq!(
        client
            .acquire_region_lock(6, 0x1234, rect)
            .expect("region lock"),
        lock_ack
    );

    let sent = sent_envelopes(&outbound);
    assert_eq!(sent.len(), 3);
    assert_eq!(
        sent[1].message,
        Message::TransferLease(TransferLease {
            from_seat_id: 5,
            to_seat_id: 6,
            window_id: 0x1234,
        })
    );
    assert_eq!(
        sent[2].message,
        Message::AcquireRegionLock(AcquireRegionLock {
            seat_id: 6,
            window_id: 0x1234,
            rect,
        })
    );
    for (index, env) in sent.iter().enumerate() {
        assert_eq!(env.header.seq_id, index as u32 + 1);
    }
}

#[test]
fn read_envelope_rejects_oversized_payload_length() {
    let mut header = MessageHeader::new(mio_proto::OP_LIST_WORKSPACES, 1, 0);
    header.payload_len = MAX_PAYLOAD_LEN + 1;
    let mut cursor = Cursor::new(header.to_bytes().to_vec());

    match read_envelope(&mut cursor) {
        Err(ClientError::Protocol(ProtoError::PayloadTooLarge { len, max })) => {
            assert_eq!(len, MAX_PAYLOAD_LEN as usize + 1);
            assert_eq!(max, MAX_PAYLOAD_LEN as usize);
        }
        other => panic!("expected PayloadTooLarge, got {other:?}"),
    }
}

#[test]
fn unrelated_async_error_is_queued_without_desynchronizing_rpc() {
    let unrelated = ProtoErrorMsg {
        ref_seq_id: 99,
        error_code: ErrorCode::UnknownHandle,
        seat_id: 5,
        message: "fire-and-forget error".to_owned(),
    };
    let mut inbound = Vec::new();
    inbound.extend(server_frame(
        1,
        FLAG_IS_RESPONSE,
        Message::HelloAck(hello_ack()),
    ));
    inbound.extend(server_frame(
        99,
        FLAG_IS_RESPONSE,
        Message::Error(unrelated.clone()),
    ));
    inbound.extend(server_frame(
        2,
        FLAG_IS_RESPONSE,
        Message::Pong(Pong {
            nonce: 77,
            daemon_time_ns: 456,
        }),
    ));

    let (stream, _outbound) = MockStream::new(inbound);
    let mut client = MioClient::connect_with_stream(stream, config()).expect("handshake");

    assert_eq!(
        client.ping(77).expect("ping succeeds past unrelated error"),
        Pong {
            nonce: 77,
            daemon_time_ns: 456
        }
    );
    assert_eq!(
        client.poll_event(0).expect("poll queued error"),
        Some(Message::Error(unrelated))
    );
}
