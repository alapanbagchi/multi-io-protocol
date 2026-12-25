//! Integration tests for the `mio-cabi` C ABI surface.

use std::ffi::CString;
use std::ptr;

use mio_client::ClientError;
use mio_client_cabi::{
    c_op_to_proto, c_str_to_string, mio_acquire_region_lock, mio_bind_target, mio_capture_target,
    mio_configure_overlay, mio_connect, mio_create_seat, mio_destroy_seat, mio_disconnect,
    mio_free_bytes, mio_free_string, mio_inspect_window_json, mio_list_windows_json,
    mio_list_workspaces_json, mio_ping, mio_poll_event, mio_resume_emergency_stop,
    mio_submit_frame, mio_transfer_lease, opt_c_str_to_string, proto_event_to_c, MioCaptureFrame,
    MioClient, MioEvent, MioEventKind, MioFrameAck, MioHelloConfig, MioInputOp, MioInputOpKind,
    MioOverlayConfig, MioSeatConfig, MioStatus,
};
use mio_proto::{
    DeliveryTier, ErrorCode, HumanActivity, HumanActivityKind, InputOp, KeyState, Message,
    MouseButton, PolicyBlocked, PolicyReason, ScrollUnit, SeatResume, SeatYield,
    SemanticActionKind, TextCommitMode, TierChangeReason, TouchPhase, YieldReason,
    MAX_THEME_JSON_BYTES,
};

fn c_string(value: &str) -> CString {
    CString::new(value).expect("test string must not contain NUL")
}

fn op(kind: MioInputOpKind) -> MioInputOp {
    MioInputOp {
        kind: kind.as_u8(),
        region_id: 0,
        x: 0.0,
        y: 0.0,
        code: 0,
        state: 0,
        modifiers: 0,
        text: ptr::null(),
    }
}

#[test]
fn null_pointer_safety_on_all_entrypoints() {
    let endpoint = c_string("test-endpoint");
    let hello_cfg = MioHelloConfig {
        client_name: ptr::null(),
        requested_caps: 0,
        heartbeat_ms: 0,
        auth_token: ptr::null(),
    };
    let seat_cfg = MioSeatConfig {
        label: ptr::null(),
        requested_caps: 0,
        flags: 0,
        overlay_visible: false,
        exclude_from_capture: false,
        rgba_color: 0,
        cursor_style: 0,
        badge_text: ptr::null(),
        theme_json: ptr::null(),
    };
    let overlay_cfg = MioOverlayConfig {
        visible: true,
        exclude_from_capture: false,
        rgba_color: 0,
        cursor_style: 0,
        badge_text: ptr::null(),
        theme_json: ptr::null(),
    };
    let input_op = op(MioInputOpKind::PointerMoveAbs);
    let mut out_client: *mut MioClient = ptr::null_mut();
    let mut daemon_time = 0u64;
    let mut seat_id = 0u32;
    let mut ack = MioFrameAck::default();
    let mut event = MioEvent::default();
    let mut resolved_tier = 0u8;
    let mut lease_id = 0u32;
    let mut json_ptr: *mut std::ffi::c_char = ptr::null_mut();
    let mut frame = MioCaptureFrame {
        width: 0,
        height: 0,
        data: ptr::null_mut(),
        data_len: 0,
    };

    unsafe {
        assert_eq!(
            mio_connect(ptr::null(), &hello_cfg, &mut out_client),
            MioStatus::NullPointer
        );
        assert!(out_client.is_null());
        assert_eq!(
            mio_connect(endpoint.as_ptr(), ptr::null(), &mut out_client),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_connect(endpoint.as_ptr(), &hello_cfg, ptr::null_mut()),
            MioStatus::NullPointer
        );

        assert_eq!(
            mio_ping(ptr::null_mut(), 1, &mut daemon_time),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_ping(ptr::null_mut(), 1, ptr::null_mut()),
            MioStatus::NullPointer
        );

        assert_eq!(
            mio_create_seat(ptr::null_mut(), 1, &seat_cfg, &mut seat_id),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_create_seat(ptr::null_mut(), 1, ptr::null(), &mut seat_id),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_create_seat(ptr::null_mut(), 1, &seat_cfg, ptr::null_mut()),
            MioStatus::NullPointer
        );

        assert_eq!(
            mio_submit_frame(ptr::null_mut(), 1, 1, &input_op, 1, &mut ack),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_submit_frame(ptr::null_mut(), 1, 1, ptr::null(), 1, &mut ack),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_submit_frame(ptr::null_mut(), 1, 1, ptr::null(), 0, &mut ack),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_submit_frame(ptr::null_mut(), 1, 1, &input_op, 1, ptr::null_mut()),
            MioStatus::NullPointer
        );

        assert_eq!(
            mio_poll_event(ptr::null_mut(), 0, &mut event),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_poll_event(ptr::null_mut(), 0, ptr::null_mut()),
            MioStatus::NullPointer
        );

        assert_eq!(
            mio_configure_overlay(ptr::null_mut(), 1, &overlay_cfg),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_configure_overlay(ptr::null_mut(), 1, ptr::null()),
            MioStatus::NullPointer
        );

        assert_eq!(mio_destroy_seat(ptr::null_mut(), 1), MioStatus::NullPointer);

        assert_eq!(
            mio_bind_target(
                ptr::null_mut(),
                1,
                0,
                ptr::null(),
                0,
                &mut resolved_tier,
                &mut lease_id
            ),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_bind_target(
                ptr::null_mut(),
                1,
                1,
                ptr::null(),
                2,
                ptr::null_mut(),
                &mut lease_id
            ),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_bind_target(
                ptr::null_mut(),
                1,
                1,
                ptr::null(),
                2,
                &mut resolved_tier,
                ptr::null_mut()
            ),
            MioStatus::NullPointer
        );

        assert_eq!(
            mio_list_workspaces_json(ptr::null_mut(), &mut json_ptr),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_list_workspaces_json(ptr::null_mut(), ptr::null_mut()),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_list_windows_json(ptr::null_mut(), 1, &mut json_ptr),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_list_windows_json(ptr::null_mut(), 1, ptr::null_mut()),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_inspect_window_json(ptr::null_mut(), 1, 0x10, 4, 64, &mut json_ptr),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_inspect_window_json(ptr::null_mut(), 1, 0x10, 4, 64, ptr::null_mut()),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_capture_target(ptr::null_mut(), 1, 0, 1, 1280, &mut frame),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_capture_target(ptr::null_mut(), 1, 0, 1, 1280, ptr::null_mut()),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_resume_emergency_stop(ptr::null_mut()),
            MioStatus::NullPointer
        );

        assert_eq!(
            mio_transfer_lease(
                ptr::null_mut(),
                5,
                6,
                0x1234,
                &mut resolved_tier,
                &mut lease_id
            ),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_transfer_lease(
                ptr::null_mut(),
                5,
                6,
                0x1234,
                ptr::null_mut(),
                ptr::null_mut()
            ),
            MioStatus::NullPointer
        );
        let mut lock_id = 0u32;
        assert_eq!(
            mio_acquire_region_lock(ptr::null_mut(), 6, 0x1234, 10, 20, 300, 200, &mut lock_id),
            MioStatus::NullPointer
        );
        assert_eq!(
            mio_acquire_region_lock(ptr::null_mut(), 6, 0x1234, 10, 20, 0, 0, ptr::null_mut()),
            MioStatus::NullPointer
        );

        // Must safely no-op instead of panicking or dereferencing null.
        mio_disconnect(ptr::null_mut());
        mio_free_string(ptr::null_mut());
        mio_free_bytes(ptr::null_mut(), 0);
        mio_free_bytes(ptr::null_mut(), 16);
        let mut zero = 0u8;
        mio_free_bytes(&mut zero, 0);
    }
}

#[test]
fn free_helpers_release_heap_allocations() {
    let text = c_string("heap-allocated").into_raw();
    unsafe { mio_free_string(text) };

    let boxed: Box<[u8]> = vec![1u8, 2, 3, 4].into_boxed_slice();
    let len = boxed.len();
    let bytes_ptr = Box::into_raw(boxed).cast::<u8>();
    unsafe { mio_free_bytes(bytes_ptr, len) };
}

#[test]
fn string_conversion_rejects_null_and_invalid_utf8() {
    unsafe {
        assert_eq!(c_str_to_string(ptr::null()), Err(MioStatus::NullPointer));

        let valid = c_string("hello MIO");
        assert_eq!(c_str_to_string(valid.as_ptr()), Ok("hello MIO".to_owned()));

        let invalid = [0xFFu8, 0xFE, 0x00];
        assert_eq!(
            c_str_to_string(invalid.as_ptr().cast()),
            Err(MioStatus::InvalidArg)
        );

        assert_eq!(opt_c_str_to_string(ptr::null()), Ok(String::new()));
        let preset = c_string("dart");
        assert_eq!(opt_c_str_to_string(preset.as_ptr()), Ok("dart".to_owned()));
        assert_eq!(
            opt_c_str_to_string(invalid.as_ptr().cast()),
            Err(MioStatus::InvalidArg)
        );
        let oversized = c_string(&"x".repeat(MAX_THEME_JSON_BYTES + 1));
        assert_eq!(
            opt_c_str_to_string(oversized.as_ptr()),
            Err(MioStatus::InvalidArg)
        );
        let boundary = c_string(&"x".repeat(MAX_THEME_JSON_BYTES));
        assert_eq!(
            opt_c_str_to_string(boundary.as_ptr()),
            Ok("x".repeat(MAX_THEME_JSON_BYTES))
        );
    }
}

#[test]
fn input_op_conversion_covers_pointer_and_touch_ops() {
    let mut move_abs = op(MioInputOpKind::PointerMoveAbs);
    move_abs.region_id = 7;
    move_abs.x = 12.5;
    move_abs.y = -3.25;
    assert_eq!(
        unsafe { c_op_to_proto(&move_abs) },
        Ok(InputOp::PointerMoveAbs {
            region_id: 7,
            x: 12.5,
            y: -3.25
        })
    );

    let mut move_rel = op(MioInputOpKind::PointerMoveRel);
    move_rel.x = 1.0;
    move_rel.y = -2.0;
    assert_eq!(
        unsafe { c_op_to_proto(&move_rel) },
        Ok(InputOp::PointerMoveRel { dx: 1.0, dy: -2.0 })
    );

    let mut button = op(MioInputOpKind::PointerButton);
    button.code = MouseButton::Left.as_u16() as u32;
    button.state = KeyState::Down.as_u8();
    assert_eq!(
        unsafe { c_op_to_proto(&button) },
        Ok(InputOp::PointerButton {
            button: MouseButton::Left,
            state: KeyState::Down
        })
    );

    let mut scroll = op(MioInputOpKind::PointerScroll);
    scroll.x = 0.0;
    scroll.y = 120.0;
    scroll.state = ScrollUnit::Pixels.as_u8();
    assert_eq!(
        unsafe { c_op_to_proto(&scroll) },
        Ok(InputOp::PointerScroll {
            dx: 0.0,
            dy: 120.0,
            unit: ScrollUnit::Pixels
        })
    );

    let mut touch = op(MioInputOpKind::TouchContact);
    touch.region_id = 3;
    touch.code = 42;
    touch.state = TouchPhase::Move.as_u8();
    touch.x = 5.0;
    touch.y = 6.0;
    touch.modifiers = 512;
    assert_eq!(
        unsafe { c_op_to_proto(&touch) },
        Ok(InputOp::TouchContact {
            contact_id: 42,
            phase: TouchPhase::Move,
            region_id: 3,
            x: 5.0,
            y: 6.0,
            pressure: 512
        })
    );

    let mut key = op(MioInputOpKind::KeyEvent);
    key.code = 0x04;
    key.state = KeyState::Down.as_u8();
    key.modifiers = 0x0002;
    assert_eq!(
        unsafe { c_op_to_proto(&key) },
        Ok(InputOp::KeyEvent {
            usage: 0x04,
            state: KeyState::Down,
            modifiers: 0x0002
        })
    );
}

#[test]
fn input_op_conversion_handles_utf8_text_commit() {
    let text = c_string("héllo 世界");
    let mut commit = op(MioInputOpKind::TextCommit);
    commit.text = text.as_ptr();
    commit.state = TextCommitMode::ReplaceValue.as_u8();
    assert_eq!(
        unsafe { c_op_to_proto(&commit) },
        Ok(InputOp::TextCommit {
            text: "héllo 世界".to_owned(),
            mode: TextCommitMode::ReplaceValue
        })
    );

    let mut missing_text = op(MioInputOpKind::TextCommit);
    missing_text.text = ptr::null();
    assert_eq!(
        unsafe { c_op_to_proto(&missing_text) },
        Err(MioStatus::NullPointer)
    );

    let invalid = [0xFFu8, 0x00];
    let mut bad_utf8 = op(MioInputOpKind::TextCommit);
    bad_utf8.text = invalid.as_ptr().cast();
    assert_eq!(
        unsafe { c_op_to_proto(&bad_utf8) },
        Err(MioStatus::InvalidArg)
    );
}

#[test]
fn input_op_conversion_handles_semantic_action() {
    assert_eq!(
        MioInputOpKind::from_u8(8),
        Some(MioInputOpKind::SemanticAction)
    );
    assert_eq!(MioInputOpKind::SemanticAction.as_u8(), 8);

    let locator = c_string("automation-id=submit");
    let mut semantic = op(MioInputOpKind::SemanticAction);
    semantic.text = locator.as_ptr();
    semantic.state = SemanticActionKind::Invoke.as_u8();
    assert_eq!(
        unsafe { c_op_to_proto(&semantic) },
        Ok(InputOp::SemanticAction {
            action: SemanticActionKind::Invoke,
            element_locator: b"automation-id=submit".to_vec()
        })
    );

    let mut null_locator = op(MioInputOpKind::SemanticAction);
    null_locator.state = SemanticActionKind::Select.as_u8();
    assert_eq!(
        unsafe { c_op_to_proto(&null_locator) },
        Ok(InputOp::SemanticAction {
            action: SemanticActionKind::Select,
            element_locator: Vec::new()
        })
    );

    let invalid = [0xFFu8, 0x00];
    let mut bad_utf8 = op(MioInputOpKind::SemanticAction);
    bad_utf8.text = invalid.as_ptr().cast();
    bad_utf8.state = SemanticActionKind::Invoke.as_u8();
    assert_eq!(
        unsafe { c_op_to_proto(&bad_utf8) },
        Err(MioStatus::InvalidArg)
    );

    let mut bad_state = op(MioInputOpKind::SemanticAction);
    bad_state.state = 0;
    assert_eq!(
        unsafe { c_op_to_proto(&bad_state) },
        Err(MioStatus::InvalidArg)
    );
    bad_state.state = 6;
    assert_eq!(
        unsafe { c_op_to_proto(&bad_state) },
        Err(MioStatus::InvalidArg)
    );
}

#[test]
fn input_op_conversion_rejects_nan_and_invalid_codes() {
    for kind in [
        MioInputOpKind::PointerMoveAbs,
        MioInputOpKind::PointerMoveRel,
        MioInputOpKind::PointerScroll,
        MioInputOpKind::TouchContact,
    ] {
        let mut bad = op(kind);
        bad.x = f32::NAN;
        assert_eq!(unsafe { c_op_to_proto(&bad) }, Err(MioStatus::InvalidArg));

        let mut infinite = op(kind);
        infinite.y = f32::INFINITY;
        assert_eq!(
            unsafe { c_op_to_proto(&infinite) },
            Err(MioStatus::InvalidArg)
        );
    }

    for invalid_kind in [0u8, 255u8] {
        let mut raw = op(MioInputOpKind::PointerMoveAbs);
        raw.kind = invalid_kind;
        assert_eq!(unsafe { c_op_to_proto(&raw) }, Err(MioStatus::InvalidArg));
    }

    let mut bad_button = op(MioInputOpKind::PointerButton);
    bad_button.code = 99;
    bad_button.state = KeyState::Down.as_u8();
    assert_eq!(
        unsafe { c_op_to_proto(&bad_button) },
        Err(MioStatus::InvalidArg)
    );

    let mut repeat_button = op(MioInputOpKind::PointerButton);
    repeat_button.code = MouseButton::Left.as_u16() as u32;
    repeat_button.state = KeyState::Repeat.as_u8();
    assert_eq!(
        unsafe { c_op_to_proto(&repeat_button) },
        Err(MioStatus::InvalidArg)
    );

    let mut bad_state = op(MioInputOpKind::KeyEvent);
    bad_state.state = 9;
    assert_eq!(
        unsafe { c_op_to_proto(&bad_state) },
        Err(MioStatus::InvalidArg)
    );

    let mut bad_phase = op(MioInputOpKind::TouchContact);
    bad_phase.state = 9;
    assert_eq!(
        unsafe { c_op_to_proto(&bad_phase) },
        Err(MioStatus::InvalidArg)
    );
}

#[test]
fn event_conversion_covers_every_event_kind() {
    let human = Message::HumanActivity(HumanActivity {
        workspace_id: 1,
        kind: HumanActivityKind::Keyboard,
        region_id: 9,
        x: 10.5,
        y: 20.5,
    });
    let event = proto_event_to_c(&human);
    assert_eq!(event.kind, MioEventKind::HumanActivity.as_u8());
    assert_eq!(event.workspace_id, 1);
    assert_eq!(event.code, u32::from(HumanActivityKind::Keyboard.as_u8()));
    assert_eq!(event.x, 10.5);
    assert_eq!(event.y, 20.5);

    let yield_event = Message::SeatYield(SeatYield {
        seat_id: 5,
        reason: YieldReason::UserHotkey,
        resume_after_ms: 250,
    });
    let event = proto_event_to_c(&yield_event);
    assert_eq!(event.kind, MioEventKind::SeatYield.as_u8());
    assert_eq!(event.seat_id, 5);
    assert_eq!(event.code, u32::from(YieldReason::UserHotkey.as_u8()));

    let resume = Message::SeatResume(SeatResume { seat_id: 6 });
    let event = proto_event_to_c(&resume);
    assert_eq!(event.kind, MioEventKind::SeatResume.as_u8());
    assert_eq!(event.seat_id, 6);

    let tier_changed = Message::DeliveryTierChanged(mio_proto::DeliveryTierChanged {
        seat_id: 7,
        window_id: 0xABCD,
        new_tier: DeliveryTier::SyntheticPointer,
        reason: TierChangeReason::FallbackActivated,
    });
    let event = proto_event_to_c(&tier_changed);
    assert_eq!(event.kind, MioEventKind::DeliveryTierChanged.as_u8());
    assert_eq!(event.seat_id, 7);
    assert_eq!(event.window_id, 0xABCD);
    assert_eq!(
        event.code,
        u32::from(DeliveryTier::SyntheticPointer.as_u8())
    );

    let blocked = Message::PolicyBlocked(PolicyBlocked {
        seat_id: 8,
        window_id: 0x1234,
        policy_reason: PolicyReason::ProtectedProcess,
    });
    let event = proto_event_to_c(&blocked);
    assert_eq!(event.kind, MioEventKind::PolicyBlocked.as_u8());
    assert_eq!(event.seat_id, 8);
    assert_eq!(event.window_id, 0x1234);
    assert_eq!(
        event.code,
        u32::from(PolicyReason::ProtectedProcess.as_u16())
    );

    let stop = proto_event_to_c(&Message::EmergencyStop);
    assert_eq!(stop.kind, MioEventKind::EmergencyStop.as_u8());

    let non_event = proto_event_to_c(&Message::ListWorkspaces);
    assert_eq!(non_event.kind, MioEventKind::None.as_u8());
}

#[test]
fn status_codes_map_from_client_errors() {
    assert_eq!(MioStatus::Ok.as_i32(), 0);
    assert_eq!(MioStatus::NullPointer.as_i32(), -2);
    assert_eq!(MioStatus::Panic.as_i32(), -6);
    assert_eq!(MioStatus::BackendFault.as_i32(), 10);
    assert!(MioStatus::Ok.is_ok());

    assert_eq!(
        MioStatus::from(&ClientError::DaemonError(
            ErrorCode::PolicyBlocked,
            "x".into()
        )),
        MioStatus::PolicyBlocked
    );
    assert_eq!(
        MioStatus::from(&ClientError::DaemonError(
            ErrorCode::RateLimited,
            "x".into()
        )),
        MioStatus::RateLimited
    );
    assert_eq!(
        MioStatus::from(&ClientError::Disconnected),
        MioStatus::Disconnected
    );
    assert_eq!(
        MioStatus::from(&ClientError::InvalidEndpoint("bad".into())),
        MioStatus::InvalidArg
    );
}
