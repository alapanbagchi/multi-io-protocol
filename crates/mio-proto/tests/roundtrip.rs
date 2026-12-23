//! Protocol codec roundtrip, validation, and adversarial-input tests.

use mio_proto::codec::{decode_envelope, decode_message, encode_envelope, encode_message};
use mio_proto::constants::*;
use mio_proto::error::{ErrorCode, ProtoError};
use mio_proto::header::MessageHeader;
use mio_proto::hid::*;
use mio_proto::input::*;
use mio_proto::messages::*;
use mio_proto::shm::{
    shm_ring_total_bytes, ShmInputRecord, ShmRingHeader, SHM_OP_KEY_EVENT, SHM_OP_POINTER_BUTTON,
    SHM_OP_POINTER_MOVE_ABS, SHM_OP_POINTER_MOVE_REL, SHM_OP_POINTER_SCROLL,
};
use mio_proto::types::*;
use proptest::prelude::*;

macro_rules! enum_strategy {
    ($name:ident, $ty:ty, [$($variant:expr),+ $(,)?]) => {
        fn $name() -> impl Strategy<Value = $ty> {
            prop_oneof![$(Just($variant)),+]
        }
    };
}

enum_strategy!(
    os_kind,
    OsKind,
    [OsKind::Windows, OsKind::Linux, OsKind::MacOs]
);
enum_strategy!(
    workspace_kind,
    WorkspaceKind,
    [
        WorkspaceKind::SharedDesktop,
        WorkspaceKind::IsolatedVisual,
        WorkspaceKind::IsolatedSession
    ]
);
enum_strategy!(
    delivery_tier,
    DeliveryTier,
    [
        DeliveryTier::NativeMultiSeat,
        DeliveryTier::SemanticDirect,
        DeliveryTier::SyntheticPointer,
        DeliveryTier::CooperativeSerialized,
        DeliveryTier::BlockedByPolicy
    ]
);
enum_strategy!(
    target_kind,
    TargetKind,
    [
        TargetKind::None,
        TargetKind::WindowId,
        TargetKind::Pid,
        TargetKind::CdpEndpoint
    ]
);
enum_strategy!(
    lease_mode,
    LeaseMode,
    [
        LeaseMode::None,
        LeaseMode::SharedReadOnly,
        LeaseMode::Exclusive,
        LeaseMode::ExclusivePreempt
    ]
);
enum_strategy!(
    human_activity_kind,
    HumanActivityKind,
    [HumanActivityKind::Pointer, HumanActivityKind::Keyboard]
);
enum_strategy!(
    yield_reason,
    YieldReason,
    [
        YieldReason::HumanPreempt,
        YieldReason::UserHotkey,
        YieldReason::LeaseRevoked
    ]
);
enum_strategy!(
    policy_reason,
    PolicyReason,
    [
        PolicyReason::ProtectedProcess,
        PolicyReason::ElevatedUipi,
        PolicyReason::FullscreenExclusive,
        PolicyReason::SensitiveApp,
        PolicyReason::UserDenylist
    ]
);
enum_strategy!(
    tier_change_reason,
    TierChangeReason,
    [
        TierChangeReason::TargetBound,
        TierChangeReason::HoverChanged,
        TierChangeReason::FallbackActivated,
        TierChangeReason::PolicyEnforced
    ]
);
enum_strategy!(
    keymap_format,
    KeymapFormat,
    [KeymapFormat::HidUsagePage07, KeymapFormat::XkbV1]
);
enum_strategy!(
    mouse_button,
    MouseButton,
    [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::X1,
        MouseButton::X2
    ]
);
enum_strategy!(
    key_state,
    KeyState,
    [KeyState::Up, KeyState::Down, KeyState::Repeat]
);
enum_strategy!(
    touch_phase,
    TouchPhase,
    [
        TouchPhase::Down,
        TouchPhase::Move,
        TouchPhase::Up,
        TouchPhase::Cancel
    ]
);
enum_strategy!(
    scroll_unit,
    ScrollUnit,
    [ScrollUnit::Lines, ScrollUnit::Pixels]
);
enum_strategy!(
    text_commit_mode,
    TextCommitMode,
    [TextCommitMode::Append, TextCommitMode::ReplaceValue]
);
enum_strategy!(
    semantic_action_kind,
    SemanticActionKind,
    [
        SemanticActionKind::Invoke,
        SemanticActionKind::Focus,
        SemanticActionKind::ScrollIntoView,
        SemanticActionKind::Toggle,
        SemanticActionKind::Select
    ]
);
enum_strategy!(
    annotation_kind,
    AnnotationKind,
    [
        AnnotationKind::Clear,
        AnnotationKind::HighlightRect,
        AnnotationKind::PulseClick,
        AnnotationKind::Label
    ]
);
enum_strategy!(
    error_code,
    ErrorCode,
    [
        ErrorCode::Ok,
        ErrorCode::VersionMismatch,
        ErrorCode::Unauthorized,
        ErrorCode::InvalidPayload,
        ErrorCode::UnknownHandle,
        ErrorCode::CapabilityUnsupported,
        ErrorCode::PolicyBlocked,
        ErrorCode::SeatYielded,
        ErrorCode::LeaseContested,
        ErrorCode::RateLimited,
        ErrorCode::BackendFault
    ]
);

fn finite_f32() -> impl Strategy<Value = f32> {
    any::<f32>().prop_filter("finite f32", |value| value.is_finite())
}

fn small_string() -> impl Strategy<Value = String> {
    prop::collection::vec(any::<char>(), 0..32).prop_map(|chars| chars.into_iter().collect())
}

fn small_bytes() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(any::<u8>(), 0..32)
}

fn opt_string() -> impl Strategy<Value = Option<String>> {
    prop::option::of(small_string())
}

fn region_strategy() -> impl Strategy<Value = Region> {
    (
        any::<u32>(),
        any::<i32>(),
        any::<i32>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        small_string(),
    )
        .prop_map(
            |(
                region_id,
                x,
                y,
                width,
                height,
                scale_x_fp16,
                scale_y_fp16,
                refresh_mhz,
                flags,
                name,
            )| Region {
                region_id,
                x,
                y,
                width,
                height,
                scale_x_fp16,
                scale_y_fp16,
                refresh_mhz,
                flags,
                name,
            },
        )
}

fn workspace_info_strategy() -> impl Strategy<Value = WorkspaceInfo> {
    (
        any::<u32>(),
        workspace_kind(),
        any::<u64>(),
        prop::collection::vec(region_strategy(), 0..3),
        opt_string(),
    )
        .prop_map(
            |(workspace_id, kind, capabilities, regions, capture_descriptor)| WorkspaceInfo {
                workspace_id,
                kind,
                capabilities,
                regions,
                capture_descriptor,
            },
        )
}

fn rect_strategy() -> impl Strategy<Value = Rect> {
    (any::<i32>(), any::<i32>(), any::<u32>(), any::<u32>()).prop_map(|(x, y, width, height)| {
        Rect {
            x,
            y,
            width,
            height,
        }
    })
}

fn window_info_strategy() -> impl Strategy<Value = WindowInfo> {
    (
        any::<u64>(),
        any::<u32>(),
        small_string(),
        small_string(),
        rect_strategy(),
        delivery_tier(),
        any::<u32>(),
    )
        .prop_map(
            |(window_id, pid, title, app_id, bounds, resolved_tier, policy_flags)| WindowInfo {
                window_id,
                pid,
                title,
                app_id,
                bounds,
                resolved_tier,
                policy_flags,
            },
        )
}

fn ui_element_info_strategy() -> impl Strategy<Value = UiElementInfo> {
    (
        small_string(),
        small_string(),
        small_string(),
        rect_strategy(),
        any::<u32>(),
        any::<u8>(),
    )
        .prop_map(
            |(automation_id, name, control_type, bounds, patterns, depth)| UiElementInfo {
                automation_id,
                name,
                control_type,
                bounds,
                patterns,
                depth,
            },
        )
}

fn theme_json_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just("dark-core".to_string()),
        Just(r#"{"name":"custom"}"#.to_string()),
        small_string(),
    ]
}

fn overlay_strategy() -> impl Strategy<Value = OverlayConfig> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<u32>(),
        any::<u8>(),
        small_string(),
        theme_json_strategy(),
    )
        .prop_map(
            |(visible, exclude_from_capture, rgba_color, cursor_style, badge_text, theme_json)| {
                OverlayConfig {
                    visible,
                    exclude_from_capture,
                    rgba_color,
                    cursor_style,
                    badge_text,
                    theme_json,
                }
            },
        )
}

fn input_op_strategy() -> impl Strategy<Value = InputOp> {
    prop_oneof![
        (any::<u32>(), finite_f32(), finite_f32())
            .prop_map(|(region_id, x, y)| InputOp::PointerMoveAbs { region_id, x, y }),
        (finite_f32(), finite_f32()).prop_map(|(dx, dy)| InputOp::PointerMoveRel { dx, dy }),
        (
            mouse_button(),
            prop_oneof![Just(KeyState::Up), Just(KeyState::Down)],
        )
            .prop_map(|(button, state)| InputOp::PointerButton { button, state }),
        (finite_f32(), finite_f32(), scroll_unit())
            .prop_map(|(dx, dy, unit)| InputOp::PointerScroll { dx, dy, unit }),
        (
            any::<u16>(),
            touch_phase(),
            any::<u32>(),
            finite_f32(),
            finite_f32(),
            any::<u16>()
        )
            .prop_map(|(contact_id, phase, region_id, x, y, pressure)| {
                InputOp::TouchContact {
                    contact_id,
                    phase,
                    region_id,
                    x,
                    y,
                    pressure,
                }
            }),
        (any::<u32>(), key_state(), any::<u16>()).prop_map(|(usage, state, modifiers)| {
            InputOp::KeyEvent {
                usage,
                state,
                modifiers,
            }
        }),
        (small_string(), text_commit_mode())
            .prop_map(|(text, mode)| InputOp::TextCommit { text, mode }),
        (semantic_action_kind(), small_bytes()).prop_map(|(action, element_locator)| {
            InputOp::SemanticAction {
                action,
                element_locator,
            }
        }),
        (
            annotation_kind(),
            finite_f32(),
            finite_f32(),
            finite_f32(),
            finite_f32(),
            any::<u32>(),
            small_string()
        )
            .prop_map(
                |(kind, x, y, w, h, ttl_ms, text)| InputOp::OverlayAnnotate {
                    kind,
                    x,
                    y,
                    w,
                    h,
                    ttl_ms,
                    text,
                }
            ),
    ]
}

fn input_frame_strategy() -> impl Strategy<Value = InputFrame> {
    (
        any::<u32>(),
        any::<u32>(),
        prop::collection::vec(input_op_strategy(), 0..=MAX_OPS_PER_FRAME),
    )
        .prop_map(|(seat_id, frame_seq, ops)| InputFrame {
            seat_id,
            frame_seq,
            ops,
        })
}

fn message_strategy() -> impl Strategy<Value = Message> {
    prop_oneof![
        (
            small_string(),
            any::<u32>(),
            any::<u64>(),
            any::<u32>(),
            small_bytes()
        )
            .prop_map(
                |(client_name, client_pid, requested_caps, heartbeat_ms, auth_token)| {
                    Message::Hello(Hello {
                        client_name,
                        client_pid,
                        requested_caps,
                        heartbeat_ms,
                        auth_token,
                    })
                }
            ),
        (
            any::<u32>(),
            small_string(),
            os_kind(),
            any::<u64>(),
            any::<u32>()
        )
            .prop_map(
                |(session_id, daemon_version, os_kind, granted_caps, heartbeat_ms)| {
                    Message::HelloAck(HelloAck {
                        session_id,
                        daemon_version,
                        os_kind,
                        granted_caps,
                        heartbeat_ms,
                    })
                }
            ),
        any::<u64>().prop_map(|nonce| Message::Ping(Ping { nonce })),
        (any::<u64>(), any::<u64>()).prop_map(|(nonce, daemon_time_ns)| {
            Message::Pong(Pong {
                nonce,
                daemon_time_ns,
            })
        }),
        (any::<u32>(), error_code(), any::<u32>(), small_string()).prop_map(
            |(ref_seq_id, error_code, seat_id, message)| {
                Message::Error(Error {
                    ref_seq_id,
                    error_code,
                    seat_id,
                    message,
                })
            }
        ),
        any::<u16>().prop_map(|reason| Message::Goodbye(Goodbye { reason })),
        Just(Message::ListWorkspaces),
        prop::collection::vec(workspace_info_strategy(), 0..3)
            .prop_map(|workspaces| { Message::WorkspaceList(WorkspaceList { workspaces }) }),
        (
            workspace_kind(),
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
            small_string()
        )
            .prop_map(|(kind, width, height, scale_fp16, label)| {
                Message::CreateWorkspace(CreateWorkspace {
                    kind,
                    width,
                    height,
                    scale_fp16,
                    label,
                })
            }),
        workspace_info_strategy()
            .prop_map(|workspace| { Message::WorkspaceCreated(WorkspaceCreated { workspace }) }),
        any::<u32>().prop_map(|workspace_id| {
            Message::DestroyWorkspace(DestroyWorkspace { workspace_id })
        }),
        (any::<u32>(), prop::collection::vec(region_strategy(), 0..3)).prop_map(
            |(workspace_id, regions)| {
                Message::WorkspaceTopologyChanged(WorkspaceTopologyChanged {
                    workspace_id,
                    regions,
                })
            }
        ),
        any::<u32>()
            .prop_map(|workspace_id| { Message::ListWindows(ListWindows { workspace_id }) }),
        prop::collection::vec(window_info_strategy(), 0..3)
            .prop_map(|windows| Message::WindowList(WindowList { windows })),
        (any::<u32>(), any::<u64>(), any::<u8>(), any::<u16>()).prop_map(
            |(workspace_id, window_id, max_depth, max_elements)| {
                Message::InspectWindow(InspectWindow {
                    workspace_id,
                    window_id,
                    max_depth,
                    max_elements,
                })
            },
        ),
        (
            any::<u64>(),
            prop::collection::vec(
                ui_element_info_strategy(),
                0..=usize::from(MAX_INSPECT_ELEMENTS),
            ),
        )
            .prop_map(|(window_id, elements)| {
                Message::ElementTree(ElementTree {
                    window_id,
                    elements,
                })
            }),
        (any::<u32>(), any::<u64>(), any::<u32>(), any::<u32>()).prop_map(
            |(workspace_id, window_id, region_id, max_width)| {
                Message::CaptureTarget(CaptureTarget {
                    workspace_id,
                    window_id,
                    region_id,
                    max_width,
                })
            }
        ),
        (any::<u32>(), any::<u32>(), small_string(), small_bytes()).prop_map(
            |(width, height, mime_type, data)| {
                Message::CaptureFrame(CaptureFrame {
                    width,
                    height,
                    mime_type,
                    data,
                })
            },
        ),
        (
            any::<u32>(),
            small_string(),
            any::<u64>(),
            any::<u32>(),
            overlay_strategy()
        )
            .prop_map(|(workspace_id, label, requested_caps, flags, overlay)| {
                Message::CreateSeat(CreateSeat {
                    workspace_id,
                    label,
                    requested_caps,
                    flags,
                    overlay,
                })
            }),
        (
            any::<u32>(),
            any::<u64>(),
            delivery_tier(),
            keymap_format(),
            small_bytes()
        )
            .prop_map(
                |(seat_id, granted_caps, default_tier, keymap_format, keymap_fd_or_bytes)| {
                    Message::SeatCreated(SeatCreated {
                        seat_id,
                        granted_caps,
                        default_tier,
                        keymap_format,
                        keymap_fd_or_bytes,
                    })
                }
            ),
        any::<u32>().prop_map(|seat_id| Message::DestroySeat(DestroySeat { seat_id })),
        (any::<u32>(), target_kind(), small_bytes(), lease_mode()).prop_map(
            |(seat_id, target_kind, target_ref, lease_mode)| {
                Message::BindTarget(BindTarget {
                    seat_id,
                    target_kind,
                    target_ref,
                    lease_mode,
                })
            }
        ),
        (any::<u32>(), delivery_tier(), any::<u64>(), any::<u32>()).prop_map(
            |(seat_id, resolved_tier, granted_caps, lease_id)| {
                Message::TargetBound(TargetBound {
                    seat_id,
                    resolved_tier,
                    granted_caps,
                    lease_id,
                })
            }
        ),
        (any::<u32>(), overlay_strategy()).prop_map(|(seat_id, overlay)| {
            Message::ConfigureOverlay(ConfigureOverlay { seat_id, overlay })
        }),
        (any::<u32>(), any::<u32>()).prop_map(|(seat_id, capacity_entries)| {
            Message::OpenShmRing(OpenShmRing {
                seat_id,
                capacity_entries,
            })
        }),
        (any::<u32>(), small_string(), any::<u32>(), any::<u64>()).prop_map(
            |(seat_id, shm_descriptor, ring_bytes, signal_handle)| {
                Message::ShmRingReady(ShmRingReady {
                    seat_id,
                    shm_descriptor,
                    ring_bytes,
                    signal_handle,
                })
            }
        ),
        (any::<u32>(), any::<u32>(), any::<u64>()).prop_map(
            |(from_seat_id, to_seat_id, window_id)| {
                Message::TransferLease(TransferLease {
                    from_seat_id,
                    to_seat_id,
                    window_id,
                })
            },
        ),
        (any::<u32>(), any::<u64>(), rect_strategy()).prop_map(|(seat_id, window_id, rect)| {
            Message::AcquireRegionLock(AcquireRegionLock {
                seat_id,
                window_id,
                rect,
            })
        }),
        (any::<u32>(), any::<u64>(), any::<u32>()).prop_map(|(seat_id, window_id, lock_id)| {
            Message::RegionLockAck(RegionLockAck {
                seat_id,
                window_id,
                lock_id,
            })
        },),
        input_frame_strategy().prop_map(|frame| Message::SubmitFrame(SubmitFrame { frame })),
        (
            any::<u32>(),
            any::<u32>(),
            delivery_tier(),
            any::<u32>(),
            any::<u16>()
        )
            .prop_map(|(seat_id, frame_seq, applied_tier, latency_us, status)| {
                Message::FrameAck(FrameAck {
                    seat_id,
                    frame_seq,
                    applied_tier,
                    latency_us,
                    status,
                })
            }),
        (
            any::<u32>(),
            human_activity_kind(),
            any::<u32>(),
            finite_f32(),
            finite_f32()
        )
            .prop_map(|(workspace_id, kind, region_id, x, y)| {
                Message::HumanActivity(HumanActivity {
                    workspace_id,
                    kind,
                    region_id,
                    x,
                    y,
                })
            }),
        (any::<u32>(), yield_reason(), any::<u32>()).prop_map(
            |(seat_id, reason, resume_after_ms)| {
                Message::SeatYield(SeatYield {
                    seat_id,
                    reason,
                    resume_after_ms,
                })
            }
        ),
        any::<u32>().prop_map(|seat_id| Message::SeatResume(SeatResume { seat_id })),
        (
            any::<u32>(),
            any::<u64>(),
            delivery_tier(),
            tier_change_reason()
        )
            .prop_map(|(seat_id, window_id, new_tier, reason)| {
                Message::DeliveryTierChanged(DeliveryTierChanged {
                    seat_id,
                    window_id,
                    new_tier,
                    reason,
                })
            }),
        (any::<u32>(), any::<u64>(), policy_reason()).prop_map(
            |(seat_id, window_id, policy_reason)| {
                Message::PolicyBlocked(PolicyBlocked {
                    seat_id,
                    window_id,
                    policy_reason,
                })
            }
        ),
        Just(Message::EmergencyStop),
        Just(Message::ResumeEmergencyStop),
    ]
}

proptest! {
    #[test]
    fn all_messages_envelope_roundtrip(message in message_strategy()) {
        let mut header = MessageHeader::new(message.opcode(), 42, 987_654_321);
        header.flags = FLAG_EXPECT_ACK | FLAG_HIGH_PRIORITY;
        let envelope = Envelope { header, message: message.clone() };
        let bytes = encode_envelope(&envelope).expect("encode envelope");
        let decoded = decode_envelope(&bytes).expect("decode envelope");
        prop_assert_eq!(decoded.message, message);
        prop_assert_eq!(decoded.header.msg_type, envelope.message.opcode());
        prop_assert_eq!(decoded.header.flags, header.flags);
        prop_assert_eq!(decoded.header.seq_id, 42);
        prop_assert_eq!(decoded.header.timestamp_ns, 987_654_321);
    }

    #[test]
    fn all_messages_payload_roundtrip(message in message_strategy()) {
        let payload = encode_message(&message).expect("encode payload");
        let decoded = decode_message(message.opcode(), &payload).expect("decode payload");
        prop_assert_eq!(decoded, message);
    }

    #[test]
    fn arbitrary_bytes_never_panic(data in prop::collection::vec(any::<u8>(), 0..2048)) {
        let _ = decode_envelope(&data);
    }

    #[test]
    fn arbitrary_payloads_never_panic(
        opcode in 0u16..=0x0500,
        data in prop::collection::vec(any::<u8>(), 0..256),
    ) {
        let _ = decode_message(opcode, &data);
    }
}

#[test]
fn header_roundtrip_and_validation() {
    let header = MessageHeader {
        magic: MAGIC,
        ver_major: VER_MAJOR,
        ver_minor: VER_MINOR,
        msg_type: OP_PING,
        flags: FLAG_IS_EVENT,
        payload_len: 8,
        seq_id: 99,
        timestamp_ns: u64::MAX - 7,
    };
    let bytes = header.to_bytes();
    assert_eq!(bytes.len(), HEADER_LEN);
    assert_eq!(MessageHeader::decode(&bytes).unwrap(), header);

    let mut bad_magic = bytes;
    bad_magic[0] ^= 0xFF;
    assert!(matches!(
        MessageHeader::decode(&bad_magic),
        Err(ProtoError::InvalidMagic(_))
    ));

    let mut bad_major = bytes;
    bad_major[2] = 1;
    assert!(matches!(
        MessageHeader::decode(&bad_major),
        Err(ProtoError::VersionMismatch(1))
    ));

    let mut bad_len = bytes;
    bad_len[8..12].copy_from_slice(&(MAX_PAYLOAD_LEN + 1).to_le_bytes());
    assert!(matches!(
        MessageHeader::decode(&bad_len),
        Err(ProtoError::PayloadTooLarge { .. })
    ));

    assert!(matches!(
        MessageHeader::decode(&bytes[..HEADER_LEN - 1]),
        Err(ProtoError::UnexpectedEof { .. })
    ));

    // Minor version mismatch is accepted.
    let mut other_minor = bytes;
    other_minor[3] = 42;
    assert_eq!(MessageHeader::decode(&other_minor).unwrap().ver_minor, 42);
}

#[test]
fn envelope_framing_errors() {
    let msg = Message::Ping(Ping { nonce: 7 });
    let env = Envelope {
        header: MessageHeader::new(OP_PING, 1, 2),
        message: msg,
    };
    let bytes = encode_envelope(&env).unwrap();
    assert_eq!(&bytes[..2], &MAGIC.to_le_bytes());
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize,
        8
    );

    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        decode_envelope(&trailing),
        Err(ProtoError::TrailingBytes(1))
    );

    assert!(matches!(
        decode_envelope(&bytes[..bytes.len() - 1]),
        Err(ProtoError::UnexpectedEof { .. })
    ));

    let mut bad_header = env.clone();
    bad_header.header.magic = 0x1234;
    assert_eq!(
        encode_envelope(&bad_header),
        Err(ProtoError::InvalidMagic(0x1234))
    );

    let mut bad_version = env.clone();
    bad_version.header.ver_major = 9;
    assert_eq!(
        encode_envelope(&bad_version),
        Err(ProtoError::VersionMismatch(9))
    );

    // Header metadata is normalized to the message opcode/payload length.
    let mut stale = env;
    stale.header.msg_type = 0xFFFF;
    stale.header.payload_len = 0;
    let encoded = encode_envelope(&stale).unwrap();
    let decoded = decode_envelope(&encoded).unwrap();
    assert_eq!(decoded.header.msg_type, OP_PING);
    assert_eq!(decoded.header.payload_len, 8);
    assert_eq!(decoded.message, stale.message);
}

#[test]
fn swarm_messages_truncated_and_trailing_rejected() {
    let messages = [
        (
            OP_TRANSFER_LEASE,
            16,
            Message::TransferLease(TransferLease {
                from_seat_id: 1,
                to_seat_id: 2,
                window_id: 0x1122_3344_5566_7788,
            }),
        ),
        (
            OP_ACQUIRE_REGION_LOCK,
            28,
            Message::AcquireRegionLock(AcquireRegionLock {
                seat_id: 3,
                window_id: 0x1122_3344_5566_7788,
                rect: Rect {
                    x: -4,
                    y: 5,
                    width: 640,
                    height: 480,
                },
            }),
        ),
        (
            OP_REGION_LOCK_ACK,
            16,
            Message::RegionLockAck(RegionLockAck {
                seat_id: 3,
                window_id: 0x1122_3344_5566_7788,
                lock_id: 9,
            }),
        ),
    ];

    for (opcode, expected_len, message) in messages {
        let payload = encode_message(&message).unwrap();
        assert_eq!(payload.len(), expected_len);
        assert_eq!(decode_message(opcode, &payload).unwrap(), message);

        let mut trailing = payload.clone();
        trailing.push(0xAA);
        assert_eq!(
            decode_message(opcode, &trailing),
            Err(ProtoError::TrailingBytes(1))
        );

        assert!(matches!(
            decode_message(opcode, &payload[..payload.len() - 1]),
            Err(ProtoError::UnexpectedEof { .. })
        ));
    }
}

#[test]
fn trailing_and_truncated_payloads_rejected() {
    let mut payload = encode_message(&Message::Ping(Ping { nonce: 1 })).unwrap();
    payload.push(0xAA);
    assert_eq!(
        decode_message(OP_PING, &payload),
        Err(ProtoError::TrailingBytes(1))
    );

    assert!(matches!(
        decode_message(OP_PING, &payload[..4]),
        Err(ProtoError::UnexpectedEof { .. })
    ));

    assert_eq!(
        decode_message(0x7FFF, &[]),
        Err(ProtoError::UnknownOpcode(0x7FFF))
    );

    // Empty-payload messages reject any trailing data.
    assert_eq!(
        decode_message(OP_LIST_WORKSPACES, &[0]),
        Err(ProtoError::TrailingBytes(1))
    );
    assert!(decode_message(OP_LIST_WORKSPACES, &[]).is_ok());
    assert!(decode_message(OP_EMERGENCY_STOP, &[]).is_ok());
    assert!(decode_message(OP_RESUME_EMERGENCY_STOP, &[]).is_ok());
    assert_eq!(
        decode_message(OP_RESUME_EMERGENCY_STOP, &[1]),
        Err(ProtoError::TrailingBytes(1))
    );
}

#[test]
fn invalid_utf8_and_enum_values_rejected() {
    let mut bad_utf8 = Vec::new();
    bad_utf8.extend_from_slice(&1u32.to_le_bytes());
    bad_utf8.push(0xFF);
    assert_eq!(
        decode_message(OP_HELLO, &bad_utf8),
        Err(ProtoError::InvalidUtf8)
    );

    let mut bad_os = mio_proto::codec::ByteWriter::new();
    bad_os.write_u32(1);
    bad_os.write_string("v0.1").unwrap();
    bad_os.write_u8(99);
    bad_os.write_u64(0);
    bad_os.write_u32(2000);
    assert_eq!(
        decode_message(OP_HELLO_ACK, &bad_os.into_bytes()),
        Err(ProtoError::InvalidEnumValue {
            field: "os_kind",
            value: 99
        })
    );

    let mut bad_bool = mio_proto::codec::ByteWriter::new();
    bad_bool.write_u32(1);
    bad_bool.write_bool(false);
    bad_bool.write_u8(2);
    bad_bool.write_u32(0);
    bad_bool.write_u8(0);
    bad_bool.write_string("").unwrap();
    assert_eq!(
        decode_message(OP_CONFIGURE_OVERLAY, &bad_bool.into_bytes()),
        Err(ProtoError::InvalidEnumValue {
            field: "bool",
            value: 2
        })
    );
}

#[test]
fn non_finite_floats_rejected() {
    let mut frame = InputFrame {
        seat_id: 1,
        frame_seq: 1,
        ops: vec![InputOp::PointerMoveAbs {
            region_id: 1,
            x: f32::NAN,
            y: 0.0,
        }],
    };
    assert_eq!(
        encode_message(&Message::SubmitFrame(SubmitFrame {
            frame: frame.clone()
        })),
        Err(ProtoError::InvalidFloat)
    );
    frame.ops = vec![InputOp::PointerScroll {
        dx: 0.0,
        dy: f32::INFINITY,
        unit: ScrollUnit::Pixels,
    }];
    assert_eq!(frame.validate(), Err(ProtoError::InvalidFloat));

    let mut overlay = InputOp::OverlayAnnotate {
        kind: AnnotationKind::Label,
        x: f32::NEG_INFINITY,
        y: 0.0,
        w: 1.0,
        h: 1.0,
        ttl_ms: 100,
        text: "x".into(),
    };
    assert_eq!(
        InputFrame {
            seat_id: 1,
            frame_seq: 1,
            ops: vec![overlay.clone()],
        }
        .validate(),
        Err(ProtoError::InvalidFloat)
    );
    if let InputOp::OverlayAnnotate { x, .. } = &mut overlay {
        *x = 0.0;
    }
    assert_eq!(
        encode_message(&Message::HumanActivity(HumanActivity {
            workspace_id: 1,
            kind: HumanActivityKind::Pointer,
            region_id: 1,
            x: f32::NAN,
            y: 0.0,
        })),
        Err(ProtoError::InvalidFloat)
    );

    // Raw wire NaN bits must also be rejected by the decoder.
    let mut raw = Vec::new();
    raw.extend_from_slice(&1u32.to_le_bytes());
    raw.push(HumanActivityKind::Pointer.as_u8());
    raw.extend_from_slice(&1u32.to_le_bytes());
    raw.extend_from_slice(&f32::NAN.to_bits().to_le_bytes());
    raw.extend_from_slice(&0.0f32.to_bits().to_le_bytes());
    assert_eq!(
        decode_message(OP_HUMAN_ACTIVITY, &raw),
        Err(ProtoError::InvalidFloat)
    );
}

#[test]
fn frame_limits_enforced() {
    let op = InputOp::PointerMoveRel { dx: 1.0, dy: 2.0 };

    let ok_frame = InputFrame {
        seat_id: 1,
        frame_seq: 1,
        ops: vec![op.clone(); MAX_OPS_PER_FRAME],
    };
    assert!(ok_frame.validate().is_ok());
    let payload = encode_message(&Message::SubmitFrame(SubmitFrame {
        frame: ok_frame.clone(),
    }))
    .unwrap();
    assert_eq!(
        decode_message(OP_SUBMIT_FRAME, &payload).unwrap(),
        Message::SubmitFrame(SubmitFrame { frame: ok_frame })
    );

    let too_many = InputFrame {
        seat_id: 1,
        frame_seq: 1,
        ops: vec![op; MAX_OPS_PER_FRAME + 1],
    };
    assert_eq!(
        too_many.validate(),
        Err(ProtoError::TooManyOps {
            count: MAX_OPS_PER_FRAME + 1,
            max: MAX_OPS_PER_FRAME
        })
    );
    assert!(encode_message(&Message::SubmitFrame(SubmitFrame { frame: too_many })).is_err());

    // Decoder must reject oversized op counts before attempting allocation.
    let mut raw = mio_proto::codec::ByteWriter::new();
    raw.write_u32(1);
    raw.write_u32(1);
    raw.write_u32(MAX_OPS_PER_FRAME as u32 + 1);
    assert_eq!(
        decode_message(OP_SUBMIT_FRAME, &raw.into_bytes()),
        Err(ProtoError::TooManyOps {
            count: MAX_OPS_PER_FRAME + 1,
            max: MAX_OPS_PER_FRAME
        })
    );

    let long_text = "a".repeat(MAX_TEXT_COMMIT_BYTES + 1);
    let long_frame = InputFrame {
        seat_id: 1,
        frame_seq: 1,
        ops: vec![InputOp::TextCommit {
            text: long_text.clone(),
            mode: TextCommitMode::Append,
        }],
    };
    assert_eq!(
        long_frame.validate(),
        Err(ProtoError::TextTooLong {
            len: MAX_TEXT_COMMIT_BYTES + 1,
            max: MAX_TEXT_COMMIT_BYTES
        })
    );

    // Raw decoder path enforces the same TextCommit limit.
    let mut raw_frame = mio_proto::codec::ByteWriter::new();
    raw_frame.write_u32(1);
    raw_frame.write_u32(1);
    raw_frame.write_u32(1);
    raw_frame.write_u8(0x07);
    raw_frame.write_string(&long_text).unwrap();
    raw_frame.write_u8(TextCommitMode::Append.as_u8());
    assert_eq!(
        decode_message(OP_SUBMIT_FRAME, &raw_frame.into_bytes()),
        Err(ProtoError::TextTooLong {
            len: MAX_TEXT_COMMIT_BYTES + 1,
            max: MAX_TEXT_COMMIT_BYTES
        })
    );
}

#[test]
fn element_tree_limits_enforced() {
    let element = UiElementInfo {
        automation_id: "btn.ok".into(),
        name: "OK".into(),
        control_type: "Button".into(),
        bounds: Rect {
            x: 0,
            y: 0,
            width: 80,
            height: 24,
        },
        patterns: UI_PATTERN_INVOKE,
        depth: 1,
    };
    let max = usize::from(MAX_INSPECT_ELEMENTS);
    let at_limit = Message::ElementTree(ElementTree {
        window_id: 7,
        elements: vec![element.clone(); max],
    });
    let payload = encode_message(&at_limit).unwrap();
    assert_eq!(decode_message(OP_ELEMENT_TREE, &payload).unwrap(), at_limit);

    let oversized = Message::ElementTree(ElementTree {
        window_id: 7,
        elements: vec![element; max + 1],
    });
    assert_eq!(
        encode_message(&oversized),
        Err(ProtoError::TooManyElements {
            count: max + 1,
            max,
        })
    );

    let mut raw = mio_proto::codec::ByteWriter::new();
    raw.write_u64(7);
    raw.write_u32(u32::from(MAX_INSPECT_ELEMENTS) + 1);
    assert_eq!(
        decode_message(OP_ELEMENT_TREE, &raw.into_bytes()),
        Err(ProtoError::TooManyElements {
            count: max + 1,
            max,
        })
    );
}

#[test]
fn overlay_theme_json_limit_enforced() {
    assert_eq!(MAX_THEME_JSON_BYTES, 8192);

    let make_overlay = |theme_json: String| OverlayConfig {
        visible: true,
        exclude_from_capture: false,
        rgba_color: 0x1122_3344,
        cursor_style: 1,
        badge_text: "seat".into(),
        theme_json,
    };

    for theme in ["", "dark-core", r#"{"name":"custom"}"#] {
        let message = Message::ConfigureOverlay(ConfigureOverlay {
            seat_id: 1,
            overlay: make_overlay(theme.to_string()),
        });
        let payload = encode_message(&message).unwrap();
        assert_eq!(
            decode_message(OP_CONFIGURE_OVERLAY, &payload).unwrap(),
            message
        );
    }

    let oversized = "t".repeat(MAX_THEME_JSON_BYTES + 1);
    let message = Message::ConfigureOverlay(ConfigureOverlay {
        seat_id: 1,
        overlay: make_overlay(oversized.clone()),
    });
    assert_eq!(
        encode_message(&message),
        Err(ProtoError::TextTooLong {
            len: MAX_THEME_JSON_BYTES + 1,
            max: MAX_THEME_JSON_BYTES,
        })
    );

    // Raw decoder path enforces the same theme_json limit.
    let mut raw = mio_proto::codec::ByteWriter::new();
    raw.write_u32(1);
    raw.write_bool(true);
    raw.write_bool(false);
    raw.write_u32(0x1122_3344);
    raw.write_u8(1);
    raw.write_string("seat").unwrap();
    raw.write_string(&oversized).unwrap();
    assert_eq!(
        decode_message(OP_CONFIGURE_OVERLAY, &raw.into_bytes()),
        Err(ProtoError::TextTooLong {
            len: MAX_THEME_JSON_BYTES + 1,
            max: MAX_THEME_JSON_BYTES,
        })
    );

    let at_limit = Message::ConfigureOverlay(ConfigureOverlay {
        seat_id: 1,
        overlay: make_overlay("t".repeat(MAX_THEME_JSON_BYTES)),
    });
    let payload = encode_message(&at_limit).unwrap();
    assert_eq!(
        decode_message(OP_CONFIGURE_OVERLAY, &payload).unwrap(),
        at_limit
    );
}

#[test]
fn oversized_payloads_rejected() {
    let huge = "x".repeat(MAX_PAYLOAD_LEN as usize + 1);
    let msg = Message::Hello(Hello {
        client_name: huge,
        client_pid: 1,
        requested_caps: CAP_ALL,
        heartbeat_ms: DEFAULT_HEARTBEAT_MS,
        auth_token: Vec::new(),
    });
    assert!(matches!(
        encode_message(&msg),
        Err(ProtoError::PayloadTooLarge { .. })
    ));

    let mut header = MessageHeader::new(OP_PING, 1, 2).to_bytes();
    header[8..12].copy_from_slice(&(MAX_PAYLOAD_LEN + 1).to_le_bytes());
    assert!(matches!(
        decode_envelope(&header),
        Err(ProtoError::PayloadTooLarge { .. })
    ));
}

#[test]
fn enum_conversions_roundtrip() {
    for os in [OsKind::Windows, OsKind::Linux, OsKind::MacOs] {
        assert_eq!(OsKind::from_u8(os.as_u8()), Some(os));
    }
    assert_eq!(OsKind::from_u8(0), None);
    assert_eq!(
        WorkspaceKind::from_u8(WorkspaceKind::IsolatedSession.as_u8()),
        Some(WorkspaceKind::IsolatedSession)
    );
    assert_eq!(DeliveryTier::from_u8(0), None);
    assert_eq!(TargetKind::from_u8(3), Some(TargetKind::CdpEndpoint));
    assert_eq!(LeaseMode::from_u8(3), Some(LeaseMode::ExclusivePreempt));
    assert_eq!(
        HumanActivityKind::from_u8(2),
        Some(HumanActivityKind::Keyboard)
    );
    assert_eq!(YieldReason::from_u8(3), Some(YieldReason::LeaseRevoked));
    assert_eq!(PolicyReason::from_u16(5), Some(PolicyReason::UserDenylist));
    assert_eq!(
        TierChangeReason::from_u8(4),
        Some(TierChangeReason::PolicyEnforced)
    );
    assert_eq!(KeymapFormat::from_u8(2), Some(KeymapFormat::XkbV1));
    assert_eq!(MouseButton::from_u16(5), Some(MouseButton::X2));
    assert_eq!(KeyState::from_u8(2), Some(KeyState::Repeat));
    assert_eq!(TouchPhase::from_u8(3), Some(TouchPhase::Cancel));
    assert_eq!(ScrollUnit::from_u8(1), Some(ScrollUnit::Pixels));
    assert_eq!(
        TextCommitMode::from_u8(1),
        Some(TextCommitMode::ReplaceValue)
    );
    assert_eq!(
        SemanticActionKind::from_u8(5),
        Some(SemanticActionKind::Select)
    );
    assert_eq!(AnnotationKind::from_u8(3), Some(AnnotationKind::Label));

    for code in [
        ErrorCode::Ok,
        ErrorCode::VersionMismatch,
        ErrorCode::Unauthorized,
        ErrorCode::InvalidPayload,
        ErrorCode::UnknownHandle,
        ErrorCode::CapabilityUnsupported,
        ErrorCode::PolicyBlocked,
        ErrorCode::SeatYielded,
        ErrorCode::LeaseContested,
        ErrorCode::RateLimited,
        ErrorCode::BackendFault,
    ] {
        assert_eq!(ErrorCode::from_u16(code.as_u16()), Some(code));
    }
    assert_eq!(ErrorCode::from_u16(11), None);
}

#[test]
fn constants_shm_and_hid() {
    assert_eq!(MAGIC, 0x4D49);
    assert_eq!(VER_MAJOR, 0);
    assert_eq!(VER_MINOR, 1);
    assert_eq!(HEADER_LEN, 24);
    assert_eq!(MAX_PAYLOAD_LEN, 1_048_576);
    assert_eq!(MAX_OPS_PER_FRAME, 64);
    assert_eq!(MAX_TEXT_COMMIT_BYTES, 4096);
    assert_eq!(INVALID_ID, 0);
    assert_eq!(SHARED_DESKTOP_WORKSPACE_ID, 1);
    assert_eq!(DEFAULT_WINDOWS_PIPE, r"\\.\pipe\mio-daemon-v0");
    assert_eq!(DEFAULT_HEARTBEAT_MS, 2000);

    assert_eq!(MAX_CAPTURE_BYTES, 950_000);
    assert_eq!(DEFAULT_SHM_CAPACITY, 256);
    assert_eq!(MAX_SHM_CAPACITY, 4096);
    assert_eq!(SHM_MAGIC, 0x4D49_4F53);

    assert_eq!(std::mem::size_of::<ShmInputRecord>(), 64);
    assert_eq!(std::mem::align_of::<ShmInputRecord>(), 64);
    let record = ShmInputRecord::default();
    assert_eq!(record.reserved, [0u8; 16]);

    assert_eq!(std::mem::size_of::<ShmRingHeader>(), 64);
    assert_eq!(std::mem::align_of::<ShmRingHeader>(), 64);
    let ring_header = ShmRingHeader::default();
    assert_eq!(ring_header.reserved, [0u8; 32]);
    assert_eq!(SHM_OP_POINTER_MOVE_ABS, 1);
    assert_eq!(SHM_OP_POINTER_MOVE_REL, 2);
    assert_eq!(SHM_OP_POINTER_BUTTON, 3);
    assert_eq!(SHM_OP_POINTER_SCROLL, 4);
    assert_eq!(SHM_OP_KEY_EVENT, 6);

    assert_eq!(shm_ring_total_bytes(0), Some(64));
    assert_eq!(
        shm_ring_total_bytes(DEFAULT_SHM_CAPACITY),
        Some(64 + 256 * 64)
    );
    assert_eq!(shm_ring_total_bytes(MAX_SHM_CAPACITY), Some(64 + 4096 * 64));
    assert_eq!(shm_ring_total_bytes(u32::MAX), None);

    assert_eq!(HID_KEY_A, 0x04);
    assert_eq!(HID_KEY_Z, 0x1D);
    assert_eq!(HID_KEY_1, 0x1E);
    assert_eq!(HID_KEY_0, 0x27);
    assert_eq!(HID_KEY_ENTER, 0x28);
    assert_eq!(HID_KEY_ESCAPE, 0x29);
    assert_eq!(HID_KEY_ARROW_UP, 0x52);
    assert_eq!(HID_KEY_F12, 0x45);
    assert_eq!(HID_KEY_LCTRL, 0xE0);
    assert_eq!(HID_KEY_RGUI, 0xE7);
    assert_eq!(modifier_bit_for_hid(HID_KEY_LCTRL), HID_MOD_LCTRL);
    assert_eq!(modifier_bit_for_hid(HID_KEY_LSHIFT), HID_MOD_LSHIFT);
    assert_eq!(modifier_bit_for_hid(HID_KEY_RGUI), HID_MOD_RGUI);
    assert_eq!(modifier_bit_for_hid(HID_KEY_A), 0);
}

#[test]
fn capture_limits_enforced() {
    let target = Message::CaptureTarget(CaptureTarget {
        workspace_id: 1,
        window_id: 42,
        region_id: 0,
        max_width: 1280,
    });
    let payload = encode_message(&target).unwrap();
    assert_eq!(decode_message(OP_CAPTURE_TARGET, &payload).unwrap(), target);

    let frame = CaptureFrame {
        width: 640,
        height: 480,
        mime_type: "image/png".into(),
        data: vec![0xAB; MAX_CAPTURE_BYTES],
    };
    let message = Message::CaptureFrame(frame);
    let payload = encode_message(&message).unwrap();
    assert_eq!(decode_message(OP_CAPTURE_FRAME, &payload).unwrap(), message);

    let oversized = Message::CaptureFrame(CaptureFrame {
        width: 640,
        height: 480,
        mime_type: "image/png".into(),
        data: vec![0u8; MAX_CAPTURE_BYTES + 1],
    });
    assert_eq!(
        encode_message(&oversized),
        Err(ProtoError::PayloadTooLarge {
            len: MAX_CAPTURE_BYTES + 1,
            max: MAX_CAPTURE_BYTES,
        })
    );

    // Raw decoder path rejects an oversized data length before reading bytes.
    let mut raw = mio_proto::codec::ByteWriter::new();
    raw.write_u32(640);
    raw.write_u32(480);
    raw.write_string("image/png").unwrap();
    raw.write_u32(MAX_CAPTURE_BYTES as u32 + 1);
    assert_eq!(
        decode_message(OP_CAPTURE_FRAME, &raw.into_bytes()),
        Err(ProtoError::PayloadTooLarge {
            len: MAX_CAPTURE_BYTES + 1,
            max: MAX_CAPTURE_BYTES,
        })
    );
}

#[test]
fn pointer_button_repeat_is_rejected() {
    let frame = InputFrame {
        seat_id: 1,
        frame_seq: 1,
        ops: vec![InputOp::PointerButton {
            button: MouseButton::Left,
            state: KeyState::Repeat,
        }],
    };
    let expected_err = ProtoError::InvalidEnumValue {
        field: "pointer_button_state",
        value: 2,
    };
    assert_eq!(frame.validate(), Err(expected_err.clone()));
    assert_eq!(
        encode_message(&Message::SubmitFrame(SubmitFrame { frame })),
        Err(expected_err.clone())
    );

    // Raw wire bytes with PointerButton + KeyState::Repeat (2) must fail decode_op.
    let mut raw = mio_proto::codec::ByteWriter::new();
    raw.write_u32(1); // seat_id
    raw.write_u32(1); // frame_seq
    raw.write_u32(1); // op count
    raw.write_u8(0x03); // OP_TAG_POINTER_BUTTON
    raw.write_u16(MouseButton::Left.as_u16());
    raw.write_u8(KeyState::Repeat.as_u8());
    assert_eq!(
        decode_message(OP_SUBMIT_FRAME, &raw.into_bytes()),
        Err(expected_err)
    );
}

#[test]
fn shm_input_record_to_input_op_validates_floats_and_enums() {
    let abs = ShmInputRecord {
        op_tag: SHM_OP_POINTER_MOVE_ABS,
        region_id: 2,
        x: 10.5,
        y: 20.5,
        ..ShmInputRecord::default()
    };
    assert_eq!(
        abs.to_input_op(),
        Some(InputOp::PointerMoveAbs {
            region_id: 2,
            x: 10.5,
            y: 20.5,
        })
    );
    assert_eq!(ShmInputRecord { x: f32::NAN, ..abs }.to_input_op(), None);

    let rel = ShmInputRecord {
        op_tag: SHM_OP_POINTER_MOVE_REL,
        x: -3.0,
        y: 4.0,
        ..ShmInputRecord::default()
    };
    assert_eq!(
        rel.to_input_op(),
        Some(InputOp::PointerMoveRel { dx: -3.0, dy: 4.0 })
    );
    assert_eq!(
        ShmInputRecord {
            y: f32::INFINITY,
            ..rel
        }
        .to_input_op(),
        None
    );

    let btn_down = ShmInputRecord {
        op_tag: SHM_OP_POINTER_BUTTON,
        flags: MouseButton::Right.as_u16() | 0x0100,
        ..ShmInputRecord::default()
    };
    assert_eq!(
        btn_down.to_input_op(),
        Some(InputOp::PointerButton {
            button: MouseButton::Right,
            state: KeyState::Down,
        })
    );
    assert_eq!(
        ShmInputRecord {
            op_tag: SHM_OP_POINTER_BUTTON,
            flags: 0x00FF,
            ..ShmInputRecord::default()
        }
        .to_input_op(),
        None
    );

    let scroll = ShmInputRecord {
        op_tag: SHM_OP_POINTER_SCROLL,
        flags: u16::from(ScrollUnit::Pixels.as_u8()),
        dx: 1.0,
        dy: -2.0,
        ..ShmInputRecord::default()
    };
    assert_eq!(
        scroll.to_input_op(),
        Some(InputOp::PointerScroll {
            dx: 1.0,
            dy: -2.0,
            unit: ScrollUnit::Pixels,
        })
    );
    assert_eq!(
        ShmInputRecord {
            flags: 0x0099,
            ..scroll
        }
        .to_input_op(),
        None
    );
    assert_eq!(
        ShmInputRecord {
            dx: f32::NEG_INFINITY,
            ..scroll
        }
        .to_input_op(),
        None
    );

    let key = ShmInputRecord {
        op_tag: SHM_OP_KEY_EVENT,
        region_id: HID_KEY_A,
        flags: u16::from(KeyState::Down.as_u8()) | (HID_MOD_LCTRL << 8),
        ..ShmInputRecord::default()
    };
    assert_eq!(
        key.to_input_op(),
        Some(InputOp::KeyEvent {
            usage: HID_KEY_A,
            state: KeyState::Down,
            modifiers: HID_MOD_LCTRL,
        })
    );
    assert_eq!(
        ShmInputRecord {
            op_tag: 99,
            ..ShmInputRecord::default()
        }
        .to_input_op(),
        None
    );
}
