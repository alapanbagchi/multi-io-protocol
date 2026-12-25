<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/mio-logo-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/mio-logo-light.svg" />
    <img alt="MIO" src="docs/assets/mio-logo-light.svg" height="56" />
  </picture>
</p>

<h3 align="center">Multi-IO Protocol &amp; Virtual Seat Runtime for AI Agents</h3>

<p align="center">
  <strong>Agent-first, sub-millisecond multi-cursor and multi-keyboard desktop control - built for parallel AI agents without disrupting a human's workflow.</strong>
</p>

<p align="center">
  <a href="#platform-support--roadmap"><img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20(tested)-0078D6" alt="Platform: Windows 10/11" /></a>
  <a href="#platform-support--roadmap"><img src="https://img.shields.io/badge/future%20scope-Linux%20%7C%20macOS-555555" alt="Future Scope: Linux and macOS" /></a>
  <a href="#workspace-architecture"><img src="https://img.shields.io/badge/built%20with-Rust%20(10%20crates%20%2B%20C%20ABI)-DEA584" alt="Built with Rust" /></a>
  <a href="#4-connect-ai-agents-via-mio-mcp"><img src="https://img.shields.io/badge/MCP-27%20native%20tools-10B981" alt="MCP: 27 Agent Tools" /></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License: MIT OR Apache-2.0" /></a>
</p>

> **Current Support:** Built, benchmarked, and verified exclusively on **Windows 10 (2004+) / Windows 11**.  
> **Future Scope:** Linux (Wayland / `libei` / `wlroots`), macOS (`AXUIElement` / `CGEventPostToPid` / `Virtualization.framework`), and Windows isolated display/session workspaces (`IddCx` / Agent Workspace). **Contributions are warmly welcome.**

---

## Why MIO Exists

Modern AI agents can plan, browse, code, and spawn parallel subagents simultaneously. They are naturally **multiprocess** - yet desktop operating systems still trap them behind **one physical cursor and one foreground keyboard focus**.

That mismatch creates three hard walls for real-time computer-use agents:

1. **The Singleton I/O Bottleneck:** Multiprocessing agent swarms are forced to take turns over one mouse (`SendInput`) or spin up heavyweight, high-latency VMs just to operate two apps at once.
2. **The Human-Agent Cursor War:** Legacy automation steals window focus, warps the user's physical mouse, overwrites the clipboard, and leaves stuck modifiers (`Ctrl`/`Shift`) whenever an agent crashes or times out.
3. **The Anti-Cheat & Security Trap:** Historical multi-cursor hacks rely on DLL injection, global `WndProc` hooking, memory patching, or unsigned kernel filter drivers - immediately tripping kernel anti-cheats (Vanguard, Easy Anti-Cheat, BattlEye), breaking Secure Boot / HVCI, and triggering EDR alerts.

**MIO is built agent-first from the ground up - without disrupting the human's workflow.** It gives every agent its own **Virtual Seat** - an independent virtual cursor, keyboard channel, exclusive or shared window lease, sub-window region lock, and customizable GPU overlay - delivered strictly through documented, zero-invasion OS APIs so agents run at full speed in parallel while you keep working uninterrupted on the same machine.

---

## What Has Been Built (Windows v0.1)

MIO is implemented end-to-end in pure **Rust** (10 workspace crates, an exported **C ABI**, a diagnostic CLI, and a 27-tool native **MCP server**) with zero runtime dependencies outside the OS:

- **Versioned Binary Wire Protocol & SPSC Shared-Memory Ring (`mio-proto`)**
  - Fixed 24-byte framed envelope (`MI` magic, typed opcodes, capability bitmasks, atomic multi-op input frames up to 64 ops).
  - Event-driven, lock-free 64-byte-header / 64-byte-record SPSC `ShmRing` (`CreateFileMappingW` + Win32 `WaitForMultipleObjects`) for high-frequency continuous trajectories.
- **Multi-Seat Arbitration & Swarm Coordination (`mio-core`)**
  - Concurrent seat lifecycle, exclusive and shared-read-only window leases, atomic zero-gap **`TransferLease`** handoffs, and sub-window **`AcquireRegionLock`** pane reservations so multiple agents can safely collaborate even inside the same window.
  - Per-seat rate limiting, heartbeat liveness tracking, and automatic **Dead-Man Release** (releasing all held mouse buttons, touches, and keyboard modifiers on disconnect, crash, yield, or emergency stop).
- **Tiered Zero-Focus-Steal Windows Delivery (`mio-backend-win` & `mio-bridge-cdp`)**
  - **Tier 1 - Native App Bridges (CDP):** Loopback-only Chromium DevTools Protocol client + `/json/list` target discovery.
  - **Tier 2 - Cached Semantic UI Automation (UIA):** Dedicated COM MTA worker with bounded `TransactionTimeout`, `IUIAutomationCacheRequest` batched property reads, breadth-first document-order traversal up to depth 24 (512 elements), and empty-wrapper filtering so deep Chrome/Electron DOMs are fast and clean.
  - **Tier 3 - Targeted Synthetic Input:** Occlusion-safe child control resolution with bounded TTL caching (`Chrome_RenderWidgetHostHWND`, `Edit`/`RichEditD2DPT`, Win32 controls), targeted mouse/button/drag/scroll/key/text delivery without stealing focus or touching the human clipboard, and `CreateSyntheticPointerDevice` (`PT_TOUCH` / `PT_PEN` with `POINTER_FEEDBACK_NONE`).
  - **Tier 4 - Cooperative Serialized Fallback:** Explicit opt-in only (`SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK`), never used silently.
  - **Per-Monitor-V2 DPI Awareness & Hot-Plug Topology:** Native `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` with `WM_DISPLAYCHANGE` refresh and `WorkspaceTopologyChanged` broadcasts.
- **Capture-Aware GPU Cursor Overlay (`mio-overlay`)**
  - Hardware-accelerated Direct3D 11 + Direct2D + DirectComposition transparent overlay with coalesced `WM_APP_REDRAW` wakeups and shared GPU brush reuse.
  - **Capture Exclusion:** `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` keeps agent cursors invisible to screen capture and vision models unless explicitly shown.
  - **Agent-Controlled Live Themes:** 4 built-in presets (`dart`, `classic-arrow`, `modern-arrow`, `dark-core`) plus arbitrary live JSON polygon definitions (vertices, fill, outline, drop shadow, badge pill) cached as GPU `ID2D1PathGeometry`.
  - **Agent-Native Visual Feedback:** Automatic 250 ms fading **teleport ghost trails** and target halos on cursor jumps (`>= 48 px`), click pulse rings, and highlight boxes.
- **27-Tool Agent-Native MCP Server (`mio-mcp`)**
  - Instant coordinate teleportation (`mio_move_and_click`, `mio_scroll`, `mio_drag`), atomic multi-step batching (`mio_run_batch`), Set-of-Mark annotated screenshots (`mio_capture_annotated` + `mio_act_mark`), live semantic locators (`mio_click_element`, `mio_fill_form`), native state waiters (`mio_wait_for_ui`, `mio_wait_for_visual_change`), fast structured UIA diffs (`verify_effect: true, verify_mode: "uia" | "full"`), 64 KiB bulk text insertion (`mio_insert_block`), and swarm lease/region tools.
- **Native C ABI (`mio-cabi` + [`include/mio.h`](include/mio.h))**
  - Exports the full client surface via `mio_client_cabi.dll` so C, C++, TypeScript, Zig, Go, or any FFI-capable agent runtime can embed MIO directly.

---

## Architecture

```mermaid
flowchart TB
    subgraph Agents["AI Agents & Multi-Agent Swarms"]
        A1["Agent 1 (MCP / C ABI / Rust)"]
        A2["Agent 2 (MCP / C ABI / Rust)"]
        A3["Agent N (High-Freq ShmRing)"]
    end

    subgraph IPC["MIO Wire Protocol v0.1 (Current-User SID DACL)"]
        CP["Control Plane: Named Pipe (Binary Framing)"]
        DP["Fast Data Plane: Event-Driven SPSC ShmRing"]
    end

    subgraph Daemon["mio-daemon (Rust Native Core)"]
        Broker["mio-core: Seat Manager, Leases & Region Locks"]
        Arb["Seat Arbitrator, Human-Safe Yield & Dead-Man Release"]
        Guard["Policy & Anti-Cheat Safety Guard (Cached PID/HWND)"]
        Overlay["mio-overlay: DirectComposition GPU Cursors & Trails"]
        Watch["Passive Raw Input Watcher + Ctrl+Alt+Pause Kill-Switch"]
    end

    subgraph Delivery["mio-backend-win: Tiered Zero-Invasion Delivery"]
        T1["Tier 1: CDP Loopback Bridge"]
        T2["Tier 2: Cached UIA MTA Worker (IUIAutomationCacheRequest)"]
        T3["Tier 3: Targeted Win32 Messages + SyntheticPointer (PT_TOUCH/PT_PEN)"]
        T4["Tier 4: Opt-In Cooperative Serialized Fallback"]
    end

    A1 & A2 & A3 --> CP & DP
    CP & DP --> Broker
    Watch --> Arb
    Broker --> Guard --> Arb
    Arb --> Overlay
    Arb --> T1 & T2 & T3 & T4
```

### Workspace Architecture

| Crate | Purpose | Safety Profile |
| :--- | :--- | :--- |
| [`crates/mio-proto`](crates/mio-proto) | Wire framing, opcodes, constants, 64-byte `ShmRing` layout, property-tested codecs | `#![forbid(unsafe_code)]` |
| [`crates/mio-core`](crates/mio-core) | OS-agnostic broker, seat state machine, leases, region locks, human preemption, dead-man release | `#![forbid(unsafe_code)]` |
| [`crates/mio-backend-win`](crates/mio-backend-win) | Windows tiered delivery, cached UIA worker, Raw Input watcher, policy guard, DPI, `ShmRing`, PNG capture | Scoped Win32 FFI |
| [`crates/mio-overlay`](crates/mio-overlay) | DirectComposition multi-cursor GPU renderer, JSON `CursorTheme` engine, teleport trails | `#![forbid(unsafe_code)]` outside `win/` |
| [`crates/mio-bridge-cdp`](crates/mio-bridge-cdp) | Loopback-only Chromium DevTools Protocol WebSocket client & target discovery | `#![forbid(unsafe_code)]` |
| [`crates/mio-client`](crates/mio-client) | Ergonomic synchronous Rust client library over Windows Named Pipes | Minimal pipe FFI |
| [`crates/mio-daemon`](crates/mio-daemon) | Native daemon binary, `mio.toml` config, Win32 system tray, bearer auth, rotating JSONL audit log | Scoped Win32 pipe/tray FFI |
| [`crates/mio-cabi`](crates/mio-cabi) | C-compatible shared library (`mio_client_cabi.dll`) matching [`include/mio.h`](include/mio.h) | Scoped C FFI guards |
| [`crates/mio-cli`](crates/mio-cli) | Diagnostic CLI (`ping`, `workspaces`, `windows`, `inspect`, `send-text`, `capture`, `cdp-targets`, `resume-stop`) | `#![forbid(unsafe_code)]` |
| [`crates/mio-mcp`](crates/mio-mcp) | Native stdio MCP server exposing 27 tools (`mio_*`) for LLM agents | `#![forbid(unsafe_code)]` |

---

## Anti-Cheat-Safe & Non-Disruptive by Design

MIO is architected to give agents maximum native speed and concurrency **without disrupting the human's workflow** or interfering with kernel anti-cheats, EDR tools, or OS security invariants. See [ADR-0002](docs/adr/0002-anti-cheat-safe-zero-invasion-boundary.md) and [ADR-0005](docs/adr/0005-human-first-arbitration-and-overlay-isolation.md) for the full design rationale.

| Dimension | What MIO Does | What MIO **Never** Does |
| :--- | :--- | :--- |
| **Process Isolation** | Talks strictly through documented user-mode OS APIs (`UIA`, `CDP`, `CreateSyntheticPointerDevice`, `PostMessageW`, `DirectComposition`). | **Never** injects DLLs (`CreateRemoteThread`, `SetWindowsHookEx` DLL injection), hooks `WndProc`, or patches foreign memory / IAT tables. |
| **Kernel & Boot Integrity** | Runs 100% in standard unprivileged user mode; fully compatible with Secure Boot, HVCI, and VBS. | **Never** loads unsigned kernel drivers, filter drivers, or bypasses Driver Signature Enforcement. |
| **Anti-Cheat / Protected Targets** | Enforces an active **Policy Guard** with cached PID/HWND probes that refuses elevated (UIPI), Protected Process Light (PPL), secure-desktop/credential, and fullscreen-exclusive windows (games). | **Never** attempts to elevate privileges, spoof hardware HID descriptors, or send input into fullscreen-exclusive / anti-cheat-protected processes. |
| **Non-Disruptive Human Workflow** | Agents operate on bound windows in the background without stealing focus or touching the system clipboard; passive Raw Input (`RIDEV_INPUTSINK`) lets agents yield cleanly (`SeatYield`) if you interact with the same desktop. | **Never** hijacks your physical cursor, steals foreground focus unexpectedly, blocks your input, or overwrites your clipboard. |
| **Emergency Stop & Crash Safety** | Global `Ctrl+Alt+Pause` kill-switch + tray menu stop + automatic **Dead-Man Release** of all held buttons/keys on client disconnect or crash. | **Never** leaves orphaned virtual cursors, held mouse drags, or stuck modifier keys behind. |
| **Local IPC Security** | Locks Named Pipes with a current-user-SID Windows DACL, supports optional bearer token verification (`--auth-token`), loopback-only CDP enforcement, and privacy-redacted rotating JSONL audit logs. | **Never** binds unauthenticated network listeners or exposes cross-user IPC pipes. |

---

## Benchmarks

All numbers below were measured in `--release` on **Windows 11 (x86_64)** directly against `mio-daemon.exe` and live Chrome windows.

### Core Protocol, IPC & Dispatch Latency

| Workload | Measured Performance | Notes |
| :--- | :--- | :--- |
| **Named Pipe Control-Plane Ping** (`mio-cli ping 100`) | **18 µs min · 35 µs avg · 87 µs max** | Full framed binary round-trip over local Named Pipe |
| **Bound-Window Named Pipe Dispatch** (1 seat) | **34.4 µs RTT · 25,401 frames/sec** | Cached PID/HWND policy guard + cached child resolution |
| **Concurrent Multi-Seat Throughput** (4 seats, bound windows) | **27,836 frames/sec** | 4 independent virtual seats dispatching simultaneously |
| **Lock-Free SPSC `ShmRing` → Win32 Arrival** | **33.8 µs** *(206× faster than 6.96 ms polling)* | Event-driven Win32 `WaitForMultipleObjects` wake thread |
| **Bound Win32 Character Dispatch** | **2.0 µs** *(180× faster than 360.2 µs uncached)* | Zero per-keystroke class/security probing on hot path |
| **Unbound OS Synthetic Pointer** (1 seat / 4 seats, 500 frames each) | **468 µs p50** (1,877 fps) / **2,323 µs p50** (1,604 fps) | Kernel-bound `InjectSyntheticPointerInput` path |
| **Cached UIA Tree Inspection** (live Chrome, depth 24, 38 elements) | **32.0–36.2 ms** *(~4.3× faster than ~145 ms uncached)* | Batched `IUIAutomationCacheRequest` + leaf skipping |
| **Verified Semantic Click** (`mio_click_element`, `verify_mode: "uia"`) | **128.7 ms total** *(90 µs click dispatch)* | Includes 3 UIA walks + 25 ms settle + structured diff |

### Live Multi-Agent Browser Evaluation (2 Concurrent LLM Agents)

To validate real-world multi-cursor behavior beyond microbenchmarks, two independent LLM agents (`mio-mcp` over stdio) were run **simultaneously** against two separate unfocused Chrome windows (Chimp Test + Verbal Memory) with live DirectComposition cursors and teleport trails enabled:

- **Accuracy:** **100%** across both concurrent agents (39/39 Chimp Test tiles cleared across 6 rounds with 0 strikes; 18/18 Verbal Memory with 3/3 lives remaining) with zero focus stealing and zero cross-window interference.
- **Per-Click MIO Dispatch Latency:** **29–118 µs** (median ~45–55 µs) - accounting for **< 0.01%** of total wall-clock execution time.
- **Bottleneck Attribution:** Exact session-log timestamps confirmed **92%–96%** of end-to-end wall-clock time was upstream LLM API latency, while MIO's `mio_run_batch` + `verify_mode: "uia"` collapsed entire multi-tile turns into single tool calls.

### Quick Latency Check Locally

```powershell
cargo build --release --workspace
target\release\mio-daemon.exe --no-tray --no-human-watcher --no-overlay
# In a second terminal:
target\release\mio-cli.exe ping 100
```

---

## Quick Start (Windows 10 / 11)

**Prerequisites:** Windows 10 (build 19041 / 2004+) or Windows 11 and a stable Rust toolchain (`rustup`).

### 1. Build Release Binaries

```powershell
cargo build --release --workspace
```

Outputs `target\release\mio-daemon.exe`, `mio-cli.exe`, `mio-mcp.exe`, and `mio_client_cabi.dll`.

### 2. Start `mio-daemon`

```powershell
target\release\mio-daemon.exe --cursor-theme dart
```

Useful daemon flags: `--pipe <NAME>`, `--config <mio.toml>`, `--auth-token <TOKEN>` (`MIO_AUTH_TOKEN`), `--auth-token-file <PATH>`, `--audit-log <PATH>`, `--cursor-theme <dart|classic-arrow|modern-arrow|dark-core|JSON>`, `--cursor-theme-file <PATH>`, `--idle-threshold-ms <MS>`, `--uia-timeout-ms <MS>`, `--privacy-redact <true|false>`, `--no-overlay`, `--no-human-watcher`, `--no-tray`.

Press **`Ctrl+Alt+Pause`** at any time to trigger the global Emergency Stop. Clear it from the Win32 tray icon, `mio-cli resume-stop`, or `mio_resume_emergency_stop`.

### 3. Inspect & Test with `mio-cli`

```powershell
target\release\mio-cli.exe ping 10
target\release\mio-cli.exe workspaces
target\release\mio-cli.exe windows
target\release\mio-cli.exe inspect 0x0000000000012345 --max-depth 24 --max-elements 128
target\release\mio-cli.exe capture --window-id 0x0000000000012345 --out window.png
target\release\mio-cli.exe send-text --window-id 0x0000000000012345 --text "Hello from MIO"
target\release\mio-cli.exe cdp-targets --port 9222
```

> **Tip for Chromium / Electron targets:** Launch Chromium with `--remote-debugging-port=<PORT> --force-renderer-accessibility` so Chromium keeps its `RootWebArea` UIA tree attached even when unfocused, or connect directly via `mio-cli cdp-targets --port <PORT>`.

### 4. Connect AI Agents via `mio-mcp`

`mio-mcp.exe` is a native stdio MCP server exposing **27 tools** across 3 categories:

- **Discovery & Observation:** `mio_list_workspaces`, `mio_list_windows`, `mio_inspect_window`, `mio_capture_window`, `mio_capture_annotated` (Set-of-Mark), `mio_discover_cdp_targets`, `mio_poll_events`
- **Seats, Swarms & Styling:** `mio_create_seat`, `mio_destroy_seat`, `mio_bind_target`, `mio_transfer_lease`, `mio_acquire_region_lock`, `mio_set_cursor_theme`, `mio_resume_emergency_stop`
- **Atomic Input & Agent Primitives:** `mio_move_and_click`, `mio_scroll`, `mio_drag`, `mio_type_text`, `mio_insert_block`, `mio_press_key`, `mio_semantic_action`, `mio_act_mark`, `mio_click_element`, `mio_fill_form`, `mio_run_batch`, `mio_wait_for_ui`, `mio_wait_for_visual_change`

Standard MCP client config:

```json
{
  "mcpServers": {
    "mio": {
      "command": "C:\\path\\to\\mio\\target\\release\\mio-mcp.exe",
      "args": ["--endpoint", "\\\\.\\pipe\\mio-daemon-v0"]
    }
  }
}
```

Agents can also customize their own cursor live via `mio_set_cursor_theme` using a preset name (`"dart"`, `"classic-arrow"`, `"modern-arrow"`, `"dark-core"`) or an inline JSON polygon:

```json
{
  "name": "custom-dart",
  "points": [[0, 0], [18, 7], [10.5, 9.5], [8, 17]],
  "fill": "dark-core",
  "outline_use_accent": true,
  "outline_width": 1.8,
  "shadow": { "dx": 1.0, "dy": 2.0, "opacity": 0.35 },
  "badge": { "style": "dark-pill-with-dot", "offset_x": 15.0, "offset_y": 16.0 }
}
```

### 5. Embed via the Native C ABI

Include [`include/mio.h`](include/mio.h) and link `mio_client_cabi.dll`:

```c
#include "mio.h"

MioHelloConfig cfg = {
    .client_name = "agent-runtime",
    .requested_caps = 0x1FF,
    .heartbeat_ms = 2000,
    .auth_token = NULL,
};
MioClient *client = NULL;
if (mio_connect("\\\\.\\pipe\\mio-daemon-v0", &cfg, &client) != MIO_OK) {
    return 1;
}
uint64_t daemon_time_ns = 0;
mio_ping(client, 1, &daemon_time_ns);
mio_disconnect(client);
```

---

## Platform Support & Roadmap

> **Honest Scope:** Today, MIO has only been **implemented and tested on Windows 10/11**. The protocol (`mio-proto`) and core seat/arbitration engine (`mio-core`) are already OS-agnostic (`#![forbid(unsafe_code)]`), while Linux, macOS, and isolated display/session workspaces are planned future scope.

| Platform / Capability | Status | Mechanism |
| :--- | :--- | :--- |
| **Windows 10/11 Shared Desktop** | **Implemented & Tested** | `mio-backend-win` (CDP + cached UIA + targeted Win32 + `CreateSyntheticPointerDevice` + Raw Input + DirectComposition overlay + SPSC `ShmRing`) |
| **Windows Isolated Workspaces** | **Future Scope** | External WHQL-signed `IddCx` virtual display (`IsolatedVisual`) and Windows 11 Agent Workspace / isolated session integration (`IsolatedSession`) |
| **Linux (Wayland & X11)** | **Future Scope** | Wayland `ext-transient-seat-v1` + `libei` (`reis`), headless `wlroots` isolated workspaces, PipeWire capture, X11 MPX fallback |
| **macOS** | **Future Scope** | `AXUIElement` + CDP + `CGEventPostToPid`, listen-only `CGEventTap`, click-through `NSWindow` overlay excluded via `ScreenCaptureKit` (`SCContentFilter`), `Virtualization.framework` |
| **Additional Language SDKs** | **Future Scope** | Thin bindings (TypeScript/Node, Go, Zig, C++, etc.) built directly over [`include/mio.h`](include/mio.h) |

---

## Contributing

**Contributions are very welcome!** Because `mio-proto` and `mio-core` are cleanly separated from OS backends, you can contribute new platforms, bindings, or reliability improvements without touching unrelated crates.

High-impact areas looking for contributors:
- **Linux backend (`mio-backend-linux`):** Wayland `ext-transient-seat-v1` + `libei` shared backend and headless `wlroots` isolated workspaces.
- **macOS backend (`mio-backend-macos`):** `AXUIElement` + `CGEventPostToPid` + `NSWindow` capture-excluded overlay + `ScreenCaptureKit`.
- **Windows isolated workspaces:** WHQL-signed `IddCx` virtual monitor integration or Windows 11 Agent Workspace support.
- **App-compatibility & fuzz testing:** Real-world testing across Electron, WinUI 3, Qt, WPF, GTK, and browser engines, plus expanding [`fuzz/`](fuzz) harnesses.
- **Thin language SDKs** over [`include/mio.h`](include/mio.h) (`mio-cabi`).

### Contributor Guidelines

1. **Preserve the zero-invasion boundary:** Never introduce DLL injection, foreign process hooking, memory patching, or unsigned kernel drivers ([ADR-0002](docs/adr/0002-anti-cheat-safe-zero-invasion-boundary.md)).
2. **Keep modules small and readable:** Favor focused Rust files (`<= 235` lines where practical) and keep `#![forbid(unsafe_code)]` on all non-FFI/OS crates.
3. **Verify before opening a PR:**
   ```powershell
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

---

## Documentation Index

- **[Protocol Specification v0.1](docs/protocol-spec.md)** - Wire framing, transport layers, object lifecycle, message catalog, frame atomicity, and safety invariants.
- **[System Architecture & Build Blueprint](docs/architecture.md)** - Crate structure, threading model, per-OS tiered delivery router, overlay pipeline, policy guard, and testing strategy.
- **[Architecture Decision Records (ADRs)](docs/adr/README.md)** - Start with **[`docs/adr/Readme-First.md`](docs/adr/Readme-First.md)** (ASD-STE100 format & reference guide)
  - [ADR-0001: Rust Native Core with Exported C ABI](docs/adr/0001-rust-core-with-c-abi.md)
  - [ADR-0002: Anti-Cheat-Safe Zero-Invasion Boundary](docs/adr/0002-anti-cheat-safe-zero-invasion-boundary.md)
  - [ADR-0003: Unified Dual-Workspace Model (Shared & Isolated)](docs/adr/0003-dual-workspace-model-shared-and-isolated.md)
  - [ADR-0004: Tiered Per-OS Input Delivery Backends](docs/adr/0004-tiered-delivery-backends-per-os.md)
  - [ADR-0005: Non-Disruptive Seat Arbitration, Swarm Leases & Capture-Excluded Overlays](docs/adr/0005-human-first-arbitration-and-overlay-isolation.md)

---

## License

Dual-licensed under either **[MIT](LICENSE-MIT)** or **[Apache-2.0](LICENSE-APACHE)**, at your option (see [`Cargo.toml`](Cargo.toml)).
