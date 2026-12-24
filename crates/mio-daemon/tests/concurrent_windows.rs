#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]
//! Live two-window concurrent multi-agent integration test for `mio-daemon`.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Barrier, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use mio_backend_win::{enable_per_monitor_dpi_awareness, enumerate_regions, physical_to_region};
use mio_client::{ClientConfig, ClientError, MioClient, ShmRingWriter};
use mio_daemon::{run_daemon, DaemonArgs};
use mio_proto::hid::{HID_KEY_BACKSPACE, HID_KEY_ENTER};
use mio_proto::shm::{ShmInputRecord, SHM_OP_POINTER_MOVE_ABS};
use mio_proto::{
    BindTarget, CreateSeat, ErrorCode, InputFrame, InputOp, KeyState, LeaseMode, MouseButton,
    OverlayConfig, Region, TargetBound, TargetKind, TextCommitMode, CAP_ALL, INVALID_ID,
    SHARED_DESKTOP_WORKSPACE_ID,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowRect, GetWindowTextW, PostMessageW, PostQuitMessage, RegisterClassExW, ShowWindow,
    BN_CLICKED, BS_PUSHBUTTON, ES_AUTOHSCROLL, HMENU, MSG, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_MOUSEMOVE, WNDCLASSEXW, WNDCLASS_STYLES, WS_BORDER,
    WS_CHILD, WS_EX_NOACTIVATE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const TEXT_A: &str = "Hello from Agent A!";
const TEXT_B: &str = "Greetings from Agent B!";
const WINDOW_WIDTH: i32 = 360;
const WINDOW_HEIGHT: i32 = 260;
const BUTTON_ID: usize = 101;
const MK_LBUTTON: usize = 0x0001;

fn test_daemon_args(pipe: String) -> DaemonArgs {
    DaemonArgs {
        pipe,
        config: None,
        no_overlay: true,
        no_human_watcher: true,
        no_tray: true,
        idle_threshold_ms: 1500,
        uia_timeout_ms: 500,
        privacy_redact: true,
        log_level: "warn".to_owned(),
        cursor_theme: "dart".to_owned(),
        cursor_theme_file: None,
        auth_token: None,
        auth_token_file: None,
        audit_log: None,
    }
}

#[derive(Debug, Default)]
struct WindowStats {
    clicks: AtomicU32,
    drag_moves: AtomicU32,
}

static WINDOW_STATS: OnceLock<Mutex<HashMap<u64, Arc<WindowStats>>>> = OnceLock::new();

fn stats_map() -> &'static Mutex<HashMap<u64, Arc<WindowStats>>> {
    WINDOW_STATS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn register_stats(hwnd: HWND, stats: Arc<WindowStats>) {
    stats_map()
        .lock()
        .expect("stats lock")
        .insert(hwnd_to_u64(hwnd), stats);
}

fn stats_for(hwnd: HWND) -> Option<Arc<WindowStats>> {
    stats_map()
        .lock()
        .expect("stats lock")
        .get(&hwnd_to_u64(hwnd))
        .cloned()
}

/// RAII test window whose message loop runs on a dedicated thread.
#[derive(Debug)]
struct TestWindow {
    hwnd: u64,
    edit_hwnd: u64,
    button_hwnd: u64,
    stats: Arc<WindowStats>,
    thread: Option<JoinHandle<()>>,
}

impl TestWindow {
    fn spawn(title: &str, x: i32, y: i32) -> Self {
        let (tx, rx) = mpsc::channel::<Result<(u64, u64, u64), String>>();
        let window_title = title.to_owned();
        let stats = Arc::new(WindowStats::default());
        let thread_stats = Arc::clone(&stats);
        let thread =
            thread::spawn(
                move || match create_test_window(&window_title, x, y, thread_stats) {
                    Ok((hwnd, edit, button)) => {
                        let _ = tx.send(Ok((
                            hwnd_to_u64(hwnd),
                            hwnd_to_u64(edit),
                            hwnd_to_u64(button),
                        )));
                        run_message_loop();
                    }
                    Err(err) => {
                        let _ = tx.send(Err(err));
                    }
                },
            );
        let (hwnd, edit_hwnd, button_hwnd) = match rx.recv() {
            Ok(Ok(handles)) => handles,
            Ok(Err(err)) => panic!("failed to create test window {title}: {err}"),
            Err(err) => panic!("test window {title} thread ended early: {err}"),
        };
        Self {
            hwnd,
            edit_hwnd,
            button_hwnd,
            stats,
            thread: Some(thread),
        }
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: The posted WM_CLOSE is handled by our own window procedure.
        let _ = unsafe { PostMessageW(hwnd_from_u64(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn create_test_window(
    title: &str,
    x: i32,
    y: i32,
    stats: Arc<WindowStats>,
) -> Result<(HWND, HWND, HWND), String> {
    static NEXT_CLASS: AtomicU32 = AtomicU32::new(1);
    let class_id = NEXT_CLASS.fetch_add(1, Ordering::Relaxed);
    let class_name = wide(&format!("MioConcurrentWindowClass{class_id}"));
    let title = wide(title);
    let edit_class = wide("EDIT");
    let button_class = wide("BUTTON");
    let button_text = wide("Click");
    // SAFETY: Requesting the module handle for the current executable.
    let module = unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map_err(|err| format!("GetModuleHandleW failed: {err}"))?;
    let instance = HINSTANCE(module.0);
    let window_class = WNDCLASSEXW {
        cbSize: u32::try_from(size_of::<WNDCLASSEXW>()).map_err(|err| err.to_string())?,
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: PCWSTR::from_raw(class_name.as_ptr()),
        ..Default::default()
    };
    // SAFETY: `window_class` and the class name buffer outlive this call.
    if unsafe { RegisterClassExW(&window_class) } == 0 {
        return Err("RegisterClassExW failed".to_owned());
    }
    // SAFETY: All pointers reference valid buffers for the duration of the call.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE,
            PCWSTR::from_raw(class_name.as_ptr()),
            PCWSTR::from_raw(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            WINDOW_WIDTH,
            WINDOW_HEIGHT,
            None::<&HWND>,
            None::<&HMENU>,
            instance,
            None,
        )
    }
    .map_err(|err| format!("CreateWindowExW failed: {err}"))?;
    register_stats(hwnd, stats);

    let edit_style = WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    // SAFETY: `hwnd` is valid and every pointer references live local buffers.
    let edit = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR::from_raw(edit_class.as_ptr()),
            PCWSTR::null(),
            edit_style,
            12,
            12,
            WINDOW_WIDTH - 24,
            40,
            Some(&hwnd),
            None::<&HMENU>,
            instance,
            None,
        )
    } {
        Ok(edit) => edit,
        Err(err) => {
            // SAFETY: `hwnd` was created above and has not been destroyed yet.
            let _ = unsafe { DestroyWindow(hwnd) };
            return Err(format!("CreateWindowExW EDIT failed: {err}"));
        }
    };
    let button_style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(BS_PUSHBUTTON as u32);
    let button_menu = HMENU(BUTTON_ID as *mut c_void);
    // SAFETY: `hwnd` is valid and every pointer references live local buffers.
    let button = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR::from_raw(button_class.as_ptr()),
            PCWSTR::from_raw(button_text.as_ptr()),
            button_style,
            12,
            64,
            120,
            32,
            Some(&hwnd),
            Some(&button_menu),
            instance,
            None,
        )
    } {
        Ok(button) => button,
        Err(err) => {
            // SAFETY: `hwnd` was created above and has not been destroyed yet.
            let _ = unsafe { DestroyWindow(hwnd) };
            return Err(format!("CreateWindowExW BUTTON failed: {err}"));
        }
    };
    // SAFETY: `hwnd` is a live top-level window created on this thread.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    Ok((hwnd, edit, button))
}

fn run_message_loop() {
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` is a valid out buffer for this thread's queue.
        let result = unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) };
        if result.0 <= 0 {
            break;
        }
        // Deliberately no TranslateMessage: targeted messages must be complete.
        // SAFETY: `msg` was populated by GetMessageW on this thread.
        unsafe {
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLOSE {
        stats_map()
            .lock()
            .expect("stats lock")
            .remove(&hwnd_to_u64(hwnd));
        // SAFETY: `hwnd` is our live test window owned by this thread.
        unsafe {
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
        }
        return LRESULT(0);
    }
    if msg == WM_COMMAND {
        let control_id = wparam.0 & 0xFFFF;
        let notification = ((wparam.0 >> 16) & 0xFFFF) as u32;
        if control_id == BUTTON_ID && notification == BN_CLICKED {
            if let Some(stats) = stats_for(hwnd) {
                stats.clicks.fetch_add(1, Ordering::SeqCst);
            }
        }
    }
    if msg == WM_MOUSEMOVE && (wparam.0 & MK_LBUTTON) != 0 {
        if let Some(stats) = stats_for(hwnd) {
            stats.drag_moves.fetch_add(1, Ordering::SeqCst);
        }
    }
    // SAFETY: Default handling for all non-close messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn edit_text(hwnd_raw: u64) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: `buffer` is writable and the handle refers to a live EDIT control.
    let len = unsafe { GetWindowTextW(hwnd_from_u64(hwnd_raw), &mut buffer) };
    if len <= 0 {
        return String::new();
    }
    let count = usize::try_from(len).unwrap_or(0).min(buffer.len());
    String::from_utf16_lossy(&buffer[..count])
}

fn control_center(hwnd_raw: u64) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: `rect` is writable and the handle is a live child control.
    unsafe { GetWindowRect(hwnd_from_u64(hwnd_raw), &mut rect) }.expect("GetWindowRect");
    ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2)
}

fn blank_client_point(hwnd_raw: u64, quarter: i32) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: `rect` is writable and the handle is a live top-level window.
    unsafe { GetClientRect(hwnd_from_u64(hwnd_raw), &mut rect) }.expect("GetClientRect");
    let mut point = POINT {
        x: rect.right * quarter / 4,
        y: rect.bottom.saturating_sub(20),
    };
    // SAFETY: `point` is valid and `hwnd` is the window owning client coords.
    let _ = unsafe { ClientToScreen(hwnd_from_u64(hwnd_raw), &mut point) };
    (point.x, point.y)
}

fn hwnd_to_u64(hwnd: HWND) -> u64 {
    hwnd.0 as usize as u64
}

fn hwnd_from_u64(raw: u64) -> HWND {
    HWND(raw as usize as *mut c_void)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn connect_agent(pipe: &str, name: &str) -> MioClient {
    let config = ClientConfig {
        endpoint: pipe.to_owned(),
        client_name: name.to_owned(),
        ..ClientConfig::default()
    };
    let client = MioClient::connect(config).expect("connect agent");
    assert_ne!(client.session_id(), 0);
    client
}

fn create_seat(client: &mut MioClient, label: &str) -> u32 {
    let created = client
        .create_seat(CreateSeat {
            workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
            label: label.to_owned(),
            requested_caps: CAP_ALL,
            flags: 0,
            overlay: OverlayConfig {
                visible: false,
                exclude_from_capture: true,
                rgba_color: 0,
                cursor_style: 0,
                badge_text: label.to_owned(),
                theme_json: String::new(),
            },
        })
        .expect("CreateSeat");
    assert_ne!(created.seat_id, INVALID_ID);
    created.seat_id
}

fn bind_exclusive(client: &mut MioClient, seat_id: u32, hwnd_raw: u64) -> TargetBound {
    client
        .bind_target(BindTarget {
            seat_id,
            target_kind: TargetKind::WindowId,
            target_ref: hwnd_raw.to_le_bytes().to_vec(),
            lease_mode: LeaseMode::Exclusive,
        })
        .expect("BindTarget")
}

fn submit_text(client: &mut MioClient, seat_id: u32, text: &str) {
    let ack = client
        .submit_frame(InputFrame {
            seat_id,
            frame_seq: 1,
            ops: vec![InputOp::TextCommit {
                text: text.to_owned(),
                mode: TextCommitMode::Append,
            }],
        })
        .expect("SubmitFrame");
    assert_eq!(ack.seat_id, seat_id);
    assert_eq!(ack.status, 0);
}

fn wait_for(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for window input"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn run_agent_a(
    pipe: &str,
    edit_hwnd: u64,
    top_hwnd: u64,
    ready: &Barrier,
    contention_done: &Barrier,
) {
    let mut client = connect_agent(pipe, "Agent-A");
    let seat_id = create_seat(&mut client, "Agent-A-seat");
    let bound = bind_exclusive(&mut client, seat_id, edit_hwnd);
    assert_ne!(bound.lease_id, INVALID_ID);
    ready.wait();
    contention_done.wait();

    submit_text(&mut client, seat_id, TEXT_A);
    let tree = client
        .inspect_window(SHARED_DESKTOP_WORKSPACE_ID, top_hwnd, 4, 32)
        .expect("InspectWindow");
    assert_eq!(tree.window_id, top_hwnd);
    assert!(
        !tree.elements.is_empty(),
        "ElementTree must contain at least one real UIA element"
    );
    let frame = client
        .capture_target(SHARED_DESKTOP_WORKSPACE_ID, top_hwnd, 0, 640)
        .expect("CaptureTarget");
    assert!(frame.data.len() >= 8);
    assert_eq!(&frame.data[..8], b"\x89PNG\r\n\x1a\n");

    let ready = client.open_shm_ring(seat_id, 16).expect("OpenShmRing");
    let writer = ShmRingWriter::from_ready(&ready).expect("open ShmRingWriter");
    let record = ShmInputRecord {
        op_tag: SHM_OP_POINTER_MOVE_ABS,
        seat_id,
        frame_seq: 1,
        region_id: 1,
        x: 10.0,
        y: 10.0,
        ..ShmInputRecord::default()
    };
    assert!(
        writer.try_push(&record),
        "ShmRingWriter::try_push must succeed"
    );
    drop(writer);
    thread::sleep(Duration::from_millis(80));
    client.destroy_seat(seat_id).expect("DestroySeat A");
    client.goodbye(0).expect("Goodbye A");
}

fn run_agent_b(
    pipe: &str,
    edit_hwnd: u64,
    contested_hwnd: u64,
    ready: &Barrier,
    contention_done: &Barrier,
) {
    let mut client = connect_agent(pipe, "Agent-B");
    let seat_id = create_seat(&mut client, "Agent-B-seat");
    let bound = bind_exclusive(&mut client, seat_id, edit_hwnd);
    assert_ne!(bound.lease_id, INVALID_ID);
    ready.wait();

    let contested = client.bind_target(BindTarget {
        seat_id,
        target_kind: TargetKind::WindowId,
        target_ref: contested_hwnd.to_le_bytes().to_vec(),
        lease_mode: LeaseMode::Exclusive,
    });
    match contested {
        Err(ClientError::DaemonError(ErrorCode::LeaseContested, _)) => {}
        other => panic!("expected LeaseContested error, got {other:?}"),
    }
    contention_done.wait();

    submit_text(&mut client, seat_id, TEXT_B);
    client.destroy_seat(seat_id).expect("DestroySeat B");
    client.goodbye(0).expect("Goodbye B");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_two_window_sessions_do_not_crosstalk() {
    let _ = enable_per_monitor_dpi_awareness();
    let window_a = TestWindow::spawn("MIO-Test-Window-A", 80, 80);
    let window_b = TestWindow::spawn("MIO-Test-Window-B", 480, 80);
    let edit_a = window_a.edit_hwnd;
    let edit_b = window_b.edit_hwnd;
    let top_a = window_a.hwnd;

    let pipe = format!(r"\\.\pipe\mio-concurrent-{}", process::id());
    let handle = run_daemon(test_daemon_args(pipe.clone()))
        .await
        .expect("start daemon");

    let ready = Arc::new(Barrier::new(2));
    let contention_done = Arc::new(Barrier::new(2));
    let pipe_a = pipe.clone();
    let pipe_b = pipe.clone();
    let ready_a = Arc::clone(&ready);
    let ready_b = Arc::clone(&ready);
    let contention_a = Arc::clone(&contention_done);
    let contention_b = Arc::clone(&contention_done);

    let agent_a = tokio::task::spawn_blocking(move || {
        run_agent_a(&pipe_a, edit_a, top_a, &ready_a, &contention_a);
    });
    let agent_b = tokio::task::spawn_blocking(move || {
        run_agent_b(&pipe_b, edit_b, edit_a, &ready_b, &contention_b);
    });
    let (res_a, res_b) = tokio::join!(agent_a, agent_b);

    tokio::time::sleep(Duration::from_millis(100)).await;
    let text_a = edit_text(edit_a);
    let text_b = edit_text(edit_b);
    let shutdown_outcome = handle.shutdown().await;
    drop(window_a);
    drop(window_b);

    res_a.expect("Agent-A task panicked");
    res_b.expect("Agent-B task panicked");
    shutdown_outcome.expect("clean daemon shutdown");
    assert_eq!(text_a, TEXT_A);
    assert_eq!(text_b, TEXT_B);
}

#[derive(Debug, Clone, Copy)]
struct LogicalPoint {
    region_id: u32,
    x: f32,
    y: f32,
}

impl LogicalPoint {
    fn to_op(self) -> InputOp {
        InputOp::PointerMoveAbs {
            region_id: self.region_id,
            x: self.x,
            y: self.y,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct WindowPoints {
    button: LogicalPoint,
    edit: LogicalPoint,
    drag_start: LogicalPoint,
    drag_end: LogicalPoint,
}

fn logical_point(regions: &[Region], px: i32, py: i32) -> LogicalPoint {
    let (region_id, x, y) = physical_to_region(regions, px, py).expect("point in a region");
    LogicalPoint { region_id, x, y }
}

fn window_points(window: &TestWindow, regions: &[Region]) -> WindowPoints {
    let (button_x, button_y) = control_center(window.button_hwnd);
    let (edit_x, edit_y) = control_center(window.edit_hwnd);
    let (start_x, start_y) = blank_client_point(window.hwnd, 1);
    let (end_x, end_y) = blank_client_point(window.hwnd, 3);
    WindowPoints {
        button: logical_point(regions, button_x, button_y),
        edit: logical_point(regions, edit_x, edit_y),
        drag_start: logical_point(regions, start_x, start_y),
        drag_end: logical_point(regions, end_x, end_y),
    }
}

#[derive(Debug)]
struct MultiTarget {
    top: u64,
    points: WindowPoints,
}

fn submit_ops(client: &mut MioClient, seat_id: u32, seq: &mut u32, ops: Vec<InputOp>) {
    *seq += 1;
    let ack = client
        .submit_frame(InputFrame {
            seat_id,
            frame_seq: *seq,
            ops,
        })
        .expect("SubmitFrame");
    assert_eq!(ack.seat_id, seat_id);
    assert_eq!(ack.status, 0);
}

fn run_multi_agent(pipe: &str, target: MultiTarget, text: &str, ready: &Barrier) {
    let mut client = connect_agent(pipe, "Multi-Agent");
    let seat_id = create_seat(&mut client, "Multi-seat");
    let bound = bind_exclusive(&mut client, seat_id, target.top);
    assert_ne!(bound.lease_id, INVALID_ID);
    ready.wait();
    let mut seq = 0;

    for _ in 0..2 {
        submit_ops(
            &mut client,
            seat_id,
            &mut seq,
            vec![
                target.points.button.to_op(),
                InputOp::PointerButton {
                    button: MouseButton::Left,
                    state: KeyState::Down,
                },
                InputOp::PointerButton {
                    button: MouseButton::Left,
                    state: KeyState::Up,
                },
            ],
        );
    }
    submit_ops(
        &mut client,
        seat_id,
        &mut seq,
        vec![target.points.edit.to_op()],
    );
    submit_ops(
        &mut client,
        seat_id,
        &mut seq,
        vec![InputOp::TextCommit {
            text: text.to_owned(),
            mode: TextCommitMode::Append,
        }],
    );
    submit_ops(
        &mut client,
        seat_id,
        &mut seq,
        vec![
            InputOp::KeyEvent {
                usage: HID_KEY_BACKSPACE,
                state: KeyState::Down,
                modifiers: 0,
            },
            InputOp::KeyEvent {
                usage: HID_KEY_BACKSPACE,
                state: KeyState::Up,
                modifiers: 0,
            },
            InputOp::KeyEvent {
                usage: HID_KEY_ENTER,
                state: KeyState::Down,
                modifiers: 0,
            },
            InputOp::KeyEvent {
                usage: HID_KEY_ENTER,
                state: KeyState::Up,
                modifiers: 0,
            },
        ],
    );
    submit_ops(
        &mut client,
        seat_id,
        &mut seq,
        vec![
            target.points.drag_start.to_op(),
            InputOp::PointerButton {
                button: MouseButton::Left,
                state: KeyState::Down,
            },
            target.points.drag_end.to_op(),
            InputOp::PointerButton {
                button: MouseButton::Left,
                state: KeyState::Up,
            },
        ],
    );
    client.destroy_seat(seat_id).expect("DestroySeat multi");
    client.goodbye(0).expect("Goodbye multi");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_multi_mouse_and_multi_keyboard_two_windows() {
    let _ = enable_per_monitor_dpi_awareness();
    let window_a = TestWindow::spawn("MIO-Multi-Window-A", 80, 360);
    let window_b = TestWindow::spawn("MIO-Multi-Window-B", 520, 360);

    let pipe = format!(r"\\.\pipe\mio-concurrent-multi-{}", process::id());
    let handle = run_daemon(test_daemon_args(pipe.clone()))
        .await
        .expect("start multi daemon");

    let regions = enumerate_regions();
    let target_a = MultiTarget {
        top: window_a.hwnd,
        points: window_points(&window_a, &regions),
    };
    let target_b = MultiTarget {
        top: window_b.hwnd,
        points: window_points(&window_b, &regions),
    };

    let ready = Arc::new(Barrier::new(2));
    let pipe_a = pipe.clone();
    let pipe_b = pipe.clone();
    let ready_a = Arc::clone(&ready);
    let ready_b = Arc::clone(&ready);
    let agent_a = tokio::task::spawn_blocking(move || {
        run_multi_agent(&pipe_a, target_a, TEXT_A, &ready_a);
    });
    let agent_b = tokio::task::spawn_blocking(move || {
        run_multi_agent(&pipe_b, target_b, TEXT_B, &ready_b);
    });
    let (res_a, res_b) = tokio::join!(agent_a, agent_b);

    let expected_a = TEXT_A.strip_suffix('!').expect("suffix A").to_owned();
    let expected_b = TEXT_B.strip_suffix('!').expect("suffix B").to_owned();
    let edit_a = window_a.edit_hwnd;
    let edit_b = window_b.edit_hwnd;
    wait_for(|| {
        window_a.stats.clicks.load(Ordering::SeqCst) >= 2
            && window_b.stats.clicks.load(Ordering::SeqCst) >= 2
            && window_a.stats.drag_moves.load(Ordering::SeqCst) >= 1
            && window_b.stats.drag_moves.load(Ordering::SeqCst) >= 1
            && edit_text(edit_a) == expected_a
            && edit_text(edit_b) == expected_b
    });

    let clicks_a = window_a.stats.clicks.load(Ordering::SeqCst);
    let clicks_b = window_b.stats.clicks.load(Ordering::SeqCst);
    let drags_a = window_a.stats.drag_moves.load(Ordering::SeqCst);
    let drags_b = window_b.stats.drag_moves.load(Ordering::SeqCst);
    let text_a = edit_text(edit_a);
    let text_b = edit_text(edit_b);
    let shutdown_outcome = handle.shutdown().await;
    drop(window_a);
    drop(window_b);

    res_a.expect("multi agent A panicked");
    res_b.expect("multi agent B panicked");
    shutdown_outcome.expect("clean multi daemon shutdown");
    assert_eq!(clicks_a, 2, "window A click count");
    assert_eq!(clicks_b, 2, "window B click count");
    assert!(drags_a >= 1, "window A must observe MK_LBUTTON drag move");
    assert!(drags_b >= 1, "window B must observe MK_LBUTTON drag move");
    assert_eq!(text_a, expected_a);
    assert_eq!(text_b, expected_b);
}
