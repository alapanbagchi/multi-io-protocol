# MIO Windows — Implementation Status & Remaining Work

* **Date:** 2026-12-17
* **Scope:** Status audit across all 10 Rust crates, C ABI (`include/mio.h`), MCP server (`mio-mcp`), and Python SDK (`sdk/python/`) against [protocol-spec.md](./protocol-spec.md), [architecture.md](./architecture.md), and [ADRs 0001–0005](./adr/README.md).
* **Current state:** Windows v0.1, the Agent-Ready stack, and SPSC `ShmRing` primitives are implemented. Linux/macOS backends, an external WHQL-signed `IddCx` virtual-monitor driver, and Windows 11 Agent Workspace OS integration remain future phases.

---

## 1. Current Baseline

| Component | Location | Status | Source tests |
| :--- | :--- | :--- | ---: |
| Wire Protocol & Codec | `crates/mio-proto/` | Implemented (`#![forbid(unsafe_code)]`, 24-byte envelope, all v0.1 opcodes including `InspectWindow`/`ElementTree`/`CaptureTarget`/`CaptureFrame`/`ResumeEmergencyStop`, `theme_json` max 8192 bytes, 64-byte `ShmRingHeader` + 64-byte `ShmInputRecord`) | 16 |
| Core Broker & Safety Engine | `crates/mio-core/` | Implemented (`#![forbid(unsafe_code)]`, Dead-Man Release, Window Leases, Human Arbitrator, PolicyGuard, token-bucket rate limiter, redacted audit ring, `Hello.auth_token` constant-time verification, latency accounting, `DeliveryTierChanged`, `PolicyBlocked` recovery, `ResumeEmergencyStop`) | 22 |
| DirectComposition Overlay | `crates/mio-overlay/` | Implemented (topmost click-through `WS_EX_NOREDIRECTIONBITMAP`, `WDA_EXCLUDEFROMCAPTURE`, `WM_DISPLAYCHANGE` resize, cached `ID2D1PathGeometry`, 4 presets + custom JSON `CursorTheme`) | 16 |
| Chromium CDP Bridge | `crates/mio-bridge-cdp/` | Implemented (`#![forbid(unsafe_code)]`, async WebSocket JSON-RPC `Input.*`, loopback `/json/list` target discovery) | 14 |
| Windows 10/11 Backend | `crates/mio-backend-win/` | Implemented (Per-Monitor-V2 DPI, passive Raw Input, `Ctrl+Alt+Pause` hotkey, COM MTA UIA inspection/actions, `PT_PEN`/`PT_TOUCH` + `PostMessageW`, opt-in `SendInput`, policy probe, PNG window/region capture via `PrintWindow(PW_RENDERFULLCONTENT)`/`BitBlt` fallback, workspace metadata scaffolding, per-seat ShmRing manager) | 23 |
| Named Pipe Rust Client | `crates/mio-client/` | Implemented (synchronous Named Pipe client, async event queue, `bind_target`/`inspect_window`/`capture_target`/`open_shm_ring`/`resume_emergency_stop`, Windows `ShmRingWriter`) | 6 |
| Windows Daemon | `crates/mio-daemon/` | Implemented (current-user-SID DACL Named Pipe server, single-owner Tokio broker loop, multi-monitor overlay bridge, `mio.toml` config, bearer `auth_token`, rotating JSONL audit sink, pure-Win32 `Shell_NotifyIconW` system tray, SPSC ShmRing draining, live 2-window concurrent typing + capture + shm tests) | 10 |
| C ABI Shared/Static Lib | `crates/mio-cabi/` + `include/mio.h` | Implemented (`cdylib`/`staticlib`/`rlib`, 16 exported entry points including JSON query helpers, `mio_capture_target`, `mio_resume_emergency_stop`, `mio_free_string`/`mio_free_bytes`; null-checked + `catch_unwind`) | 9 |
| Diagnostic CLI | `crates/mio-cli/` | Implemented (`ping`, `workspaces`, `windows`, `inspect`, `capture`, `cdp-targets`, `demo-overlay`, `send-text`, `bench`, `resume-stop`) | 5 |
| Native Stdio MCP Server | `crates/mio-mcp/` | Implemented (`#![forbid(unsafe_code)]`, MCP `2024-11-05`, 15 agent tools) | 10 |
| Python `ctypes` SDK | `sdk/python/` | Implemented (zero third-party dependencies, `MioClient` + `Seat`, list/inspect/capture/bind/semantic actions/resume-emergency-stop, tested against `mio_client_cabi.dll`) | 16 |
| **Total** | **10 Rust crates + C ABI + MCP + Python SDK** | **All workspace tests, clippy (`-D warnings`), rustfmt, and Python tests green** | **147** |

---

## 2. Priority P0 — Correctness, Security & State-Machine Fixes

### P0.1 Multi-Monitor & Mixed-DPI Overlay Cursor Coordinate Transform — [x] Completed
* **Implemented:** Core broker passes `region_id` to `OverlaySink::update_cursor` / `annotate` in `crates/mio-core/src/broker/dispatch.rs`; `OverlayStoreSink` in `crates/mio-daemon/src/overlay_bridge.rs` shares `Arc<RwLock<Vec<Region>>>` with `BrokerEventLoop` (refreshed on `DisplayTopologyChanged`) and transforms `(region_id, x, y)` to physical virtual-desktop pixels via `mio_backend_win::region_to_physical`.
* **Tests:** `crates/mio-core/tests/broker_tests.rs` and `crates/mio-daemon/src/overlay_bridge_tests.rs`.

### P0.2 Loopback-Only Guard on `CdpEndpoint` — [x] Completed
* **Implemented:** `crates/mio-backend-win/src/router/resolve.rs` (`is_loopback_cdp_url`, `valid_port`) accepts only `127.0.0.1`, `[::1]`, or `localhost` for `ws://` / `wss://` and rejects userinfo/query/fragment tricks.
* **Tests:** `cdp_endpoint_enforces_loopback_only` in `crates/mio-backend-win/tests/win_backend_tests.rs`.

### P0.3 Recovering from `PolicyBlocked` When Leaving a Protected Window — [x] Completed
* **Implemented:** `crates/mio-core/src/broker/helpers.rs` (`try_recover_policy_blocked`, `probe_policy_if_unbound`), wired into `crates/mio-core/src/broker/dispatch.rs`.
* **Tests:** `policy_blocked_recovers_when_pointer_moves_to_benign_destination` in `crates/mio-core/tests/broker_tests.rs`.

### P0.4 Recovering from `EmergencyStop` Without Restarting `mio-daemon` — [x] Completed
* **Implemented:** Protocol `ResumeEmergencyStop` (`0x0407`) in `crates/mio-proto/src/messages/events.rs` and `crates/mio-proto/src/messages/mod.rs`; broker reset in `crates/mio-core/src/broker/arbitration.rs` (`reset_emergency_stop`) routed from `crates/mio-core/src/broker/mod.rs`; client method in `crates/mio-client/src/client/ops.rs`; C ABI in `include/mio.h` and `crates/mio-cabi/src/api/query.rs`; CLI `resume-stop` in `crates/mio-cli/src/args.rs` and `crates/mio-cli/src/commands/capture.rs`; MCP tool `mio_resume_emergency_stop` in `crates/mio-mcp/src/tools/mod.rs` and `crates/mio-mcp/src/tools/inspect.rs`; Python `MioClient.resume_emergency_stop()` in `sdk/python/mio.py`.
* **Tests:** `resume_emergency_stop_resumes_yielded_seats_and_emits_seat_resume` in `crates/mio-core/tests/broker_tests.rs`; client, MCP, and Python parity tests.

### P0.5 Populate Real `FrameAck.latency_us` — [x] Completed
* **Implemented:** `DispatchOutcome.dispatch_latency_us` in `crates/mio-core/src/backend.rs`; measured with `Instant::now()` around frame dispatch in `crates/mio-backend-win/src/router/dispatch.rs`; copied into `FrameAck.latency_us` in `crates/mio-core/src/broker/dispatch.rs`.
* **Tests:** `frame_ack_latency_and_delivery_tier_changed_before_ack` in `crates/mio-core/tests/broker_tests.rs`.

### P0.6 Emit `DeliveryTierChanged` (`0x0404`) Events During Dynamic Routing — [x] Completed
* **Implemented:** Tier-change detection and event emission in `crates/mio-core/src/broker/dispatch.rs`; event queued before `FrameAck`.
* **Tests:** `frame_ack_latency_and_delivery_tier_changed_before_ack` in `crates/mio-core/tests/broker_tests.rs`.

### P0.7 Disambiguate Binary `target_ref` Encoding in `resolve_target` — [x] Completed
* **Implemented:** `parse_u64_ref` / `parse_u32_ref` in `crates/mio-backend-win/src/router/resolve.rs` now prefer fixed-width little-endian 8-byte / 4-byte binary references before decimal/ASCII fallbacks.
* **Tests:** `binary_window_id_with_ascii_digit_bytes_is_not_decimal` in `crates/mio-backend-win/tests/win_backend_tests.rs`.

---

## 3. Priority P1 — Agent-Ready Observe → Act Loop & Language Parity

### P1.1 Per-Window & Region Screen Capture — [x] Completed
* **Implemented:** Windows PNG capture with `PrintWindow(PW_RENDERFULLCONTENT)` and `BitBlt` fallback in `crates/mio-backend-win/src/capture.rs`, BGRA→RGB PNG encoding/downscale/size fallback in `crates/mio-backend-win/src/capture/encode.rs` and `crates/mio-backend-win/src/capture/gdi.rs`, router wiring in `crates/mio-backend-win/src/router/capture_impl.rs`; protocol `CaptureTarget (0x0114)` / `CaptureFrame (0x0115)` in `crates/mio-proto/src/messages/workspace.rs`, `crates/mio-proto/src/codec/payload_capture.rs`, and `crates/mio-proto/src/constants.rs` (`MAX_CAPTURE_BYTES`); `PolicyGuard` gating in `crates/mio-core/src/broker/workspace.rs`; client method in `crates/mio-client/src/client/ops.rs`; MCP `mio_capture_window` returning base64 PNG `ImageContent` in `crates/mio-mcp/src/tools/capture.rs` and `crates/mio-mcp/src/protocol.rs`; CLI `capture` in `crates/mio-cli/src/commands/capture.rs`.
* **Notes:** Capture is implemented via GDI/`PrintWindow` (not `Windows.Graphics.Capture`). Images are downscaled to stay within `MAX_CAPTURE_BYTES = 950_000`.
* **Tests:** `region_capture_returns_bounded_png` in `crates/mio-backend-win/tests/win_backend_tests.rs`; `capture_target_is_policy_gated_and_routed` in `crates/mio-core/tests/broker_tests.rs`; C ABI/Python capture tests.

### P1.2 Automatic Local Chromium CDP Target Discovery — [x] Completed
* **Implemented:** Bridge discovery in `crates/mio-bridge-cdp/src/discovery.rs`; MCP `mio_discover_cdp_targets` in `crates/mio-mcp/src/tools/capture.rs` and `crates/mio-mcp/src/schema/mod.rs`; CLI `cdp-targets --port <PORT>` in `crates/mio-cli/src/args.rs` and `crates/mio-cli/src/commands/capture.rs`.
* **Notes:** Optional automatic `EnumWindows` title enrichment of `WindowList` tiers remains a possible future enhancement; explicit discovery is complete.

### P1.3 Full C ABI & Python SDK Parity — [x] Completed
* **Implemented:** `include/mio.h` and `crates/mio-cabi/` expose `mio_bind_target`, `mio_list_workspaces_json`, `mio_list_windows_json`, `mio_inspect_window_json`, `mio_capture_target`, `mio_resume_emergency_stop`, `mio_free_string`, and `mio_free_bytes` (`crates/mio-cabi/src/api/query.rs`, `crates/mio-cabi/src/api/query_support.rs`, `crates/mio-cabi/src/capture.rs`); Python SDK methods in `sdk/python/mio.py` and `sdk/python/mio_seat.py`, with ctypes mirror in `sdk/python/mio_ffi.py`.
* **Tests:** `crates/mio-cabi/tests/cabi_tests.rs` and `sdk/python/test_mio_*.py`.

---

## 4. Priority P2 — Security Hardening, Configuration & Daily-Driver UX

### P2.1 Local Bearer `auth_token` Verification — [x] Completed
* **Implemented:** Constant-time `Hello.auth_token` verification and `ErrorCode::Unauthorized` rejection in `crates/mio-core/src/broker/session.rs`; daemon `--auth-token` (`MIO_AUTH_TOKEN`) and `--auth-token-file` in `crates/mio-daemon/src/{args.rs,config.rs,server.rs,runtime_state.rs}` returning a wire `Error(Unauthorized)` before disconnecting; token plumbing across `mio-client`, `mio-cli`, `mio-mcp`, `mio-cabi`, and `sdk/python`.
* **Tests:** `auth_token_accepts_matching_and_rejects_mismatch` in `crates/mio-core/tests/broker_tests.rs`; live Named Pipe auth rejection/acceptance e2e test in `crates/mio-daemon/tests/daemon_e2e.rs`.

### P2.2 Persistent Configuration File (`mio.toml`) & Audit Log Sink — [x] Completed
* **Implemented:** `DaemonFileConfig` (`--config <PATH>`) in `crates/mio-daemon/src/config.rs` (cursor theme, denylist/allowlist, idle threshold, rate limits, privacy redaction, audit log path, auth token file, tray toggle) and rotating 5 MiB JSONL `AuditFileSink` (`--audit-log <PATH>`) in `crates/mio-daemon/src/audit_sink.rs`.

### P2.3 Pure-Win32 System Tray Indicator & Kill-Switch Menu — [x] Completed
* **Implemented:** Pure-Win32 `Shell_NotifyIconW` tray thread (`crates/mio-daemon/src/tray.rs` + `tray_support.rs`, opt-out via `--no-tray`) displaying live active-seat count tooltip and context menu (**Emergency Stop**, **Resume Seats**, **Toggle Overlay**, **Quit**).

### P2.4 `cargo-fuzz` Targets for Untrusted Boundary Testing — [x] Completed
* **Implemented:** `fuzz/Cargo.toml`, `fuzz/fuzz_targets/decode_envelope.rs`, `fuzz/fuzz_targets/input_frame.rs`, `fuzz/fuzz_targets/theme_json.rs`, and usage notes in `fuzz/README.md`.

---

## 5. Priority P3 — High-Rate Shared Memory & Isolated Workspaces

### P3.1 Lock-Free SPSC Shared-Memory Fast Data Plane (`OpenShmRing` / `ShmRingReady`) — [x] Completed
* **Implemented:** 64-byte `ShmRingHeader` and `ShmInputRecord` layouts plus `shm_ring_total_bytes` in `crates/mio-proto/src/shm.rs`; opcodes/payloads in `crates/mio-proto/src/messages/seat.rs` and `crates/mio-proto/src/codec/payload_seat.rs`; broker routing and capacity normalization in `crates/mio-core/src/broker/workspace.rs`; Windows section/event allocation, atomic SPSC drain, and record-to-`InputOp` conversion in `crates/mio-backend-win/src/shm_ring.rs`, `crates/mio-backend-win/src/shm_ring/convert.rs`, and `crates/mio-backend-win/src/router/shm_impl.rs`; client `ShmRingWriter` in `crates/mio-client/src/shm_win.rs`; and daemon fast-path draining into `Broker` in `crates/mio-daemon/src/runtime_events.rs`.
* **Tests:** `shm_ring_open_drain_and_seat_destroy_cleanup` in `crates/mio-backend-win/tests/win_backend_tests.rs`; live `OpenShmRing` + `ShmRingWriter::try_push` e2e test in `crates/mio-daemon/tests/concurrent_windows.rs`.

### P3.2 Windows `IsolatedVisual` Workspace (External `IddCx` Virtual Monitor) — [ ] Future / External
* **Not part of Windows v0.1:** `crates/mio-backend-win/src/workspaces.rs` contains metadata scaffolding that can register an `IsolatedVisual` workspace if a secondary/WHQL `IddCx` display region already exists, and tests cover the metadata lifecycle. Actual integration requires an externally installed, WHQL-signed `IddCx` virtual display driver (MIO ships zero kernel/unsigned drivers per ADR-0002/0003).

### P3.3 Windows `IsolatedSession` Workspace (True Independent Hardware Focus) — [ ] Future / External
* **Not part of Windows v0.1:** metadata scaffolding in `crates/mio-backend-win/src/workspaces.rs` creates an `IsolatedSession` descriptor, but it does not provision Windows 11 Agent Workspace, an isolated Windows session, Windows Sandbox, or Hyper-V host↔worker IPC. That OS-level integration remains a future phase.

---

## 6. Repository, Documentation & Release Hygiene

1. **Initialize Git Repository (`git init`) & Commit Baseline — [x] Completed**
   * Repository initialized cleanly with `.gitignore` and baseline Windows v0.1 implementation.
2. **Sync Spec & Top-Level Documentation — [x] Completed**
   * `README.md` now documents Windows v0.1 status, build/daemon/CLI/MCP/Python/C ABI quick start, and the roadmap.
   * `docs/protocol-spec.md` now documents `InspectWindow`/`ElementTree`/`CaptureTarget`/`CaptureFrame` (Section 6.2), `OverlayConfig.theme_json` (Section 6.3), `ResumeEmergencyStop` (Section 6.5), and the 64-byte `ShmRingHeader` + `ShmInputRecord` layout (Section 2.2).
   * `docs/windows-remaining-work.md` (this file) was synchronized with implemented files and open items.
3. **Release Profile & Binary Distribution — [x] Completed**
   * `[profile.release]` in `Cargo.toml` sets `lto = "thin"`, `codegen-units = 1`, and `strip = "symbols"`. Build binaries with `cargo build --release --workspace`.

---

## 7. Windows v0.1 Completion Summary

All **P0**, **P1**, **P2**, **P3.1**, documentation, fuzzing, and release-profile items are complete and verified across the workspace. Only out-of-scope external OS drivers and non-Windows platforms remain in Section 8.

---

## 8. Future / External Work (Explicitly Out of Windows v0.1)

These items are separated from the Windows v0.1 implementation and are **not** claimed as completed:

* **External WHQL-signed `IddCx` virtual monitor driver** for `IsolatedVisual` workspaces (MIO ships no kernel or unsigned display drivers).
* **Windows 11 Agent Workspace / isolated-session OS integration** for `IsolatedSession` workspaces (host↔worker session provisioning and IPC remain future work).
* **Linux native backend** (`mio-backend-linux`: Wayland `ext-transient-seat-v1` + `libei`, X11 MPX fallback, headless `wlroots` workspaces).
* **macOS backend** (`mio-backend-macos`: `AXUIElement`, `CGEventPostToPid`, `Virtualization.framework`).
* **Additional SDK wrappers** (TypeScript and other bindings over the existing C ABI).
