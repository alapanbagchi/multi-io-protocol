//! Nanosecond-resolution profiler across every layer of the MIO Windows stack.

#![cfg(windows)]

mod stats;
mod win_fixture;

use std::env;
use std::fs;
use std::hint::black_box;
use std::process;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use mio_backend_win::{
    enable_per_monitor_dpi_awareness, probe_hwnd_security, WindowsBackend, WindowsBackendConfig,
};
use mio_client::{ClientConfig, MioClient, ShmRingWriter};
use mio_core::{
    BackendError, BoundTarget, Broker, BrokerConfig, DispatchContext, DispatchOutcome,
    NoopOverlaySink, PlatformBackend, TargetProbe, TargetSecurityInfo,
};
use mio_daemon::{run_daemon, DaemonArgs};
use mio_overlay::{CursorStyle, OverlayStateStore, RgbaColor, SeatCursorState, SeatVisualConfig};
use mio_proto::hid::HID_KEY_A;
use mio_proto::shm::{ShmInputRecord, SHM_OP_POINTER_MOVE_ABS};
use mio_proto::{
    decode_envelope, encode_envelope, BindTarget, CreateSeat, DeliveryTier, Envelope, Hello,
    InputFrame, InputOp, KeyState, LeaseMode, Message, MessageHeader, OsKind, OverlayConfig,
    Region, SubmitFrame, TargetKind, TextCommitMode, WindowInfo, WorkspaceInfo, WorkspaceKind,
    CAP_ALL, FLAG_EXPECT_ACK, REGION_FLAG_PRIMARY, SHARED_DESKTOP_WORKSPACE_ID,
};
use stats::{measure_ns, print_table, summarize, BenchRow};
use win_fixture::BenchWindow;
use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CHAR, WM_MOUSEMOVE};

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    let _ = enable_per_monitor_dpi_awareness();
    let json_path = parse_json_arg();
    let mut rows = Vec::new();

    // 1. Protocol codec (mio-proto)
    bench_proto(&mut rows);
    // 2. Core broker in-process (mio-core)
    bench_core_broker(&mut rows);
    // 3. Overlay state store (mio-overlay)
    bench_overlay_store(&mut rows);
    // 4. Windows backend micro-breakdown (mio-backend-win)
    bench_win_backend(&mut rows);
    // 5. Full end-to-end Named Pipe (1 seat & 4 concurrent seats) + ShmRing
    bench_e2e_daemon(&mut rows).await;

    println!("\n=== MIO NANOSECOND BREAKDOWN (RELEASE) ===");
    print_table(&rows);

    if let Some(path) = json_path {
        let json = serde_json::to_string_pretty(&rows).expect("serialize rows");
        fs::write(&path, json).expect("write benchmark json");
        println!("\nWrote JSON report to {path}");
    }
}

fn parse_json_arg() -> Option<String> {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--json" {
            return args.next();
        }
    }
    None
}

fn bench_proto(rows: &mut Vec<BenchRow>) {
    let mut move_hdr = MessageHeader::new(0x0301, 1, 1234);
    move_hdr.flags = FLAG_EXPECT_ACK;
    let move_env = Envelope {
        header: move_hdr,
        message: Message::SubmitFrame(SubmitFrame {
            frame: InputFrame {
                seat_id: 1,
                frame_seq: 42,
                ops: vec![InputOp::PointerMoveAbs {
                    region_id: 1,
                    x: 640.5,
                    y: 360.25,
                }],
            },
        }),
    };
    let mut text_hdr = MessageHeader::new(0x0301, 2, 1234);
    text_hdr.flags = FLAG_EXPECT_ACK;
    let text_env = Envelope {
        header: text_hdr,
        message: Message::SubmitFrame(SubmitFrame {
            frame: InputFrame {
                seat_id: 1,
                frame_seq: 43,
                ops: vec![InputOp::TextCommit {
                    text: "Hello MIO speed!".to_owned(),
                    mode: TextCommitMode::Append,
                }],
            },
        }),
    };
    rows.push(measure_ns(
        "proto_encode_move",
        "codec",
        500,
        10_000,
        || {
            let bytes = encode_envelope(&move_env).unwrap();
            black_box(bytes.len());
        },
    ));
    let encoded = encode_envelope(&move_env).unwrap();
    rows.push(measure_ns(
        "proto_decode_move",
        "codec",
        500,
        10_000,
        || {
            let env = decode_envelope(black_box(&encoded)).unwrap();
            black_box(env);
        },
    ));
    rows.push(measure_ns(
        "proto_encode_text_16b",
        "codec",
        500,
        10_000,
        || {
            let bytes = encode_envelope(&text_env).unwrap();
            black_box(bytes.len());
        },
    ));
}

#[derive(Debug, Default)]
struct BenchNoopBackend;

impl PlatformBackend for BenchNoopBackend {
    fn os_kind(&self) -> OsKind {
        OsKind::Windows
    }
    fn daemon_capabilities(&self) -> u64 {
        CAP_ALL
    }
    fn list_workspaces(&self) -> Result<Vec<WorkspaceInfo>, BackendError> {
        Ok(vec![WorkspaceInfo {
            workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
            kind: WorkspaceKind::SharedDesktop,
            capabilities: CAP_ALL,
            regions: vec![Region {
                region_id: 1,
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
                scale_x_fp16: 65536,
                scale_y_fp16: 65536,
                refresh_mhz: 60_000,
                flags: REGION_FLAG_PRIMARY,
                name: "BENCH1".to_owned(),
            }],
            capture_descriptor: None,
        }])
    }
    fn list_windows(&self, _ws: u32) -> Result<Vec<WindowInfo>, BackendError> {
        Ok(Vec::new())
    }
    fn resolve_target(
        &self,
        _ws: u32,
        _k: TargetKind,
        _r: &[u8],
    ) -> Result<TargetProbe, BackendError> {
        Ok(TargetProbe {
            target: BoundTarget::workspace_wide(),
            security: TargetSecurityInfo::default(),
            suggested_tier: DeliveryTier::SyntheticPointer,
            capabilities: CAP_ALL,
        })
    }
    fn probe_point(&self, _ws: u32, _rid: u32, _x: f32, _y: f32) -> Option<TargetProbe> {
        None
    }
    fn dispatch_frame(
        &self,
        ctx: &DispatchContext<'_>,
        _ops: &[InputOp],
    ) -> Result<DispatchOutcome, BackendError> {
        Ok(DispatchOutcome {
            applied_tier: DeliveryTier::SyntheticPointer,
            new_cursor_region_id: ctx.cursor_region_id,
            new_cursor_x: ctx.cursor_x,
            new_cursor_y: ctx.cursor_y,
            dispatch_latency_us: 0,
        })
    }
    fn release_inputs(
        &self,
        _seat_id: u32,
        _ws: u32,
        _t: &BoundTarget,
        _ops: &[InputOp],
    ) -> Result<(), BackendError> {
        Ok(())
    }
}

fn bench_core_broker(rows: &mut Vec<BenchRow>) {
    let mut cfg = BrokerConfig::default();
    cfg.rate_limit.pointer_frames_per_sec = 10_000_000;
    cfg.rate_limit.key_events_per_sec = 10_000_000;
    let mut broker = Broker::new(cfg, Arc::new(BenchNoopBackend), Arc::new(NoopOverlaySink));
    let (sid, _) = broker.register_session(
        1,
        Hello {
            client_name: "bench".into(),
            client_pid: 1,
            requested_caps: CAP_ALL,
            heartbeat_ms: 60_000,
            auth_token: Vec::new(),
        },
        1,
    );
    let sid = sid.unwrap();
    let created = broker.handle_message(
        sid,
        2,
        Message::CreateSeat(CreateSeat {
            workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
            label: "b".into(),
            requested_caps: CAP_ALL,
            flags: 0,
            overlay: OverlayConfig::default(),
        }),
        2,
    );
    let seat_id = match &created[0].message {
        Message::SeatCreated(s) => s.seat_id,
        other => panic!("unexpected {other:?}"),
    };
    let mut seq = 3u32;
    let mut ts = 10_000u64;
    rows.push(measure_ns(
        "core_broker_submit_move",
        "broker",
        500,
        10_000,
        || {
            seq = seq.wrapping_add(1);
            ts += 1000;
            let msg = Message::SubmitFrame(SubmitFrame {
                frame: InputFrame {
                    seat_id,
                    frame_seq: seq,
                    ops: vec![InputOp::PointerMoveAbs {
                        region_id: 1,
                        x: (seq % 1000) as f32,
                        y: 300.0,
                    }],
                },
            });
            let out = broker.handle_message(sid, seq, msg, ts);
            black_box(out.len());
        },
    ));
}

fn bench_overlay_store(rows: &mut Vec<BenchRow>) {
    let store = OverlayStateStore::new();
    for s in 1..=4u32 {
        store.upsert_seat(SeatCursorState {
            seat_id: s,
            x: 100.0,
            y: 100.0,
            pressed_buttons: 0,
            yielded: false,
            policy_blocked: false,
            config: SeatVisualConfig {
                visible: true,
                exclude_from_capture: true,
                color: RgbaColor(0x00D1_FFFF),
                cursor_style: CursorStyle::Arrow,
                badge_text: format!("Agent-{s}"),
                theme: None,
            },
        });
    }
    let mut i = 0u32;
    rows.push(measure_ns(
        "overlay_store_update_4seats",
        "overlay",
        500,
        10_000,
        || {
            i = i.wrapping_add(1);
            store.update_cursor_pos((i % 4) + 1, (i % 1920) as f32, 300.0);
            let snap = store.snapshot();
            black_box(snap.generation);
        },
    ));
}

fn bench_win_backend(rows: &mut Vec<BenchRow>) {
    let win = BenchWindow::spawn("MIO-NanoBench-Target", 120, 120);
    let raw_hwnd = win.raw_hwnd();
    let raw_edit = win.raw_edit_hwnd();

    // A) probe_hwnd_security ALONE
    rows.push(measure_ns(
        "win_probe_hwnd_security",
        "backend_micro",
        50,
        1_000,
        || {
            let info = probe_hwnd_security(raw_hwnd);
            black_box(info.is_elevated_uipi);
        },
    ));

    // B) Raw ScreenToClient + PostMessageW(WM_MOUSEMOVE)
    rows.push(measure_ns(
        "win_raw_post_mousemove",
        "backend_micro",
        200,
        5_000,
        || {
            let mut pt = POINT { x: 200, y: 200 };
            // SAFETY: `raw_hwnd` is live and `pt` is local.
            unsafe {
                let _ = ScreenToClient(raw_hwnd, &mut pt);
                let lp = ((pt.y as u32 & 0xFFFF) << 16) | (pt.x as u32 & 0xFFFF);
                let _ = PostMessageW(raw_hwnd, WM_MOUSEMOVE, WPARAM(0), LPARAM(lp as isize));
            }
        },
    ));

    // C) Raw PostMessageW(WM_CHAR)
    rows.push(measure_ns(
        "win_raw_post_char",
        "backend_micro",
        100,
        1_000,
        || {
            // SAFETY: `raw_edit` is a live child EDIT handle.
            unsafe {
                let _ = PostMessageW(raw_edit, WM_CHAR, WPARAM(usize::from(b'x')), LPARAM(1));
            }
        },
    ));
    std::thread::sleep(Duration::from_millis(60));

    // D) Full WindowsBackend::dispatch_frame (move, text, key)
    let backend = WindowsBackend::new(WindowsBackendConfig::default()).expect("win backend");
    let bound = BoundTarget {
        kind: TargetKind::WindowId,
        window_id: Some(win.hwnd),
        pid: None,
        cdp_url: None,
    };
    let ctx = DispatchContext {
        session_id: 1,
        seat_id: 1,
        workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
        allow_serialized_fallback: false,
        bound_target: &bound,
        resolved_tier: DeliveryTier::SyntheticPointer,
        cursor_region_id: 1,
        cursor_x: 200.0,
        cursor_y: 200.0,
    };
    let move_ops = [InputOp::PointerMoveAbs {
        region_id: 1,
        x: 200.0,
        y: 200.0,
    }];
    rows.push(measure_ns(
        "win_dispatch_move_bound",
        "backend_full",
        50,
        1_000,
        || {
            let out = backend.dispatch_frame(&ctx, &move_ops).unwrap();
            black_box(out.dispatch_latency_us);
        },
    ));
    let text_ops = [InputOp::TextCommit {
        text: "a".to_owned(),
        mode: TextCommitMode::Append,
    }];
    std::thread::sleep(Duration::from_millis(40));
    rows.push(measure_ns(
        "win_dispatch_char_bound",
        "backend_full",
        50,
        500,
        || {
            let out = backend.dispatch_frame(&ctx, &text_ops).unwrap();
            black_box(out.dispatch_latency_us);
        },
    ));
    std::thread::sleep(Duration::from_millis(60));
    let key_ops = [
        InputOp::KeyEvent {
            usage: HID_KEY_A,
            state: KeyState::Down,
            modifiers: 0,
        },
        InputOp::KeyEvent {
            usage: HID_KEY_A,
            state: KeyState::Up,
            modifiers: 0,
        },
    ];
    rows.push(measure_ns(
        "win_dispatch_key_bound",
        "backend_full",
        50,
        500,
        || {
            let out = backend.dispatch_frame(&ctx, &key_ops).unwrap();
            black_box(out.dispatch_latency_us);
        },
    ));
}

async fn bench_e2e_daemon(rows: &mut Vec<BenchRow>) {
    let pipe = format!(r"\\.\pipe\mio-nanobench-{}", process::id());
    let cfg_path = env::temp_dir().join(format!("mio-nanobench-{}.toml", process::id()));
    fs::write(
        &cfg_path,
        "max_pointer_fps = 1000000\nmax_key_eps = 1000000\nno_tray = true\n",
    )
    .expect("write bench config");
    let mut args = DaemonArgs::for_test(pipe.clone());
    args.config = Some(cfg_path.clone());
    args.log_level = "error".to_owned();
    let handle = run_daemon(args).await.expect("start daemon");

    let wins: Vec<BenchWindow> = (0..4)
        .map(|i| BenchWindow::spawn(&format!("MIO-Bench-{i}"), 60 + i * 330, 80))
        .collect();
    let hwnds: Vec<u64> = wins.iter().map(|w| w.hwnd).collect();

    // 1-seat Named Pipe RTT vs backend dispatch time
    let pipe_1 = pipe.clone();
    let hwnd0 = hwnds[0];
    let (rtt_row, ack_row) = tokio::task::spawn_blocking(move || {
        let mut client = connect(&pipe_1, "bench-1");
        let seat_id = create_bound_seat(&mut client, hwnd0);
        let mut rtt_ns = Vec::with_capacity(1_000);
        let mut backend_ns = Vec::with_capacity(1_000);
        for seq in 1..=50u32 {
            let _ = submit_move(&mut client, seat_id, seq, 180.0, 180.0);
        }
        let start = Instant::now();
        for seq in 51..=1_050u32 {
            let t0 = Instant::now();
            let ack = submit_move(&mut client, seat_id, seq, 180.0 + (seq % 40) as f32, 180.0);
            rtt_ns.push(t0.elapsed().as_nanos() as u64);
            backend_ns.push(u64::from(ack.latency_us) * 1_000);
        }
        let total = start.elapsed().as_secs_f64();
        let _ = client.destroy_seat(seat_id);
        let _ = client.goodbye(0);
        (
            summarize("e2e_pipe_1seat_rtt", "e2e_ipc", rtt_ns, total),
            summarize("e2e_pipe_1seat_backend_only", "e2e_ipc", backend_ns, total),
        )
    })
    .await
    .unwrap();
    rows.push(rtt_row);
    rows.push(ack_row);

    // 4-seat concurrent Named Pipe RTT & aggregate throughput
    let barrier = Arc::new(Barrier::new(4));
    let mut tasks = Vec::new();
    let total_start = Instant::now();
    for (idx, &hwnd) in hwnds.iter().enumerate() {
        let pipe_i = pipe.clone();
        let b = Arc::clone(&barrier);
        tasks.push(tokio::task::spawn_blocking(move || {
            let mut client = connect(&pipe_i, &format!("bench-4-{idx}"));
            let seat_id = create_bound_seat(&mut client, hwnd);
            b.wait();
            let mut samples = Vec::with_capacity(500);
            for seq in 1..=500u32 {
                let t0 = Instant::now();
                let _ = submit_move(&mut client, seat_id, seq, 100.0 + (idx * 330) as f32, 180.0);
                samples.push(t0.elapsed().as_nanos() as u64);
            }
            let _ = client.destroy_seat(seat_id);
            let _ = client.goodbye(0);
            samples
        }));
    }
    let mut all_4 = Vec::with_capacity(2_000);
    for t in tasks {
        all_4.extend(t.await.unwrap());
    }
    rows.push(summarize(
        "e2e_pipe_4seats_concurrent",
        "e2e_ipc",
        all_4,
        total_start.elapsed().as_secs_f64(),
    ));

    // ShmRing push (lock-free atomic write) vs ShmRing end-to-end Win32 arrival
    let pipe_shm = pipe.clone();
    let hwnd_shm = hwnds[0];
    let tracker = Arc::clone(&wins[0].tracker);
    let (push_row, deliver_row) = tokio::task::spawn_blocking(move || {
        let mut client = connect(&pipe_shm, "bench-shm");
        let seat_id = create_bound_seat(&mut client, hwnd_shm);
        let ready = client.open_shm_ring(seat_id, 256).expect("OpenShmRing");
        let writer = ShmRingWriter::from_ready(&ready).expect("ShmRingWriter");

        // Measure pure lock-free try_push latency (batch of 128 before drain)
        let mut push_ns = Vec::with_capacity(100);
        let p_start = Instant::now();
        for seq in 1..=100u32 {
            let rec = ShmInputRecord {
                op_tag: SHM_OP_POINTER_MOVE_ABS,
                seat_id,
                frame_seq: seq,
                region_id: 1,
                x: 160.0 + (seq % 20) as f32,
                y: 160.0,
                ..ShmInputRecord::default()
            };
            let t0 = Instant::now();
            let ok = writer.try_push(&rec);
            push_ns.push(t0.elapsed().as_nanos() as u64);
            assert!(ok);
        }
        let p_total = p_start.elapsed().as_secs_f64();
        std::thread::sleep(Duration::from_millis(30));

        // Measure end-to-end ShmRing push -> daemon drain -> WM_MOUSEMOVE arrival
        let mut deliver_ns = Vec::with_capacity(60);
        let d_start = Instant::now();
        for seq in 200..260u32 {
            let before = tracker.move_count.load(Ordering::Acquire);
            let rec = ShmInputRecord {
                op_tag: SHM_OP_POINTER_MOVE_ABS,
                seat_id,
                frame_seq: seq,
                region_id: 1,
                x: 160.0 + (seq % 20) as f32,
                y: 160.0,
                ..ShmInputRecord::default()
            };
            let t0 = Instant::now();
            assert!(writer.try_push(&rec));
            let deadline = Instant::now() + Duration::from_millis(200);
            while tracker.move_count.load(Ordering::Acquire) == before && Instant::now() < deadline
            {
                std::hint::spin_loop();
            }
            deliver_ns.push(t0.elapsed().as_nanos() as u64);
        }
        let d_total = d_start.elapsed().as_secs_f64();
        drop(writer);
        let _ = client.destroy_seat(seat_id);
        let _ = client.goodbye(0);
        (
            summarize("shm_ring_try_push_only", "shm", push_ns, p_total),
            summarize("shm_ring_e2e_win32_arrival", "shm", deliver_ns, d_total),
        )
    })
    .await
    .unwrap();
    rows.push(push_row);
    rows.push(deliver_row);

    handle.shutdown().await.expect("shutdown");
    let _ = fs::remove_file(&cfg_path);
    drop(wins);
}

fn connect(pipe: &str, name: &str) -> MioClient {
    MioClient::connect(ClientConfig {
        endpoint: pipe.to_owned(),
        client_name: name.to_owned(),
        ..ClientConfig::default()
    })
    .expect("connect")
}

fn create_bound_seat(client: &mut MioClient, hwnd: u64) -> u32 {
    let created = client
        .create_seat(CreateSeat {
            workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
            label: "b".into(),
            requested_caps: CAP_ALL,
            flags: 0,
            overlay: OverlayConfig {
                visible: false,
                ..OverlayConfig::default()
            },
        })
        .expect("create_seat");
    client
        .bind_target(BindTarget {
            seat_id: created.seat_id,
            target_kind: TargetKind::WindowId,
            target_ref: hwnd.to_le_bytes().to_vec(),
            lease_mode: LeaseMode::Exclusive,
        })
        .expect("bind");
    created.seat_id
}

fn submit_move(
    client: &mut MioClient,
    seat_id: u32,
    seq: u32,
    x: f32,
    y: f32,
) -> mio_proto::FrameAck {
    client
        .submit_frame(InputFrame {
            seat_id,
            frame_seq: seq,
            ops: vec![InputOp::PointerMoveAbs { region_id: 1, x, y }],
        })
        .expect("submit_frame")
}
