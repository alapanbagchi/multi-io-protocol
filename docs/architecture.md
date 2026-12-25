# MIO System Architecture & Implementation Blueprint

This document explains **how MIO is built**: workspace layout, runtime threading model, per-OS tiered delivery engines, visual overlay pipeline, safety guard, C ABI boundary, and verification strategy.

---

## 1. Repository & Rust Workspace Layout

MIO is structured as a modular Cargo workspace so the wire protocol, core arbitration logic, OS backends, and C ABI compile cleanly with strict platform isolation:

```text
multi-io-protocol/
├── Cargo.toml                     # Workspace manifest
├── README.md
├── docs/
│   ├── protocol-spec.md           # Wire protocol v0.1 spec
│   ├── architecture.md            # This document
│   └── adr/                       # Architecture Decision Records
├── crates/
│   ├── mio-proto/                 # Pure Rust wire types, binary codec, SHM record layout, and USB HID keymaps
│   ├── mio-core/                  # Session/Seat state machines, Dead-Man Tracker, Lease/RegionLock & Arbitration Engine, Policy Guard
│   ├── mio-overlay/               # Cross-platform cursor/annotation/trail overlay engine + DirectComposition renderer
│   ├── mio-backend-win/           # Windows 10/11 backend (windows-rs: UIA, SyntheticPointer, PostMessage, RawInput, GDI capture, SHM ring)
│   ├── mio-bridge-cdp/            # Optional zero-injection Chromium/Electron CDP bridge and loopback target discovery
│   ├── mio-client/                # Native Rust IPC client over Named Pipe / generic streams + Windows ShmRingWriter
│   ├── mio-daemon/                # Native background daemon executable (IPC listener, SHM poller, tray/kill-switch, audit log)
│   ├── mio-cabi/                  # C-compatible dynamic/static client library matching include/mio.h
│   ├── mio-cli/                   # Command-line inspection and diagnostic client for MIO
│   ├── mio-mcp/                   # Stdio MCP server exposing 27 agent-native tools over mio-client
│   ├── mio-backend-linux/         # Planned (Phase 2): Linux backend (reis/libei, Wayland ext-transient-seat, X11 MPX, wlroots headless)
│   └── mio-backend-macos/         # Planned (Phase 4): macOS backend (AXUIElement, CGEventPostToPid, ScreenCaptureKit, Virtualization.framework)
└── include/
    └── mio.h                      # C99/C++11 header matching crates/mio-cabi/src/
```

### Dependency & Safety Hygiene
* **`mio-proto` & `mio-core`:** `#[forbid(unsafe_code)]`. All protocol decoding, state machines, rate limiting, dead-man state tracking, and lease arbitration are 100% safe Rust.
* **OS backend crates (`mio-backend-*`):** All `unsafe` FFI calls are isolated behind small, audited RAII wrappers (e.g., `ComGuard`, `SyntheticPointerHandle`, `OwnedFd`) so OS handles cannot leak on error paths or panics.

---

## 2. Runtime Threading & Concurrency Model

Input dispatch cannot block on slow UI queries (such as traversing a deep Windows UIA tree or waiting for an unresponsive app window). MIO separates responsibilities into dedicated, non-blocking execution domains:

```mermaid
flowchart LR
    IPC["IPC I/O Runtime (Tokio)<br/>Sockets / Named Pipes / Handshake"]
    SHM["Shm Fast-Path Poller Thread<br/>(High Priority, Lock-Free SPSC)"]
    CORE["Core Broker & Arbitrator<br/>(Single-Owner Event Loop / DashMap)"]
    HUMAN["Human Input Watcher Thread<br/>(Passive Raw Input / libinput)"]
    DISP["Per-Workspace Dispatcher Pool<br/>(Isolated OS Threads / COM MTA)"]
    OVL["Overlay Render Thread<br/>(60–120Hz DirectComposition / Layer-Shell)"]

    IPC --> CORE
    SHM --> CORE
    HUMAN -- "Atomic HumanActive flag + Preempt" --> CORE
    CORE --> DISP
    CORE -- "Lock-Free Cursor Snapshot" --> OVL
```

1. **Human Input Watcher Thread (Highest Priority):**
   * Runs a dedicated lightweight message loop (`WM_INPUT` with `RIDEV_INPUTSINK` on Windows; passive `libinput` / compositor listener on Linux) that sets an atomic `last_human_input_ns: AtomicU64` and pushes preemption notices to the Core Broker.
   * Zero blocking, zero hooks into other processes.
2. **Core Broker & Arbitrator:**
   * Validates framing, checks the **Policy Guard**, checks **Window Leases**, updates the **Dead-Man State Tracker** (held keys/buttons per seat), and routes each `InputFrame` to the appropriate workspace dispatcher.
3. **Per-Workspace / Per-Target Dispatcher Threads:**
   * On Windows, UIA (`IUIAutomation`) calls run on dedicated **COM MTA** worker threads with explicit `IUIAutomation2::put_TransactionTimeout` caps (overriding the 20-second default) so a hung target app can never stall other agents or the human preemption path.
   * For `Tier 4` (opt-in cooperative `SendInput`), a single serialized mutex ensures atomic micro-transactions (`save focus -> act -> yield`) that abort immediately if `last_human_input_ns` advances.
4. **Overlay Render Thread:**
   * Reads a lock-free double-buffered snapshot of all active seat cursors + annotations and composites them via GPU (DirectComposition + Direct2D on Windows; Wayland `wlr-layer-shell` on Linux). Never blocks input dispatch.

---

## 3. Per-OS Backend Specifications

### 3.1 Windows Backend (`mio-backend-win`)

**Crates:** Official Microsoft `windows` (`windows-rs`) crate with features: `Win32_UI_Accessibility`, `Win32_UI_Input`, `Win32_UI_Input_Pointer`, `Win32_UI_WindowsAndMessaging`, `Win32_Graphics_DirectComposition`, `Win32_Graphics_Direct2D`, `Win32_System_Threading`, `Win32_Security`.

#### Target Resolution & Tier Router
When a seat targets `(region_id, x, y)` or a bound `HWND`:

1. **Policy Gate (First, Always):**
   * Resolve `HWND` → `PID` (`GetWindowThreadProcessId`).
   * Query process integrity level (`GetTokenInformation(TokenIntegrityLevel)`): if higher than daemon (UIPI barrier) → `TIER_BLOCKED_BY_POLICY`.
   * Check protected process status (`PROCESS_PROTECTION_INFORMATION`), fullscreen-exclusive D3D/DXGI state, and user/default denylist (anti-cheat launchers, games, password managers) → `TIER_BLOCKED_BY_POLICY`.
2. **Tier 2 - Semantic / Direct App Bridge (Preferred for Simultaneous Typing & Clicking):**
   * **Chromium / Electron Bridge (`mio-bridge-cdp`):** If the target app has an opted-in debug/CDP socket (browser or Electron app), route `Pointer*`, `KeyEvent`, and `TextCommit` over CDP `Input.dispatchMouseEvent` / `Input.dispatchKeyEvent` / `Input.insertText`. Supports **100% true simultaneous multi-agent interaction** even in occluded or off-screen windows.
   * **Windows UI Automation (`IUIAutomation`):** Dedicated COM MTA worker with bounded `IUIAutomation2::put_TransactionTimeout` and batched `IUIAutomationCacheRequest` property reads (BFS depth 24, 512 elements, empty-wrapper skipping). Executes `IInvokeProvider::Invoke`, `IValueProvider::SetValue`, `IToggleProvider::Toggle`, and `IScrollProvider::Scroll` without moving the physical mouse or stealing focus.
3. **Tier 3 - Synthetic Multi-Pointer + Targeted Win32 Messages:**
   * **Pointer:** Use `CreateSyntheticPointerDevice` (`PT_TOUCH` | `PT_PEN`, Win 10 1809+) / `CreateSyntheticPointerDevice2` (Win 11, adding `PT_TOUCHPAD`) + `InjectSyntheticPointerInput`. Assign a distinct `pointerId` per `Seat` so multiple agents can click/drag simultaneously on touch/pointer-aware Win32/WPF/WinUI/UWP apps without moving the system mouse cursor.
   * **Typing (`TextCommit` / `KeyEvent`):** For standard Win32 controls that respond to background messages, dispatch `PostMessageW(hwnd, WM_CHAR / WM_KEYDOWN / WM_KEYUP, ...)` directly to the child control `HWND`.
4. **Tier 4 - Cooperative Serialized `SendInput` (Opt-In Only):**
   * Only used if the seat explicitly set `ALLOW_SERIALIZED_FALLBACK`, the human is idle (`now - last_human_input_ns > idle_threshold_ms`), and the target window is not policy-blocked.
   * Acquires the global foreground micro-lock, executes the frame, and immediately yields if any Raw Input event arrives.

#### Windows Cursor Overlay (`mio-overlay` on Win32)
* Single desktop-spanning borderless window with extended styles:
  * `WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`
* Rendered via **DirectComposition + Direct2D** for tear-free, low-CPU hardware compositing of N colored agent cursors, badges, teleport trails, and highlight boxes.
* Capture isolation controlled dynamically via **`SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`** so vision agents don't see overlays unless explicitly composited into their own observation pipeline.

#### Windows Isolated Workspaces
* **Mode A (`IsolatedVisual`):** Pairs with a WHQL-signed Indirect Display Driver (`IddCx`) virtual monitor placed off-screen. Agent windows are launched or moved onto the virtual monitor bounds and driven via Tiers 2–3 (UIA / CDP / Synthetic Pointer) + `Windows.Graphics.Capture` (`WGC`) per-window capture.
* **Mode B (`IsolatedSession`):** Integrates with **Windows 11 Agent Workspace** (or an isolated local Windows session / lightweight Hyper-V container running a child `mio-daemon` worker) bridged over host-guest IPC. Each isolated session gets a genuine active interactive desktop (`WinSta0\Default`) with independent focus and zero contention with the user.

---

### 3.2 Linux Backend (`mio-backend-linux`)

**Crates:** `reis` (pure-Rust `libei`/`libeis` client), `wayland-client`, `wayland-protocols`, `wayland-protocols-wlr`, `x11rb` (X11/XInput2 fallback), `xkbcommon`, `ashpd` (XDG Desktop Portal).

#### Shared Desktop (Wayland Primary)
1. **Compositor Negotiation:**
   * Probe for `ext-transient-seat-v1` + `zwlr_virtual_pointer_v1` / `zwp_virtual_keyboard_v1` (Sway, Hyprland, River, wlroots compositors), or `libei` via XDG Desktop Portal `org.freedesktop.portal.RemoteDesktop` (`liboeffis` / `ashpd` on GNOME Mutter, KDE KWin).
   * Spawn **one transient `wl_seat` per MIO `Seat`** when supported (`TIER_NATIVE_MULTI_SEAT`). Each seat gets true compositor-native independent cursor rendering and independent per-window keyboard focus.
2. **X11 Fallback:**
   * Use XInput2 (`XI2`) `XIChangeHierarchy` (`XIAddMaster`) to allocate a dedicated master pointer+keyboard pair per `Seat`, paired with `XTest` / `XSendEvent` and `AT-SPI2` (`zbus`) for semantic UI actions.
3. **Human Preemption:**
   * Monitor primary physical seat (`seat0`) motion/key events via compositor input-capture or passive event stream; emit `SeatYield` to shared-desktop agent seats immediately.

#### Isolated Parallel Workspaces
* `CreateWorkspace(IsolatedSession)` launches a lightweight **headless Wayland compositor instance** (e.g., embedded `wlroots` / `smithay`-based headless compositor or managed `weston --backend=headless` / `cage` session) with its own `WAYLAND_DISPLAY` socket (`mio-ws-<id>`).
* Applications launched inside that workspace render GPU-accelerated via DRM render nodes (`/dev/dri/renderD128`) and expose zero-copy DMA-BUF screen capture over PipeWire or `zwlr_screencopy_manager_v1`.
* Overhead per isolated workspace is tens of megabytes of RAM (orders of magnitude lighter than a VM), with **100% true simultaneous focus, cursors, and typing**.

---

### 3.3 macOS Backend (`mio-backend-macos`, Phase 2)

**Crates:** `objc2`, `core-graphics`, `core-foundation`, `accessibility-sys`.

* **Shared Desktop:**
  * Tier 2: **`AXUIElement`** (`AXPress`, `AXValue`, `AXSetValue`) + **CDP** for Chromium/Electron apps.
  * Tier 3: **`CGEventPostToPid`** for PID-targeted background events (strictly using public APIs by default; no private SPI required for safe mode).
  * Tier 4: Cooperative `CGEventPost` gated by a listen-only `CGEventTap` human-preemption watcher.
  * Overlay: Borderless floating `NSWindow` with `ignoresMouseEvents = true` and `collectionBehavior = [.canJoinAllSpaces, .stationary]`, excluded from captures explicitly via `ScreenCaptureKit` `SCContentFilter(display:excludingWindows:)` (do not rely on legacy `NSWindow.SharingType.none`, which Apple marks unused on modern macOS).
* **Isolated Workspaces:**
  * `IsolatedVisual`: Deferred from the default public-API profile (`CGVirtualDisplay` is an undocumented private CoreGraphics API; public support requires a DriverKit display extension).
  * `IsolatedSession`: `Virtualization.framework` lightweight guest VM running a `mio-daemon` worker, paired with `ScreenCaptureKit` where host capture is used.

---

## 4. Safety & Policy Guard Specification

Every `SubmitFrame` and `BindTarget` passes through `mio-core::policy::PolicyGuard`:

1. **Default Denylist (Never Targetable Without Explicit User Unlock):**
   * Known anti-cheat protected games and launchers (detected via protected process flags, fullscreen-exclusive mode, or process signature list).
   * Password managers (`1Password`, `Bitwarden`, `KeePassXC`, browser credential prompts), OS UAC/polkit/sudo dialogs, and lock screens.
2. **Hard Kill-Switch:**
   * A dedicated global OS hotkey (default `Ctrl+Alt+Pause` / configurable) registered directly by `mio-daemon` immediately halts all seats, executes the Dead-Man Release Invariant, hides all overlays, and broadcasts `EmergencyStop`.
3. **Rate & Abuse Limiting:**
   * Configurable per-seat token bucket (default: 500 pointer frames/sec, 120 key events/sec) prevents runaway agent loops from starving the OS window manager.
4. **Structured Audit Log:**
   * Optional ring-buffered audit log recording `(timestamp, session_id, seat_id, target_app, delivery_tier, op_summary)` - never logging sensitive keystroke payloads when `privacy_redact = true`.

---

## 5. C ABI & Client Ecosystem (`mio-cabi`)

`mio-cabi` compiles to `mio_client_cabi.dll` / `libmio_client_cabi.so` / `libmio_client_cabi.dylib` matching [`include/mio.h`](../include/mio.h):

```c
// Core C ABI surface (see include/mio.h for the full API)
typedef struct MioClient MioClient;

MioStatus mio_connect(const char *endpoint, const MioHelloConfig *cfg, MioClient **out_client);
MioStatus mio_create_seat(MioClient *client, uint32_t workspace_id, const MioSeatConfig *cfg, uint32_t *out_seat_id);
MioStatus mio_submit_frame(MioClient *client, uint32_t seat_id, uint32_t frame_seq,
                           const MioInputOp *ops, size_t op_count, MioFrameAck *out_ack);
MioStatus mio_poll_event(MioClient *client, uint32_t timeout_ms, MioEvent *out_event);
MioStatus mio_destroy_seat(MioClient *client, uint32_t seat_id);
void      mio_disconnect(MioClient *client);
```

This lets Rust, C/C++, TypeScript (`napi-rs`/FFI), Go (`cgo`), Swift, and MCP servers consume MIO natively with zero reimplementation of framing or shm ring buffers.

---

## 6. Verification & Testing Strategy

1. **Protocol & Fuzz Testing (`mio-proto`):** Property-based roundtrip tests (`proptest`) + `cargo-fuzz` over the binary frame decoder to guarantee zero panics on adversarial/corrupt IPC input.
2. **State Machine & Dead-Man Tests (`mio-core`):** Simulated mock backend verifying that abrupt client disconnects, `SeatYield`, and `PolicyBlocked` transitions **always** synthesize matching `Up` events for every held key, modifier, button, and touch contact.
3. **End-to-End Integration & Concurrency Tests (`mio-daemon`):** Verify concurrent multi-seat sessions, lease contention, UIA inspection, capture, and SPSC `ShmRing` delivery without cross-talk.
4. **Live OS Integration Tests:**
   * **Windows:** Simultaneous typing into 2 background Win32/WinUI + 2 Chromium (CDP) windows while moving the physical mouse; verify `WDA_EXCLUDEFROMCAPTURE` hides overlays from capture; verify Raw Input movement triggers `SeatYield` within `< 10 ms`.
   * **Linux:** Spawn 2 transient seats on Sway/Hyprland (or headless `wlroots`) and verify concurrent independent cursor movement and typing across 2 test surfaces.
