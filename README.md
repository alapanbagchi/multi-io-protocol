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

<p align="center">
  <a href="docs/assets/mio-demo.mp4">
    <img src="docs/assets/mio-demo.gif" alt="MIO 4-seat simultaneous demo: two Aim Trainer windows and two Notepads driven concurrently with zero focus steal" width="880" />
  </a>
  <br />
  <sub>
    <strong>4 independent virtual seats running simultaneously on Windows 11</strong> (2x Aim Trainer + 2x Notepad, zero focus stealing, live DirectComposition cursors &amp; teleport trails) · <a href="docs/assets/mio-demo.mp4">Watch full 1080p 60 FPS MP4</a>
  </sub>
</p>

> **Current Support:** Built, benchmarked, and verified exclusively on **Windows 10 (2004+) / Windows 11**.  
> **Future Scope:** Linux (Wayland [`ext-transient-seat-v1`](https://wayland.app/protocols/ext-transient-seat-v1) / [`libei`](https://gitlab.freedesktop.org/libinput/libei) / [`wlroots`](https://gitlab.freedesktop.org/wlroots/wlroots)), macOS ([`AXUIElement`](https://developer.apple.com/documentation/applicationservices/axuielement) / [`CGEventPostToPid`](<https://developer.apple.com/documentation/coregraphics/cgevent/posttopid(_:)>) / [`Virtualization.framework`](https://developer.apple.com/documentation/virtualization)), and Windows isolated display/session workspaces ([`IddCx`](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/indirect-display-driver-model-overview) / [Windows Agentic](https://developer.microsoft.com/en-us/windows/agentic)). **Contributions are warmly welcome.**

---

## Why MIO Exists

Modern AI agents can plan, browse, code, and spawn parallel subagents simultaneously. They are naturally **multiprocess** - yet desktop operating systems still trap them behind **one physical cursor and one foreground keyboard focus**.

That mismatch creates three hard walls for real-time computer-use agents:

1. **The Singleton I/O Bottleneck:** Multiprocessing agent swarms are forced to take turns over one mouse ([`SendInput`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)) or spin up heavyweight, high-latency VMs just to operate two apps at once.
2. **The Human-Agent Cursor War:** Single-cursor automation steals window focus, warps the user's physical mouse, overwrites the clipboard, and leaves stuck modifiers (`Ctrl`/`Shift`) whenever an agent crashes or times out.
3. **The Anti-Cheat & Security Trap:** Existing multi-cursor workarounds on Windows rely on DLL injection and in-process API/`WndProc` hooking (for example, [ProtoInput](https://github.com/Ilyaki/ProtoInput) in [Nucleus Co-Op](https://github.com/SplitScreen-Me/splitscreenme-nucleus)) or kernel-mode HID filter drivers (for example, [Interception](https://github.com/oblitum/Interception)). Those approaches conflict with kernel anti-cheats ([Riot Vanguard](https://support-valorant.riotgames.com/hc/en-us/articles/360046160933-What-is-Vanguard), [Easy Anti-Cheat](https://dev.epicgames.com/docs/game-services/anti-cheat), [BattlEye](https://www.battleye.com/support/faq/)), violate [Memory Integrity (HVCI)](https://learn.microsoft.com/en-us/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity) ([Riot VBS/HVCI policy](https://support-valorant.riotgames.com/hc/en-us/articles/16941220890899-Addressing-Virtualization-based-security-VBS-settings-on-Windows-10-VAN9005-VALORANT)) and [Kernel-Mode Code Signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-), or hit [Microsoft driver block rules](https://learn.microsoft.com/en-us/windows/security/application-security/application-control/app-control-for-business/design/microsoft-recommended-driver-block-rules) and EDR tampering detections.

**MIO is built agent-first from the ground up - without disrupting the human's workflow.** It gives every agent its own **Virtual Seat** - an independent virtual cursor, keyboard channel, exclusive or shared window lease, sub-window region lock, and customizable GPU overlay - delivered strictly through documented, zero-invasion OS APIs so agents run at full speed in parallel while you keep working uninterrupted on the same machine.

---

## What Has Been Built (Windows v0.1)

MIO is implemented end-to-end in pure **Rust** (10 workspace crates, an exported **C ABI**, a diagnostic CLI, and a 27-tool native **[MCP](https://modelcontextprotocol.io/specification/2024-11-05) server**) with zero runtime dependencies outside the OS:

- **Versioned Binary Wire Protocol & SPSC Shared-Memory Ring (`mio-proto`)**
  - Fixed 24-byte framed envelope (`MI` magic, typed opcodes, capability bitmasks, atomic multi-op input frames up to 64 ops).
  - Event-driven, lock-free 64-byte-header / 64-byte-record SPSC `ShmRing` ([`CreateFileMappingW`](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-createfilemappingw) + Win32 [`WaitForMultipleObjects`](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitformultipleobjects)) for high-frequency continuous trajectories.
- **Multi-Seat Arbitration & Swarm Coordination (`mio-core`)**
  - Concurrent seat lifecycle, exclusive and shared-read-only window leases, atomic zero-gap **`TransferLease`** handoffs, and sub-window **`AcquireRegionLock`** pane reservations so multiple agents can safely collaborate even inside the same window.
  - Per-seat rate limiting, heartbeat liveness tracking, and automatic **Dead-Man Release** (releasing all held mouse buttons, touches, and keyboard modifiers on disconnect, crash, yield, or emergency stop).
- **Tiered Zero-Focus-Steal Windows Delivery (`mio-backend-win` & `mio-bridge-cdp`)**
  - **Tier 1 - Native App Bridges (CDP):** Loopback-only [Chrome DevTools Protocol (`Input`)](https://chromedevtools.github.io/devtools-protocol/tot/Input/) client + `/json/list` target discovery.
  - **Tier 2 - Cached Semantic UI Automation (UIA):** Dedicated COM MTA [UI Automation](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview) worker with bounded [`TransactionTimeout`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomation2-put_transactiontimeout), [`IUIAutomationCacheRequest`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nn-uiautomationclient-iuiautomationcacherequest) batched property reads, breadth-first document-order traversal up to depth 24 (512 elements), and empty-wrapper filtering so deep Chrome/Electron DOMs are fast and clean.
  - **Tier 3 - Targeted Synthetic Input:** Occlusion-safe child control resolution with bounded TTL caching (`Chrome_RenderWidgetHostHWND`, `Edit`/`RichEditD2DPT`, Win32 controls), targeted [`PostMessageW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew) mouse/button/drag/scroll/key/text delivery without stealing focus or touching the human clipboard, and [`CreateSyntheticPointerDevice`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice) / [`InjectSyntheticPointerInput`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-injectsyntheticpointerinput) (`PT_TOUCH` / `PT_PEN` with `POINTER_FEEDBACK_NONE`).
  - **Tier 4 - Cooperative Serialized Fallback:** Explicit opt-in only (`SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK`), never used silently.
  - **Per-Monitor-V2 DPI Awareness & Hot-Plug Topology:** Native [`DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`](https://learn.microsoft.com/en-us/windows/win32/hidpi/dpi-awareness-context) ([`SetProcessDpiAwarenessContext`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocessdpiawarenesscontext)) with `WM_DISPLAYCHANGE` refresh and `WorkspaceTopologyChanged` broadcasts.
- **Capture-Aware GPU Cursor Overlay (`mio-overlay`)**
  - Hardware-accelerated Direct3D 11 + [Direct2D](https://learn.microsoft.com/en-us/windows/win32/direct2d/direct2d-portal) + [DirectComposition](https://learn.microsoft.com/en-us/windows/win32/directcomp/directcomposition-portal) transparent click-through overlay ([`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP`](https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles)) with coalesced `WM_APP_REDRAW` wakeups and shared GPU brush reuse.
  - **Capture Exclusion:** [`SetWindowDisplayAffinity`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)`(WDA_EXCLUDEFROMCAPTURE)` keeps agent cursors invisible to screen capture and vision models unless explicitly shown.
  - **Agent-Controlled Live Themes:** 4 built-in presets (`dart`, `classic-arrow`, `modern-arrow`, `dark-core`) plus arbitrary live JSON polygon definitions (vertices, fill, outline, drop shadow, badge pill) cached as GPU [`ID2D1PathGeometry`](https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nn-d2d1-id2d1pathgeometry).
  - **Agent-Native Visual Feedback:** Automatic 250 ms fading **teleport ghost trails** and target halos on cursor jumps (`>= 48 px`), click pulse rings, and highlight boxes.
- **27-Tool Agent-Native MCP Server (`mio-mcp`)**
  - Built on the [Model Context Protocol (`2024-11-05`)](https://modelcontextprotocol.io/specification/2024-11-05): instant coordinate teleportation (`mio_move_and_click`, `mio_scroll`, `mio_drag`), atomic multi-step batching (`mio_run_batch`), [Set-of-Mark](https://arxiv.org/abs/2310.11441) annotated screenshots (`mio_capture_annotated` + `mio_act_mark`), live semantic locators (`mio_click_element`, `mio_fill_form`), native state waiters (`mio_wait_for_ui`, `mio_wait_for_visual_change`), fast structured UIA diffs (`verify_effect: true, verify_mode: "uia" | "full"`), 64 KiB bulk text insertion (`mio_insert_block`), and swarm lease/region tools.
- **Native C ABI (`mio-cabi` + [`include/mio.h`](include/mio.h))**
  - Exports the full client surface via `mio_client_cabi.dll` so C, C++, TypeScript, Zig, Go, or any FFI-capable agent runtime can embed MIO directly.

### Background & Occluded Window Control

When a virtual seat is bound to a target (`window_id` or `cdp_url`), agents can **click and type directly into background windows** without bringing them to the foreground, moving your mouse, or interrupting whatever app you are using:

| Target Window State | Clicking | Typing | Mechanism |
| :--- | :--- | :--- | :--- |
| **Unfocused (visible)** | **Supported** (Tiers 1, 2, 3) | **Supported** (Tiers 1, 2, 3) | Bound windows receive targeted [`PostMessageW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew) mouse/key/char events, [UIA](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview) patterns, or direct [CDP `Input`](https://chromedevtools.github.io/devtools-protocol/tot/Input/) commands with zero focus stealing. |
| **Occluded (covered behind another window)** | **Supported** (Tiers 1, 2, 3) | **Supported** (Tiers 1, 2, 3) | Child controls are resolved inside the bound `root` HWND via [`ChildWindowFromPointEx`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-childwindowfrompointex) rather than global z-order hit-testing ([`WindowFromPoint`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-windowfrompoint)), so covering windows do not intercept input. |
| **Minimized to taskbar** | **CDP / UIA [`Invoke`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-iinvokeprovider) only** | **CDP / UIA [`ValuePattern`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-ivalueprovider) only** | Windows moves minimized windows off-screen (`-32000, -32000`), so coordinate-based clicks and window capture require keeping the window non-minimized (behind other windows is fine). |

> **Practical Notes:** Bind seats to a `window_id` or `cdp_url` for occluded background delivery (unbound [`InjectSyntheticPointerInput`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-injectsyntheticpointerinput) follows global screen z-order). For unfocused Chromium/Electron pages whose JS relies strictly on `onKeyDown`, bind via `cdp_url` (Tier 1) for full keyboard fidelity. Apps that explicitly check [`GetForegroundWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow) inside their own handler and drop inactive messages require isolated workspaces (future scope).

---

## Architecture

MIO separates its OS-agnostic protocol, seat/lease broker, CDP bridge, MCP server, C ABI, and overlay state engine from thin per-OS `PlatformBackend` and `OverlayRenderer` plugins. Solid boxes below are **implemented on Windows today**; dashed boxes are **coming soon**.

```mermaid
flowchart TB
    subgraph SharedClients["Shared Client & Agent Layer (Identical on Windows, Linux, macOS)"]
        MCP["mio-mcp: 27 Native Agent Tools (MCP)"]
        CABI["mio-cabi + include/mio.h (FFI)"]
        CLI["mio-cli & mio-client (Rust SDK)"]
    end

    subgraph IPC["MIO Wire Protocol v0.1 (mio-proto: Shared Binary Framing & 64B ShmRing)"]
        IPCWin["Windows: Named Pipe (SID DACL) + CreateFileMappingW"]
        IPCUnix["Linux & macOS (Coming Soon): Unix Socket (0600) + shm_open"]
    end

    subgraph Core["Shared Core Daemon Engine (mio-daemon + mio-core + mio-overlay core)"]
        Broker["Seat Manager, Exclusive/Shared Leases & Region Locks"]
        Arb["Arbitrator, Human-Safe Yield & Dead-Man Release"]
        Guard["Policy & Anti-Cheat Guard"]
        OvlCore["OverlayStateStore, JSON CursorTheme & Teleport Trails"]
        CDP["Tier 1 Shared: mio-bridge-cdp (Chromium / Electron)"]
    end

    subgraph WinBackend["Windows Backend - Implemented (mio-backend-win + mio-overlay/win)"]
        WinIO["Tier 2/3: Cached UIA + PostMessageW + SyntheticPointer"]
        WinWatch["Passive Raw Input (RIDEV_INPUTSINK) + Ctrl+Alt+Pause"]
        WinOvl["Direct2D + DirectComposition Overlay (WDA_EXCLUDEFROMCAPTURE)"]
        WinIso["Isolated Workspaces: IddCx / Windows Agentic (Coming Soon)"]
    end

    subgraph LinuxBackend["Linux Backend - Coming Soon (mio-backend-linux + mio-overlay/linux)"]
        LinIO["Tier 2/3: AT-SPI2 + Wayland ext-transient-seat / libei / X11 MPX"]
        LinWatch["Passive libinput / Compositor Idle Watcher"]
        LinOvl["Wayland wlr-layer-shell Overlay + PipeWire Capture"]
        LinIso["Isolated Workspaces: Headless wlroots Compositor"]
    end

    subgraph MacBackend["macOS Backend - Coming Soon (mio-backend-macos + mio-overlay/macos)"]
        MacIO["Tier 2/3: AXUIElement + CGEventPostToPid"]
        MacWatch["Listen-Only CGEventTap Watcher"]
        MacOvl["Click-Through NSWindow + ScreenCaptureKit Exclusion"]
        MacIso["Isolated Workspaces: Virtualization.framework"]
    end

    MCP & CABI & CLI --> IPCWin
    MCP & CABI & CLI -.-> IPCUnix
    IPCWin --> Broker
    IPCUnix -.-> Broker
    Broker --> Guard --> Arb
    Arb --> OvlCore
    Arb --> CDP
    Arb --> WinIO
    WinWatch --> Arb
    OvlCore --> WinOvl
    Arb -.-> WinIso
    Arb -.-> LinIO
    LinWatch -.-> Arb
    OvlCore -.-> LinOvl
    Arb -.-> LinIso
    Arb -.-> MacIO
    MacWatch -.-> Arb
    OvlCore -.-> MacOvl
    Arb -.-> MacIso

    style IPCUnix stroke-dasharray: 5 5
    style WinIso stroke-dasharray: 5 5
    style LinuxBackend stroke-dasharray: 5 5
    style MacBackend stroke-dasharray: 5 5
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
| **Process Isolation** | Talks strictly through documented user-mode OS APIs ([UIA](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview), [CDP](https://chromedevtools.github.io/devtools-protocol/tot/Input/), [`CreateSyntheticPointerDevice`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice), [`PostMessageW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew), [DirectComposition](https://learn.microsoft.com/en-us/windows/win32/directcomp/directcomposition-portal)). | **Never** injects DLLs ([`CreateRemoteThread`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createremotethread), [`SetWindowsHookExW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowshookexw) DLL injection), hooks `WndProc`, or patches foreign memory / IAT tables. |
| **Kernel & Boot Integrity** | Runs 100% in standard unprivileged user mode; compatible with Secure Boot and [HVCI / VBS](https://learn.microsoft.com/en-us/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity). | **Never** loads unsigned kernel drivers, filter drivers, or bypasses [Kernel-Mode Code Signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-). |
| **Anti-Cheat / Protected Targets** | Enforces an active **Policy Guard** with cached PID/HWND probes ([`GetProcessInformation`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocessinformation)) that refuses elevated ([UIPI](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-changewindowmessagefilterex)), [Protected Process Light (PPL)](https://learn.microsoft.com/en-us/windows/win32/services/protecting-anti-malware-services-), secure-desktop/credential, and fullscreen-exclusive windows (games). | **Never** attempts to elevate privileges, spoof hardware HID descriptors, or send input into fullscreen-exclusive / anti-cheat-protected processes. |
| **Non-Disruptive Human Workflow** | Agents operate on bound windows in the background without stealing focus or touching the system clipboard; passive [Raw Input](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerrawinputdevices) ([`RIDEV_INPUTSINK`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawinputdevice)) lets agents yield cleanly (`SeatYield`) if you interact with the same desktop. | **Never** hijacks your physical cursor, steals foreground focus unexpectedly, blocks your input, or overwrites your clipboard. |
| **Emergency Stop & Crash Safety** | Global `Ctrl+Alt+Pause` kill-switch + tray menu stop + automatic **Dead-Man Release** of all held buttons/keys on client disconnect or crash. | **Never** leaves orphaned virtual cursors, held mouse drags, or stuck modifier keys behind. |
| **Local IPC Security** | Locks Named Pipes with a current-user-SID Windows DACL ([Named Pipe Security](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)), supports optional bearer token verification (`--auth-token`), loopback-only CDP enforcement, and privacy-redacted rotating JSONL audit logs. | **Never** binds unauthenticated network listeners or exposes cross-user IPC pipes. |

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
| **Windows 10/11 Shared Desktop** | **Implemented & Tested** | `mio-backend-win` ([CDP](https://chromedevtools.github.io/devtools-protocol/tot/Input/) + cached [UIA](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview) + targeted [`PostMessageW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew) + [`CreateSyntheticPointerDevice`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice) + [Raw Input](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerrawinputdevices) + [DirectComposition](https://learn.microsoft.com/en-us/windows/win32/directcomp/directcomposition-portal) overlay + SPSC `ShmRing`) |
| **Windows Isolated Workspaces** | **Future Scope** | External WHQL-signed [`IddCx`](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/indirect-display-driver-model-overview) virtual display (`IsolatedVisual`) and [Windows 11 Agentic](https://developer.microsoft.com/en-us/windows/agentic) / isolated session integration (`IsolatedSession`) |
| **Linux (Wayland & X11)** | **Future Scope** | Wayland [`ext-transient-seat-v1`](https://wayland.app/protocols/ext-transient-seat-v1) + [`libei`](https://gitlab.freedesktop.org/libinput/libei) ([`reis`](https://docs.rs/reis/latest/reis/)), headless [`wlroots`](https://gitlab.freedesktop.org/wlroots/wlroots) isolated workspaces, [PipeWire](https://pipewire.org/) capture, [X11 XI2 MPX](https://gitlab.freedesktop.org/xorg/proto/xorgproto/-/blob/master/specs/XI2proto.txt) fallback |
| **macOS** | **Future Scope** | [`AXUIElement`](https://developer.apple.com/documentation/applicationservices/axuielement) + [CDP](https://chromedevtools.github.io/devtools-protocol/tot/Input/) + [`CGEventPostToPid`](<https://developer.apple.com/documentation/coregraphics/cgevent/posttopid(_:)>), [listen-only `CGEventTap`](https://developer.apple.com/documentation/coregraphics/cgeventtapoptions/listenonly), click-through `NSWindow` overlay excluded via [`ScreenCaptureKit`](https://developer.apple.com/documentation/screencapturekit) ([`SCContentFilter`](<https://developer.apple.com/documentation/screencapturekit/sccontentfilter/init(display:excludingwindows:)>)), [`Virtualization.framework`](https://developer.apple.com/documentation/virtualization) |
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
