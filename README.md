# MIO — Multi-IO Native Protocol

**A native, memory-safe, anti-cheat-safe protocol and daemon enabling simultaneous virtual cursors, concurrent typing, and isolated multi-agent desktop control across Windows, Linux, and macOS.**

> **Status:** Windows v0.1 Implemented (10 Rust crates + C ABI + MCP Server + Python SDK)  
> **Implemented & Tested Today:** Windows 10/11 `mio-daemon`, DirectComposition overlay, tiered UIA/CDP/SyntheticPointer/`PostMessage` delivery, Raw Input human preemption, capture-excluded overlays, window/region capture, CDP discovery, 15-tool MCP server, C ABI, Python SDK, and SPSC `ShmRing` primitives.  
> **Future Phases:** Linux/macOS backends, external WHQL-signed `IddCx` virtual-monitor driver, and Windows 11 Agent Workspace OS integration.

---

## Why MIO Exists

Modern real-time computer-use agents (such as OpenAI Skydive, Cua, and multi-agent desktop swarms) have outgrown the legacy *"screenshot → warp mouse → click → wait"* loop. Today's models stream live video, act continuously, and increasingly run in parallel alongside humans.

Yet desktop operating systems still treat input as a **singleton bottleneck**:
1. **The Cursor War:** When an agent calls `SendInput` or `CGEventPost`, it hijacks the user's physical mouse and steals foreground keyboard focus. Humans and agents cannot work fluidly at the same time.
2. **The Parallelism Wall:** Running 4 agents simultaneously on one machine either serializes them behind a single cursor or forces heavy, slow full virtual machines for every task.
3. **The Safety Trap:** Historic multi-mouse/split-screen workarounds (DLL injection, `WndProc` hooking, unsigned kernel filter drivers) trigger kernel anti-cheats (Vanguard, Easy Anti-Cheat, BattlEye), break Secure Boot/HVCI, and look indistinguishable from malware to EDRs.

**MIO solves this at the protocol and native-daemon layer.** It gives agents a unified, sub-millisecond **Virtual Seat** abstraction—each with its own cursor, keyboard, target binding, and capture-aware visual overlay—backed strictly by official, documented OS mechanisms.

---

## Core Ideology

Every design decision in MIO is governed by six non-negotiable principles:

### 1. Human-First Cooperative Control
The human always owns the machine. On a shared desktop, physical mouse movement or keystrokes immediately take precedence through passive hardware observation, issuing instant `SeatYield` signals to agents. No agent may ever trap, block, or fight the human's cursor.

### 2. Zero-Invasion & Anti-Cheat Safety
MIO **never** injects DLLs into third-party processes, hooks foreign message loops, patches OS binaries, or installs unsigned kernel input filter drivers. Every backend uses documented, OS-sanctioned user-mode APIs (or OS-native compositor/session primitives) and enforces a strict **Policy Guard** that refuses to touch protected, elevated, fullscreen-exclusive, or sensitive windows unless explicitly permitted.

### 3. Shared Desktop & Isolated Workspaces Under One Protocol
Agents need to collaborate visibly with humans on the live desktop *and* scale horizontally in off-screen isolated workspaces. MIO models both as first-class `Workspace` objects behind the exact same wire protocol—agents do not change their control loop when moving from shared collaboration to background parallel execution.

### 4. Truthful Capabilities Over Brittle Magic
Windows, Linux, and macOS have fundamentally different input architectures. Rather than pretending every app on every OS supports arbitrary concurrent hardware focus, MIO negotiates and reports **explicit delivery tiers** (`NativeMultiSeat`, `SemanticDirect`, `SyntheticPointer`, `AppBridge`, `CooperativeSerialized`). Agents and orchestrators always know *exactly* what level of concurrency a target window supports.

### 5. Native Performance, Memory Safety by Default
Input latency directly caps the speed of real-time multimodal agents. MIO is engineered in **Rust** for deterministic, zero-GC, sub-millisecond dispatch with strict memory and thread safety across binary IPC parsers, concurrent seat state machines, and OS FFI boundaries—while exporting a clean **C ABI** so any language or agent runtime can bind natively.

### 6. Fail-Safe Dead-Man Invariants
If an agent crashes, hangs, or drops its IPC connection mid-drag or mid-chord (`Ctrl+Shift`), the daemon automatically synthesizes clean release events for all held buttons and modifiers and tears down the seat's overlay and leases. No orphaned cursors, no stuck keys.

---

## High-Level Architecture

```mermaid
flowchart TB
    subgraph Agents["AI Agents & Orchestrators (Skydive, Cua, Swarms, Custom)"]
        A1["Agent 1 (Shared Desktop)"]
        A2["Agent 2 (Shared Desktop)"]
        A3["Agent 3 (Isolated Workspace)"]
    end

    subgraph IPC["MIO Wire Protocol v0.1"]
        CP["Control Plane (Unix Socket / Named Pipe)"]
        DP["Fast Data Plane (Optional SPSC Shm Ring)"]
    end

    subgraph Daemon["mio-daemon (Rust Native Core)"]
        Router["Session & Seat Manager"]
        Arb["Human-First Arbitrator & Lease Engine"]
        Guard["Policy & Anti-Cheat Safety Guard"]
        Overlay["Capture-Aware Cursor Overlay Engine"]
    end

    subgraph Backends["Zero-Invasion OS Backends"]
        Win["Windows Backend<br/>UIA + CDP + SyntheticPointer + PostMessage<br/>IddCx / Agent Workspace"]
        Lin["Linux Backend<br/>Wayland ext-transient-seat + libei / X11 MPX<br/>Headless wlroots / PipeWire"]
        Mac["macOS Backend (Phase 2)<br/>AXUIElement + CDP + CGEventPostToPid<br/>Virtualization.framework / ScreenCaptureKit"]
    end

    A1 & A2 & A3 --> CP & DP
    CP & DP --> Router
    Router --> Guard --> Arb
    Arb --> Overlay
    Arb --> Win & Lin & Mac
```

---

## Platform Capability Summary

| Capability | Linux (Wayland) | Windows 10/11 | macOS (Phase 2) |
| :--- | :--- | :--- | :--- |
| **True Multi-Seat / Multi-Focus** | Native (`ext-transient-seat-v1` + `libei` / `wlroots`) | Via `UIA` + `CDP` + `PostMessage` (app-dependent) or Isolated Session | Via `AXUIElement` + `CDP` + `CGEventPostToPid` |
| **Multi-Cursor Pointer Delivery** | Compositor-native per-seat cursor | `CreateSyntheticPointerDevice` (`PT_TOUCH`/`PT_PEN`) + DirectComposition overlay | `AXUIElement` / PID-targeted events + `NSWindow` overlay |
| **Human Preemption Detection** | Passive `libinput` / compositor event | Passive Raw Input (`WM_INPUT`) listener | Passive `CGEventTap` (listen-only) |
| **Isolated Parallel Workspaces** | Headless Wayland compositor (`wlroots` / virtual outputs) | WHQL `IddCx` virtual display or Agent Workspace / isolated session | `Virtualization.framework` (or DriverKit display ext.) |
| **Capture-Excluded Overlays** | Compositor layer-shell exclusion | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` (Win 10 2004+) | `NSWindow.sharingType = .none` + `SCContentFilter` |
| **Anti-Cheat / EDR Safe** | Yes (100% compositor/portal protocols) | Yes (zero injection, zero unsigned drivers) | Yes (public Accessibility / CoreGraphics APIs) |

---

## Documentation Index

* **[Protocol Specification v0.1](docs/protocol-spec.md)** — Wire framing, transport layers, object lifecycle, message catalog, frame atomicity, and safety invariants.
* **[System Architecture & Build Blueprint](docs/architecture.md)** — Crate structure, threading model, per-OS tiered delivery router, overlay pipeline, policy guard, and testing strategy.
* **[Architecture Decision Records (ADRs)](docs/adr/README.md)**
  * [ADR-0001: Rust Native Core with Exported C ABI](docs/adr/0001-rust-core-with-c-abi.md)
  * [ADR-0002: Anti-Cheat-Safe Zero-Invasion Boundary](docs/adr/0002-anti-cheat-safe-zero-invasion-boundary.md)
  * [ADR-0003: Unified Dual-Workspace Model (Shared & Isolated)](docs/adr/0003-dual-workspace-model-shared-and-isolated.md)
  * [ADR-0004: Tiered Per-OS Input Delivery Backends](docs/adr/0004-tiered-delivery-backends-per-os.md)
  * [ADR-0005: Human-First Arbitration & Capture-Excluded Overlays](docs/adr/0005-human-first-arbitration-and-overlay-isolation.md)
* **[Windows Implementation Status & Open Work](docs/windows-remaining-work.md)** — Current Windows v0.1 implementation status, completed P0/P1/P2/P3.1 items, and remaining external/future work.

---

## Windows Quick Start

**Prerequisites:** Windows 10 (2004+) or Windows 11, stable Rust toolchain, and Python 3.10+ for the Python SDK tests. All commands below assume the repository root.

### 1. Build Release Binaries

```powershell
cargo build --release --workspace
```

This produces `target\release\mio-daemon.exe`, `mio-cli.exe`, `mio-mcp.exe`, and `mio_client_cabi.dll`.

### 2. Start `mio-daemon`

```powershell
target\release\mio-daemon.exe --cursor-theme figma-dart
```

Supported v0.1 daemon options include `--pipe <NAME>`, `--config <PATH>` (`mio.toml`), `--auth-token <TOKEN>` (`MIO_AUTH_TOKEN`), `--auth-token-file <PATH>`, `--audit-log <PATH>` (rotating JSONL), `--cursor-theme <PRESET|JSON>`, `--cursor-theme-file <PATH>`, `--privacy-redact`, `--idle-threshold-ms <MS>`, `--uia-timeout-ms <MS>`, `--no-overlay`, `--no-human-watcher`, `--no-tray`, and `--log-level <FILTER>`.

A pure-Win32 system tray icon (`Shell_NotifyIconW`, disable with `--no-tray`) shows live active-seat count and exposes quick actions for **Emergency Stop**, **Resume Seats**, **Toggle Overlay**, and **Quit**. Press `Ctrl+Alt+Pause` at any time for the global emergency stop, and clear it from the tray menu, `mio-cli resume-stop`, or the `mio_resume_emergency_stop` MCP tool.

### 3. Use `mio-cli`

```powershell
target\release\mio-cli.exe ping
target\release\mio-cli.exe workspaces
target\release\mio-cli.exe windows
target\release\mio-cli.exe inspect 0x0000000000012345 --max-depth 4 --max-elements 64
target\release\mio-cli.exe capture --window-id 0x0000000000012345 --out window.png
target\release\mio-cli.exe capture --region-id 1 --out desktop.png
target\release\mio-cli.exe cdp-targets --port 9222
target\release\mio-cli.exe demo-overlay --seats 3 --duration-secs 5 --theme figma-dart
target\release\mio-cli.exe bench --seats 4 --frames-per-seat 250
```

Additional commands: `send-text --window-id <HWND> --text "..."`, `resume-stop`, and global flags `--endpoint`, `--client-name`, `--auth-token`.

### 4. Connect AI Agents via `mio-mcp`

`mio-mcp` is a native stdio MCP server (protocol `2024-11-05`) exposing 15 tools:

`mio_list_workspaces`, `mio_list_windows`, `mio_inspect_window`, `mio_create_seat`, `mio_destroy_seat`, `mio_bind_target`, `mio_set_cursor_theme`, `mio_move_and_click`, `mio_type_text`, `mio_press_key`, `mio_semantic_action`, `mio_poll_events`, `mio_capture_window`, `mio_discover_cdp_targets`, `mio_resume_emergency_stop`.

Example MCP client configuration:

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

Pass `--auth-token <TOKEN>` (or set `MIO_AUTH_TOKEN`) when the daemon verifies a bearer token. `mio_capture_window` returns an MCP `image` content item (base64 PNG) plus metadata, and `mio_discover_cdp_targets` queries the loopback Chromium `/json/list` endpoint.

### 5. Use the Zero-Dependency Python SDK and C ABI

Python 3.10+ (`sdk/python/mio.py`) wraps `mio_client_cabi.dll` with no third-party packages:

```python
import sys
sys.path.insert(0, "sdk/python")
from mio import MioClient

with MioClient() as mio:
    print("daemon time ns:", mio.ping())
    print("windows:", mio.list_windows(workspace_id=1))
    with mio.create_seat(label="agent-1", color=0x3B82F6FF, badge="A1") as seat:
        seat.bind_window(0x1234, lease="exclusive")
        seat.move_abs(320, 240)
        seat.click()
        seat.type_text("hello from Python")
        width, height, png = mio.capture_window(0x1234)
        print(width, height, len(png))
```

Run the Python SDK tests:

```powershell
python -m unittest discover -s sdk/python
```

For C/C++ (or any FFI runtime), include [`include/mio.h`](include/mio.h) and link `mio_client_cabi.dll` / the import library. The C ABI exports session/seat operations, `mio_bind_target`, `mio_list_workspaces_json`, `mio_list_windows_json`, `mio_inspect_window_json`, `mio_capture_target`, `mio_resume_emergency_stop`, and `mio_free_string` / `mio_free_bytes`:

```c
#include "mio.h"

MioHelloConfig cfg = {
    .client_name = "my-agent",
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

## Development Roadmap

1. **✅ Phase 0 — Spec & Foundation (Completed):** Protocol v0.1, Architecture Blueprint, and ADRs 0001–0005.
2. **✅ Phase 1 — Windows v0.1 Core, Agent-Ready Stack & SPSC ShmRing (Completed):** `mio-proto`, `mio-core`, `mio-overlay`, `mio-bridge-cdp`, `mio-backend-win`, `mio-client`, `mio-daemon`, `mio-cabi`, `mio-cli`, and `mio-mcp`; DirectComposition ghost-cursor overlay with `WDA_EXCLUDEFROMCAPTURE` and 4 presets + custom JSON themes; UIA inspection/actions + `CreateSyntheticPointerDevice` (`PT_TOUCH`/`PT_PEN`) + `PostMessageW` + CDP bridge and loopback discovery; Raw Input human preemption and `Ctrl+Alt+Pause` emergency stop + `ResumeEmergencyStop`; window/region PNG capture; full C ABI + zero-dependency Python SDK; 15-tool MCP server; lock-free 64-byte-header/64-byte-record SPSC `ShmRing` primitives and `OpenShmRing`/`ShmRingReady` negotiation.
3. **⬜ Phase 2 — Linux Native Backend (Future):** Wayland `ext-transient-seat-v1` + `libei` (`reis`) shared backend, X11 MPX fallback, and headless `wlroots` isolated workspace manager.
4. **⬜ Phase 3 — Windows Isolated Workspaces (Future / External):** External WHQL-signed `IddCx` virtual-monitor driver integration for `IsolatedVisual` and Windows 11 Agent Workspace / isolated session integration for `IsolatedSession` (workspace metadata scaffolding exists in `mio-backend-win`, but the OS/driver integration is not part of Windows v0.1).
5. **⬜ Phase 4 — macOS Backend & Additional SDKs (Future):** macOS `AXUIElement` + `CGEventPostToPid` + `Virtualization.framework` backend, plus TypeScript/other thin client wrappers over the C ABI.
