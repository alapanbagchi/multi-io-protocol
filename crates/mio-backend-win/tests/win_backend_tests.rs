//! Unit and smoke tests for the Windows backend's pure logic and discovery.

use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use mio_core::{BoundTarget, PlatformBackend};
use mio_proto::{
    DeliveryTier, OsKind, Region, TargetKind, WorkspaceKind, CAP_CAPTURE_EXCLUDE, CAP_KEYBOARD_RAW,
    CAP_MULTI_TOUCH, CAP_OVERLAY, CAP_POINTER_ABS, CAP_POINTER_REL, CAP_SEMANTIC_UI,
    CAP_TEXT_COMMIT, SHARED_DESKTOP_WORKSPACE_ID,
};

use mio_backend_win::{hid_to_cdp_code, hid_to_win_key};

#[cfg(windows)]
use mio_backend_win::{
    enable_per_monitor_dpi_awareness, enumerate_regions, enumerate_windows, parse_locator,
    physical_to_normalized, physical_to_region, region_to_physical, HumanWatcher, LocatorKind,
    WindowsBackend, WindowsBackendConfig,
};

#[test]
fn hid_letter_and_modifier_mapping_is_correct() {
    let a = hid_to_win_key(mio_proto::HID_KEY_A).expect("A mapping");
    assert_eq!(a.vk, 0x41);
    assert_eq!(a.scan_code, 0x1E);
    assert!(!a.extended);

    let right_ctrl = hid_to_win_key(mio_proto::HID_KEY_RCTRL).expect("RCTRL mapping");
    assert_eq!(right_ctrl.vk, 0xA3);
    assert_eq!(right_ctrl.scan_code, 0x1D);
    assert!(right_ctrl.extended);

    let f12 = hid_to_win_key(mio_proto::HID_KEY_F12).expect("F12 mapping");
    assert_eq!(f12.vk, 0x7B);
    assert_eq!(f12.scan_code, 0x58);

    let right_arrow = hid_to_win_key(mio_proto::HID_KEY_ARROW_RIGHT).expect("arrow");
    assert_eq!(right_arrow.vk, 0x27);
    assert!(right_arrow.extended);

    assert!(hid_to_win_key(0xFFFF).is_none());
}

#[test]
fn hid_cdp_mapping_returns_key_code_and_vk() {
    assert_eq!(
        hid_to_cdp_code(mio_proto::HID_KEY_A),
        Some(("a", "KeyA", 0x41))
    );
    assert_eq!(
        hid_to_cdp_code(mio_proto::HID_KEY_ENTER),
        Some(("Enter", "Enter", 0x0D))
    );
    assert_eq!(
        hid_to_cdp_code(mio_proto::HID_KEY_ARROW_LEFT),
        Some(("ArrowLeft", "ArrowLeft", 0x25))
    );
    assert!(hid_to_cdp_code(0xFFFF).is_none());
}

fn test_regions() -> Vec<Region> {
    // Primary 1920x1080 at 100% DPI.
    let primary = Region {
        region_id: 1,
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        scale_x_fp16: 65_536,
        scale_y_fp16: 65_536,
        refresh_mhz: 60_000,
        flags: 0,
        name: "PRIMARY".to_owned(),
    };
    // Secondary monitor left of primary at negative offset, 150% DPI
    // (2560x1440 physical => 1707x960 logical at 96-DPI baseline).
    let secondary = Region {
        region_id: 2,
        x: -2560,
        y: 0,
        width: 1707,
        height: 960,
        scale_x_fp16: 98_304,
        scale_y_fp16: 98_304,
        refresh_mhz: 60_000,
        flags: 0,
        name: "LEFT".to_owned(),
    };
    vec![primary, secondary]
}

#[test]
fn region_to_physical_applies_negative_offsets_and_dpi_scale() {
    let regions = test_regions();
    assert_eq!(
        region_to_physical(&regions, 1, 100.0, 50.0),
        Some((100, 50))
    );
    assert_eq!(
        region_to_physical(&regions, 2, 100.0, 50.0),
        Some((-2410, 75))
    );
    assert_eq!(region_to_physical(&regions, 99, 0.0, 0.0), None);
    assert_eq!(region_to_physical(&regions, 1, f32::NAN, 0.0), None);
}

#[test]
fn physical_to_region_roundtrips_multi_monitor_effective_bounds() {
    let regions = test_regions();
    let hit = physical_to_region(&regions, -2410, 75).expect("secondary hit");
    assert_eq!(hit.0, 2);
    assert!((hit.1 - 100.0).abs() < 0.01);
    assert!((hit.2 - 50.0).abs() < 0.01);

    let boundary = physical_to_region(&regions, -2560, 0).expect("left edge");
    assert_eq!(boundary.0, 2);
    assert!(boundary.1.abs() < 0.01);
    assert!(boundary.2.abs() < 0.01);

    let primary_hit = physical_to_region(&regions, 0, 0).expect("primary origin");
    assert_eq!(primary_hit.0, 1);
    assert_eq!(physical_to_region(&regions, 5000, 5000), None);
}

#[test]
fn physical_to_normalized_stays_in_u16_range() {
    let (nx, ny) = physical_to_normalized(-100_000, 100_000);
    assert!((0..=65_535).contains(&nx));
    assert!((0..=65_535).contains(&ny));
    let (cx, cy) = physical_to_normalized(100, 100);
    assert!((0..=65_535).contains(&cx));
    assert!((0..=65_535).contains(&cy));
}

#[cfg(windows)]
#[test]
fn enumerate_regions_returns_at_least_primary_region() {
    let regions = enumerate_regions();
    assert!(!regions.is_empty(), "expected at least one monitor region");
    assert!(regions.iter().all(|r| r.region_id != 0));
    assert!(regions.iter().all(|r| r.width > 0 && r.height > 0));
}

#[cfg(windows)]
#[test]
fn enumerate_windows_succeeds_cleanly() {
    let windows = enumerate_windows();
    // Enumeration must never panic; on an interactive desktop it usually finds
    // shell windows, but an empty list is still structurally valid.
    for window in &windows {
        assert!(window.bounds.width > 0);
        assert!(window.bounds.height > 0);
    }
}

#[cfg(windows)]
#[test]
fn backend_lists_shared_desktop_workspace_and_capabilities() {
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    assert_eq!(backend.os_kind(), OsKind::Windows);
    let caps = backend.daemon_capabilities();
    let expected = CAP_POINTER_ABS
        | CAP_POINTER_REL
        | CAP_MULTI_TOUCH
        | CAP_KEYBOARD_RAW
        | CAP_TEXT_COMMIT
        | CAP_SEMANTIC_UI
        | CAP_OVERLAY
        | CAP_CAPTURE_EXCLUDE;
    assert_eq!(caps & expected, expected);

    let workspaces = backend.list_workspaces().expect("workspaces");
    assert_eq!(workspaces.len(), 1);
    let workspace = &workspaces[0];
    assert_eq!(workspace.workspace_id, SHARED_DESKTOP_WORKSPACE_ID);
    assert_eq!(workspace.kind, WorkspaceKind::SharedDesktop);
    assert!(!workspace.regions.is_empty());
}

#[cfg(windows)]
#[test]
fn cdp_endpoint_resolves_to_semantic_direct_tier() {
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let probe = backend
        .resolve_target(
            SHARED_DESKTOP_WORKSPACE_ID,
            TargetKind::CdpEndpoint,
            b"ws://127.0.0.1:9222/devtools/page/1",
        )
        .expect("CDP endpoint resolves");
    assert_eq!(probe.suggested_tier, DeliveryTier::SemanticDirect);
    assert_eq!(probe.target.kind, TargetKind::CdpEndpoint);
    assert_eq!(
        probe.target.cdp_url.as_deref(),
        Some("ws://127.0.0.1:9222/devtools/page/1")
    );
}

#[cfg(windows)]
#[test]
fn resolve_target_none_and_invalid_inputs_are_handled() {
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let probe = backend
        .resolve_target(SHARED_DESKTOP_WORKSPACE_ID, TargetKind::None, &[])
        .expect("workspace-wide target");
    assert_eq!(probe.target.kind, TargetKind::None);
    assert!(probe.target.window_id.is_none());

    assert!(backend
        .resolve_target(
            SHARED_DESKTOP_WORKSPACE_ID,
            TargetKind::CdpEndpoint,
            b"http://x"
        )
        .is_err());
    assert!(backend
        .resolve_target(SHARED_DESKTOP_WORKSPACE_ID, TargetKind::Pid, &[0, 0, 0, 0])
        .is_err());
}

#[cfg(windows)]
#[test]
fn release_inputs_with_empty_ops_is_noop() {
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let target = BoundTarget::workspace_wide();
    backend
        .release_inputs(1, SHARED_DESKTOP_WORKSPACE_ID, &target, &[])
        .expect("empty release succeeds");
}

#[cfg(windows)]
#[test]
fn human_watcher_starts_and_stops_cleanly() {
    let last = Arc::new(AtomicU64::new(0));
    let (events_tx, _events_rx) = tokio::sync::mpsc::unbounded_channel();
    let watcher = HumanWatcher::start(Arc::clone(&last), events_tx).expect("watcher starts");
    drop(watcher);
}

#[cfg(windows)]
#[test]
fn resolve_target_pid_for_current_process_is_not_elevated_uipi() {
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let pid = std::process::id();
    let probe = backend
        .resolve_target(
            SHARED_DESKTOP_WORKSPACE_ID,
            TargetKind::Pid,
            &pid.to_le_bytes(),
        )
        .expect("current pid resolves");
    assert_eq!(probe.target.kind, TargetKind::Pid);
    assert_eq!(probe.target.pid, Some(pid));
    assert!(!probe.security.is_elevated_uipi);
    assert!(!probe.security.is_protected_process);
}

#[cfg(windows)]
#[test]
fn enable_per_monitor_dpi_awareness_never_panics() {
    let first = enable_per_monitor_dpi_awareness();
    let second = enable_per_monitor_dpi_awareness();
    let _ = (first, second);
}

#[cfg(windows)]
#[test]
fn refresh_regions_returns_non_empty_regions_for_shared_desktop() {
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let regions = backend
        .refresh_regions(1)
        .expect("shared desktop regions refresh");
    assert!(!regions.is_empty(), "expected at least one monitor region");
    assert_eq!(backend.refresh_regions(999), None);
}

#[cfg(windows)]
#[test]
fn parse_locator_supports_id_name_and_plain_forms() {
    assert_eq!(
        parse_locator("id:save-btn"),
        (LocatorKind::AutomationId, "save-btn")
    );
    assert_eq!(
        parse_locator("name:Save File"),
        (LocatorKind::Name, "Save File")
    );
    assert_eq!(parse_locator("  Submit  "), (LocatorKind::Plain, "Submit"));
    assert_eq!(
        parse_locator("id:  trimmed  "),
        (LocatorKind::AutomationId, "trimmed")
    );
}

#[cfg(windows)]
#[test]
fn dispatch_empty_frame_reports_resolved_tier_and_cursor() {
    use mio_core::DispatchContext;

    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let target = BoundTarget::workspace_wide();
    let ctx = DispatchContext {
        session_id: 1,
        seat_id: 7,
        workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
        allow_serialized_fallback: false,
        bound_target: &target,
        resolved_tier: DeliveryTier::SyntheticPointer,
        cursor_region_id: 1,
        cursor_x: 12.5,
        cursor_y: 34.0,
    };
    let outcome = backend.dispatch_frame(&ctx, &[]).expect("empty frame");
    assert_eq!(outcome.applied_tier, DeliveryTier::SyntheticPointer);
    assert_eq!(outcome.new_cursor_region_id, 1);
    assert!((outcome.new_cursor_x - 12.5).abs() < f32::EPSILON);
    assert!((outcome.new_cursor_y - 34.0).abs() < f32::EPSILON);
}

#[cfg(windows)]
#[test]
fn cdp_endpoint_enforces_loopback_only() {
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let remote = [
        &b"ws://example.com:9222/devtools/page/1"[..],
        b"ws://192.168.1.10:9222/devtools/page/1",
        b"ws://localhost.evil:9222/devtools/page/1",
        b"wss://127.0.0.1.evil/devtools/page/1",
    ];
    for url in remote {
        let err = backend
            .resolve_target(SHARED_DESKTOP_WORKSPACE_ID, TargetKind::CdpEndpoint, url)
            .expect_err("remote CDP endpoint must be rejected");
        assert!(
            matches!(err, mio_core::BackendError::Unsupported(_)),
            "unexpected error: {err:?}"
        );
        assert!(
            err.to_string()
                .contains("CDP endpoint must target loopback (127.0.0.1, [::1], or localhost)"),
            "unexpected message: {err}"
        );
    }
    let local = [
        &b"ws://127.0.0.1:9222/devtools/page/1"[..],
        b"ws://localhost:9222/devtools/page/1",
        b"ws://[::1]:9222/devtools/page/1",
        b"wss://127.0.0.1:9222/devtools/page/1",
    ];
    for url in local {
        backend
            .resolve_target(SHARED_DESKTOP_WORKSPACE_ID, TargetKind::CdpEndpoint, url)
            .expect("loopback CDP endpoint resolves");
    }
}

#[cfg(windows)]
#[test]
fn binary_window_id_with_ascii_digit_bytes_is_not_decimal() {
    let raw = *b"12345678";
    let expected = u64::from_le_bytes(raw);
    assert_ne!(expected, 12_345_678);
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let err = backend
        .resolve_target(SHARED_DESKTOP_WORKSPACE_ID, TargetKind::WindowId, &raw)
        .expect_err("arbitrary binary window id is not a live window");
    let message = err.to_string();
    assert!(
        message.contains(&expected.to_string()),
        "expected parsed binary id {expected}, got {message}"
    );
    assert!(
        !message.contains("window 12345678"),
        "binary id was misparsed as decimal: {message}"
    );
}

#[cfg(windows)]
#[test]
fn region_capture_returns_bounded_png() {
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let frame = backend
        .capture_target(SHARED_DESKTOP_WORKSPACE_ID, 0, 1, 320)
        .expect("region capture succeeds");
    assert_eq!(frame.mime_type, "image/png");
    assert!(frame.width > 0 && frame.width <= 320);
    assert!(frame.height > 0);
    assert!(frame.data.len() <= mio_proto::MAX_CAPTURE_BYTES);
    assert_eq!(&frame.data[..8], b"\x89PNG\r\n\x1a\n");
}

#[cfg(windows)]
#[test]
fn shm_ring_open_drain_and_seat_destroy_cleanup() {
    use std::mem::size_of;
    use std::sync::atomic::{AtomicU32, Ordering};

    use mio_backend_win::shm_record_to_input_op;
    use mio_proto::shm::{
        shm_ring_total_bytes, ShmInputRecord, ShmRingHeader, SHM_OP_POINTER_MOVE_ABS,
    };
    use mio_proto::SHM_MAGIC;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Memory::{
        MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
    };
    use windows::Win32::System::Threading::{OpenEventW, EVENT_MODIFY_STATE};

    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let ready = backend.open_shm_ring(42, 8).expect("open shm ring");
    assert_eq!(ready.seat_id, 42);
    assert_eq!(
        ready.ring_bytes,
        shm_ring_total_bytes(8).expect("ring bytes fit")
    );
    assert!(ready.shm_descriptor.starts_with("Local\\mio-shm-"));

    let name = HSTRING::from(&ready.shm_descriptor);
    let mapping = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, &name) }
        .expect("ring mapping exists");
    let view = unsafe {
        MapViewOfFile(
            mapping,
            FILE_MAP_ALL_ACCESS,
            0,
            0,
            ready.ring_bytes as usize,
        )
    };
    assert!(!view.Value.is_null(), "mapped ring view must be non-null");
    let base = view.Value.cast::<u8>();
    let header = base.cast::<ShmRingHeader>();
    let records = unsafe { base.add(size_of::<ShmRingHeader>()) }.cast::<ShmInputRecord>();
    unsafe {
        let h = &*header;
        assert_eq!(h.magic, SHM_MAGIC);
        assert_eq!(h.version, 1);
        assert_eq!(h.capacity, 8);
        assert_eq!(h.seat_id, 42);
        assert_eq!(h.write_idx, 0);
        assert_eq!(h.read_idx, 0);
        let record = ShmInputRecord {
            op_tag: SHM_OP_POINTER_MOVE_ABS,
            flags: 0,
            seat_id: 42,
            frame_seq: 1,
            region_id: 1,
            x: 12.5,
            y: 34.5,
            dx: 0.0,
            dy: 0.0,
            timestamp_ns: 1,
            sequence: 1,
            reserved: [0; 16],
        };
        std::ptr::write(records, record);
        let write_ptr = std::ptr::addr_of!((*header).write_idx).cast::<AtomicU32>();
        (&*write_ptr).store(1, Ordering::Release);
    }

    let drained = backend.drain_shm_records();
    assert_eq!(drained.len(), 1);
    assert_eq!(drained[0].0, 42);
    assert_eq!(drained[0].1.op_tag, SHM_OP_POINTER_MOVE_ABS);
    assert!((drained[0].1.x - 12.5).abs() < f32::EPSILON);
    assert!((drained[0].1.y - 34.5).abs() < f32::EPSILON);
    let mapped = shm_record_to_input_op(&drained[0].1).expect("record converts to input op");
    match mapped {
        mio_proto::InputOp::PointerMoveAbs { region_id, x, y } => {
            assert_eq!(region_id, 1);
            assert!((x - 12.5).abs() < f32::EPSILON);
            assert!((y - 34.5).abs() < f32::EPSILON);
        }
        other => panic!("unexpected input op: {other:?}"),
    }
    unsafe {
        let read_ptr = std::ptr::addr_of!((*header).read_idx).cast::<AtomicU32>();
        assert_eq!((&*read_ptr).load(Ordering::Acquire), 1);
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(mapping);
    }

    backend.on_seat_destroyed(42);
    let reopened = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, &name) };
    assert!(reopened.is_err(), "mapping must be removed on seat destroy");
    let event_name = HSTRING::from(format!("{}-evt", ready.shm_descriptor));
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &event_name) };
    assert!(event.is_err(), "event must be removed on seat destroy");
}

#[cfg(windows)]
#[test]
fn isolated_session_workspace_lifecycle() {
    use mio_proto::{CreateWorkspace, WorkspaceKind};

    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let request = CreateWorkspace {
        kind: WorkspaceKind::IsolatedSession,
        width: 1280,
        height: 720,
        scale_fp16: 65_536,
        label: "agent".to_owned(),
    };
    let created = backend
        .create_workspace(&request)
        .expect("isolated session workspace created");
    assert!(created.workspace_id >= 2);
    assert_eq!(created.kind, WorkspaceKind::IsolatedSession);
    assert_eq!(created.regions.len(), 1);
    let region = &created.regions[0];
    assert_eq!(region.x, 0);
    assert_eq!(region.y, 0);
    assert_eq!(region.width, 1280);
    assert_eq!(region.height, 720);
    assert_eq!(region.scale_x_fp16, 65_536);
    assert_eq!(region.scale_y_fp16, 65_536);
    assert_eq!(
        created.capture_descriptor.as_deref(),
        Some(format!("mio-isolated-session:{}", created.workspace_id).as_str())
    );

    let listed = backend.list_workspaces().expect("list workspaces");
    assert_eq!(listed.len(), 2);
    assert!(listed
        .iter()
        .any(|workspace| workspace.workspace_id == created.workspace_id));

    backend
        .destroy_workspace(created.workspace_id)
        .expect("destroy workspace");
    let listed = backend.list_workspaces().expect("list workspaces");
    assert_eq!(listed.len(), 1);
    assert!(!listed
        .iter()
        .any(|workspace| workspace.workspace_id == created.workspace_id));
    assert!(backend.destroy_workspace(created.workspace_id).is_err());
}

#[cfg(windows)]
#[test]
fn inspect_window_uses_cached_properties_on_live_win32_window() {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use mio_proto::{UI_PATTERN_INVOKE, UI_PATTERN_VALUE};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        PostMessageW, PostQuitMessage, RegisterClassExW, ShowWindow, TranslateMessage,
        ES_AUTOHSCROLL, HMENU, MSG, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE,
        WNDCLASSEXW, WS_CHILD, WS_EX_NOACTIVATE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    static NEXT_CLASS_ID: AtomicU64 = AtomicU64::new(1);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_CLOSE {
            // SAFETY: This fixture owns `hwnd` on its message-loop thread.
            unsafe {
                let _ = DestroyWindow(hwnd);
                PostQuitMessage(0);
            }
            return LRESULT(0);
        }
        // SAFETY: Default handling for messages this fixture does not consume.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    let (tx, rx) = std::sync::mpsc::channel::<u64>();
    let pump = thread::spawn(move || {
        let id = NEXT_CLASS_ID.fetch_add(1, Ordering::Relaxed);
        let class_name = wide(&format!("MioInspectCacheFixture{id}"));
        let title = wide("Mio Cached Inspect Fixture");
        let button_class = wide("BUTTON");
        let button_text = wide("Press Me");
        let module = unsafe { GetModuleHandleW(PCWSTR::null()) }.expect("module handle");
        let instance = HINSTANCE(module.0);
        let class = WNDCLASSEXW {
            cbSize: u32::try_from(size_of::<WNDCLASSEXW>()).expect("size fits u32"),
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            lpszClassName: PCWSTR::from_raw(class_name.as_ptr()),
            ..Default::default()
        };
        assert_ne!(unsafe { RegisterClassExW(&class) }, 0, "RegisterClassExW");
        // SAFETY: Pointers refer to live UTF-16 buffers for this call.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                PCWSTR::from_raw(class_name.as_ptr()),
                PCWSTR::from_raw(title.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                40,
                40,
                360,
                240,
                None::<&HWND>,
                None::<&HMENU>,
                instance,
                None::<*const c_void>,
            )
        }
        .expect("CreateWindowExW parent");
        let button_style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        // SAFETY: `hwnd` is a live parent window and pointers are valid.
        let _button = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR::from_raw(button_class.as_ptr()),
                PCWSTR::from_raw(button_text.as_ptr()),
                button_style,
                20,
                20,
                120,
                40,
                Some(&hwnd),
                None::<&HMENU>,
                instance,
                None::<*const c_void>,
            )
        }
        .expect("CreateWindowExW button");
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        tx.send(hwnd.0 as usize as u64).expect("send hwnd");
        let mut msg = MSG::default();
        loop {
            // SAFETY: `msg` is a valid out pointer on the owning thread.
            let result = unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) };
            if result.0 <= 0 {
                break;
            }
            // SAFETY: `msg` was filled by GetMessageW.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });

    let hwnd = rx.recv().expect("fixture window handle");
    let backend =
        WindowsBackend::new(WindowsBackendConfig::default()).expect("backend initializes");
    let started = Instant::now();
    let elements = backend
        .inspect_window(SHARED_DESKTOP_WORKSPACE_ID, hwnd, 4, 64)
        .expect("cached inspect succeeds");
    let elapsed = started.elapsed();

    assert!(!elements.is_empty(), "inspection includes root element");
    let root = &elements[0];
    assert_eq!(root.depth, 0);
    assert_eq!(root.name, "Mio Cached Inspect Fixture");
    assert!(root.bounds.width > 0 && root.bounds.height > 0);
    let button = elements
        .iter()
        .find(|element| element.name == "Press Me")
        .expect("cached child button is present");
    assert_eq!(button.depth, 1);
    assert_eq!(button.control_type, "Button");
    assert_ne!(button.patterns & UI_PATTERN_INVOKE, 0);
    assert_eq!(button.patterns & UI_PATTERN_VALUE, 0);
    assert!(
        elapsed < Duration::from_secs(5),
        "cached inspect took too long: {elapsed:?}"
    );

    let shallow = backend
        .inspect_window(SHARED_DESKTOP_WORKSPACE_ID, hwnd, 0, 64)
        .expect("depth-zero inspect succeeds");
    assert_eq!(shallow.len(), 1);
    assert_eq!(shallow[0].depth, 0);

    let bounded = backend
        .inspect_window(SHARED_DESKTOP_WORKSPACE_ID, hwnd, 4, 1)
        .expect("element-limit inspect succeeds");
    assert_eq!(bounded.len(), 1);

    // SAFETY: `hwnd` is the fixture window; WM_CLOSE destroys it on its thread.
    let _ = unsafe {
        PostMessageW(
            HWND(hwnd as usize as *mut c_void),
            WM_CLOSE,
            WPARAM(0),
            LPARAM(0),
        )
    };
    pump.join().expect("fixture message loop exits");
}
