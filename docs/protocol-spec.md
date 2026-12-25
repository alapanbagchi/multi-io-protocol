# MIO Wire Protocol Specification (v0.1-draft)

This document defines the **Multi-IO (MIO) Wire Protocol** - a binary, capability-negotiated, local IPC protocol connecting AI agents and orchestrators to the native `mio-daemon`.

The protocol draws architectural inspiration from **Freedesktop `libei`** (seats, regions, atomic frames, capability negotiation), **Wayland `ext-transient-seat-v1`** (ephemeral per-agent seats), **Chrome DevTools Protocol** (target-scoped bindings), and human-first cooperative desktop arbitration with non-interactive visual overlay feedback.

---

## 1. Design Goals

1. **Sub-millisecond dispatch:** Compact binary framing with zero text parsing on the hot path and an optional lock-free shared-memory ring buffer for continuous pointer trajectories.
2. **Frame atomicity:** Related input changes (e.g., move + modifier down + button press) are committed atomically via `FrameCommit` with monotonic timestamps.
3. **Semantic + Coordinate duality:** Supports both raw spatial pointer/keyboard events *and* structured semantic actions (`TextCommit`, `SemanticInvoke`, `SemanticSetValue`) so non-invasive OS backends (Windows UIA, macOS AX, CDP) can achieve true simultaneous execution without stealing focus.
4. **Explicit truth about concurrency:** Backends negotiate and report exact delivery guarantees per seat and per target window - never silently degrading without informing the client.
5. **Crash-safe invariants:** Every stateful resource (`Seat`, `Lease`, pressed keys/buttons, overlay cursors) is bound to the client connection lifetime and automatically unwound on disconnect or heartbeat timeout.

---

## 2. Transport Layer

### 2.1 Control Plane (Required)
Reliable, ordered, connection-oriented local IPC:
* **Windows:** Named Pipe at `\\.\pipe\mio-daemon-v0` (protected by DACL restricted to the current user SID or authorized agent group).
* **Linux / macOS:** Unix Domain Socket at `$XDG_RUNTIME_DIR/mio-daemon-v0.sock` (permissions `0600`).

Every control-plane message uses the binary envelope defined in Section 3.

### 2.2 Fast Data Plane (Optional, Negotiated)
For high-frequency pointer streaming (e.g., 120–500 Hz continuous trajectories from vision-action models), a client may request a **per-seat Shared-Memory SPSC Ring Buffer** (`OpenShmRing` / `ShmRingReady`):
* Backed by `CreateFileMapping` (Windows; pagefile-backed section named `Local\mio-shm-<pid>-<seat_id>-<gen>` with wake event `<name>-evt`) or `memfd_create` / `shm_open` passed via `SCM_RIGHTS` FD passing (Linux/macOS).
* **Ring layout:** a 64-byte, 64-byte-aligned `ShmRingHeader` followed immediately by `capacity` 64-byte, cache-line-aligned `ShmInputRecord` slots (`total_bytes = 64 + capacity * 64`). `capacity` is a power of two; the default is `256` and the maximum is `4096`.
* **`ShmRingHeader` (64 bytes, `#[repr(C, align(64))]`):** `magic: u32` (`0x4D494F53`, `"MIOS"`), `version: u32` (`1`), `capacity: u32`, `seat_id: u32`, `write_idx: u32` (producer cursor), `read_idx: u32` (consumer cursor), `dropped: u32`, `flags: u32`, `reserved: [u8; 32]`.
* **`ShmInputRecord` (64 bytes, `#[repr(C, align(64))]`):** `op_tag: u16` (matches `InputOp` tags: `1=PointerMoveAbs`, `2=PointerMoveRel`, `3=PointerButton`, `4=PointerScroll`, `6=KeyEvent`), `flags: u16`, `seat_id: u32`, `frame_seq: u32`, `region_id: u32`, `x: f32`, `y: f32`, `dx: f32`, `dy: f32`, `timestamp_ns: u64`, `sequence: u64`, `reserved: [u8; 16]` (must be zeroed by producers). For `SHM_OP_KEY_EVENT`, `flags` packs `low byte = KeyState` (`0=Up, 1=Down, 2=Repeat`) and `high byte = 8-bit HID modifier mask` (`(flags >> 8) & 0xff`), with the HID usage stored in `region_id`. For `SHM_OP_POINTER_BUTTON`, `low byte = MouseButton` and bit `0x0100 = pressed`. For `SHM_OP_POINTER_SCROLL`, `low byte = ScrollUnit`.
* Lock-free Single-Producer (agent) / Single-Consumer (daemon) access via atomic `write_idx` / `read_idx` cursors with acquire/release ordering, signaled via an `Event` handle (Windows) or `eventfd` (Linux) when the consumer sleeps.
* Control operations (workspace creation, target binding, lease acquisition, policy errors) always remain on the Control Plane.

---

## 3. Binary Wire Framing

All multi-byte integers are **little-endian**. Strings are **UTF-8**, length-prefixed (`u32` byte length, no null terminator).

### 3.1 Message Envelope (24-byte Fixed Header)

```text
 0                   1                   2                   3
 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|         magic (0x4D49)        |  ver_major    |  ver_minor    |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|           msg_type            |             flags             |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                         payload_len                           |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                            seq_id                             |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                      timestamp_ns (low)                       |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                      timestamp_ns (high)                      |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                    payload (payload_len bytes)                |
~                              ...                              ~
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
```

| Field | Type | Description |
| :--- | :--- | :--- |
| `magic` | `u16` | Constant `0x4D49` (`"MI"`). Invalid magic closes connection immediately. |
| `ver_major` | `u8` | Protocol major version (`0` for draft). Incompatible major version returns `ERR_VERSION_MISMATCH`. |
| `ver_minor` | `u8` | Protocol minor version (`1`). Backward-compatible feature additions. |
| `msg_type` | `u16` | Opcode identifying message kind (Section 6). |
| `flags` | `u16` | Bitmask: `0x0001 = EXPECT_ACK`, `0x0002 = IS_RESPONSE`, `0x0004 = IS_EVENT`, `0x0008 = HIGH_PRIORITY`. |
| `payload_len` | `u32` | Byte length of payload. Hard max: `1 MiB` (`1_048_576` bytes); larger frames terminate the session. |
| `seq_id` | `u32` | Monotonic per-direction sequence number. Responses echo the request's `seq_id`. |
| `timestamp_ns` | `u64` | Monotonic clock timestamp in nanoseconds (`CLOCK_MONOTONIC` / `QueryPerformanceCounter`). |

---

## 4. Core Object Model & Identifiers

Every object created within the daemon has an opaque `u32` handle (`0` is reserved as `INVALID_ID`).

### 4.1 `Session`
Represents one authenticated agent or orchestrator connection.
* Negotiates protocol version, heartbeat interval (`heartbeat_ms`, default `2000`, timeout `3×`), and global daemon capabilities.
* Owns 0..N `Seat`s and 0..N provisioned `IsolatedWorkspace`s.

### 4.2 `Workspace` & `Region`
A `Workspace` is a coordinate space and windowing context:
* `WorkspaceKind::SharedDesktop (0)`: The human's live interactive desktop. Always exists (`workspace_id = 1`).
* `WorkspaceKind::IsolatedVisual (1)`: Off-screen virtual monitor attached to the active session (e.g., Windows WHQL `IddCx` virtual display; macOS DriverKit display extension).
* `WorkspaceKind::IsolatedSession (2)`: Fully independent display + input/focus context (e.g., Linux headless Wayland compositor, Windows 11 Agent Workspace / isolated session, macOS VM).

Each `Workspace` exposes 1..N **`Region`** descriptors (one per logical monitor/output):
```text
Region {
    region_id:      u32,
    x:              i32,    // Virtual desktop origin X (logical px)
    y:              i32,    // Virtual desktop origin Y (logical px)
    width:          u32,    // Logical width
    height:         u32,    // Logical height
    scale_x_fp16:   u32,    // DPI scale factor in 16.16 fixed-point (e.g. 1.5x = 0x00018000)
    scale_y_fp16:   u32,
    refresh_mhz:    u32,    // Refresh rate in millihertz (e.g. 60000)
    flags:          u32,    // PRIMARY=0x1, VIRTUAL=0x2, CAPTURE_AVAILABLE=0x4
    name:           String, // e.g. "DP-1", "MIO-HEADLESS-0"
}
```

### 4.3 `Seat`
A `Seat` is an independent virtual input identity inside a `Workspace`.
* **Components:** Virtual Pointer + Virtual Keyboard + optional `TargetBinding` + optional `OverlayConfig`.
* **Capabilities bitmask (`seat_caps: u64`):**
  * `CAP_POINTER_ABS (1 << 0)` - Absolute pointer positioning
  * `CAP_POINTER_REL (1 << 1)` - Relative pointer deltas
  * `CAP_MULTI_TOUCH (1 << 2)` - Multi-contact touch/pen pointer IDs
  * `CAP_KEYBOARD_RAW (1 << 3)` - Physical keycode press/release (shortcuts, modifiers)
  * `CAP_TEXT_COMMIT (1 << 4)` - Direct UTF-8 text insertion (layout-independent)
  * `CAP_SEMANTIC_UI (1 << 5)` - Accessibility / UIA / AX / CDP element actions
  * `CAP_OVERLAY (1 << 6)` - Dedicated rendered cursor + label + annotations
  * `CAP_CAPTURE_EXCLUDE (1 << 7)` - Overlay can be hidden from screen capture
  * `CAP_TRUE_CONCURRENT_FOCUS (1 << 8)` - Can type/click simultaneously with another active seat without serializing focus

### 4.4 `TargetBinding` & `DeliveryTier`
A `Seat` can operate either **workspace-wide** (coordinate targeting across the workspace) or **target-bound** (pinned to a specific OS window handle / surface / PID / CDP endpoint).

When bound (or hovering over a window), the daemon resolves and reports the active **`DeliveryTier`**:
1. `TIER_NATIVE_MULTI_SEAT (1)` - OS compositor natively provides independent pointer & keyboard focus (Linux Wayland `ext-transient-seat-v1` / `libei`, X11 MPX, or dedicated `IsolatedSession`).
2. `TIER_SEMANTIC_DIRECT (2)` - Accessibility / UIA / AX or App Bridge (CDP) direct delivery; zero focus stealing, fully concurrent.
3. `TIER_SYNTHETIC_POINTER (3)` - OS multi-pointer injection (`CreateSyntheticPointerDevice` `PT_TOUCH`/`PT_PEN`) + targeted window messages (`PostMessage` / `CGEventPostToPid`); no physical cursor hijacking.
4. `TIER_COOPERATIVE_SERIALIZED (4)` - Micro-serialized foreground injection (`SendInput` / `CGEventPost`) gated by the Arbitrator with immediate human preemption. **Disabled by default** unless the seat opts in via `ALLOW_SERIALIZED_FALLBACK`.
5. `TIER_BLOCKED_BY_POLICY (5)` - Target is protected (anti-cheat, elevated/UIPI, fullscreen-exclusive, password manager, or user denylist). All input is dropped and `PolicyBlocked` is emitted.

---

## 5. Lifecycle & Arbitration State Machines

### 5.1 Seat State Machine

```mermaid
stateDiagram-v2
    [*] --> Created: CreateSeat
    Created --> Active: AcquireLease / Ready
    Active --> Yielded: HumanActivity (SharedDesktop)
    Yielded --> Active: HumanIdleTimeout / ExplicitResume
    Active --> PolicyBlocked: Hover or Bind Protected Target
    PolicyBlocked --> Active: Leave Protected Target
    Active --> Destroyed: DestroySeat / Disconnect
    Yielded --> Destroyed: DestroySeat / Disconnect
    PolicyBlocked --> Destroyed: DestroySeat / Disconnect
    Destroyed --> [*]
```

### 5.2 Dead-Man Release Invariant (Mandatory)
Every `Seat` tracks its exact active input state inside `mio-daemon`:
* Set of currently pressed `keycodes` (`HashSet<u32>`)
* Active modifier bitmask (`Shift`, `Ctrl`, `Alt`, `Super`)
* Active mouse buttons (`u32` bitmask) and active synthetic pointer contact IDs

On **any** of the following transitions - `DestroySeat`, `SeatYield` (human preemption), `PolicyBlocked`, heartbeat expiration, or unexpected socket EOF - the daemon **must synchronously emit release events** for every held key, modifier, button, and touch contact before releasing leases or tearing down the seat.

### 5.3 Per-Window Leases
To prevent two AI agents from corrupting each other's UI state inside the same window:
* A `Seat` may request a `WindowLease` (`Exclusive` or `SharedReadOnly`) on a target window handle.
* If Seat B attempts to act on a window exclusively leased by Seat A, the daemon rejects the frame with `ERR_LEASE_CONTESTED` (identifying the holding seat ID) unless Seat B explicitly sets `LEASE_PREEMPT` with higher orchestrator priority.

---

## 6. Message Catalog

### 6.1 Session & Handshake (`0x0001–0x00FF`)
| Opcode | Name | Dir | Payload Summary |
| :--- | :--- | :--- | :--- |
| `0x0001` | `Hello` | C→D | `client_name: String`, `client_pid: u32`, `requested_caps: u64`, `heartbeat_ms: u32`, `auth_token: Bytes` |
| `0x0002` | `HelloAck` | D→C | `session_id: u32`, `daemon_version: String`, `os_kind: u8`, `granted_caps: u64`, `heartbeat_ms: u32` |
| `0x0003` | `Ping` | C↔D | `nonce: u64` |
| `0x0004` | `Pong` | C↔D | `nonce: u64`, `daemon_time_ns: u64` |
| `0x0005` | `Error` | D→C | `ref_seq_id: u32`, `error_code: u16`, `seat_id: u32`, `message: String` |
| `0x0006` | `Goodbye` | C→D | `reason: u16` (triggers clean release of all seats) |

### 6.2 Workspace & Region Management (`0x0100–0x01FF`)
| Opcode | Name | Dir | Payload Summary |
| :--- | :--- | :--- | :--- |
| `0x0101` | `ListWorkspaces` | C→D | *(empty)* |
| `0x0102` | `WorkspaceList` | D→C | `Vec<WorkspaceInfo>` (id, kind, capabilities, `Vec<Region>`) |
| `0x0103` | `CreateWorkspace` | C→D | `kind: u8` (`IsolatedVisual` \| `IsolatedSession`), `width: u32`, `height: u32`, `scale_fp16: u32`, `label: String` |
| `0x0104` | `WorkspaceCreated` | D→C | `WorkspaceInfo` + optional capture handle descriptor (PipeWire node ID / WGC target ID) |
| `0x0105` | `DestroyWorkspace` | C→D | `workspace_id: u32` |
| `0x0106` | `WorkspaceTopologyChanged` | D→C | `workspace_id: u32`, updated `Vec<Region>` (hot-plugged monitor or DPI change) |
| `0x0110` | `ListWindows` | C→D | `workspace_id: u32` |
| `0x0111` | `WindowList` | D→C | `Vec<WindowInfo>` (`window_id: u64`, `pid: u32`, `title`, `app_id`, `bounds`, `resolved_tier`, `policy_flags`) |
| `0x0112` | `InspectWindow` | C→D | `workspace_id: u32`, `window_id: u64`, `max_depth: u8` (`0` = default 4, clamped to max 24), `max_elements: u16` (`0` = default 64, clamped to max 512) |
| `0x0113` | `ElementTree` | D→C | `window_id: u64`, `Vec<UiElementInfo>` (`automation_id`, `name`, `control_type`, `bounds`, `patterns`, `depth`); max 512 elements |
| `0x0114` | `CaptureTarget` | C→D | `workspace_id: u32`, `window_id: u64` (`0` = target a region), `region_id: u32` (`0` = primary region), `max_width: u32` (`0` = default 1280); policy-gated by `PolicyGuard` |
| `0x0115` | `CaptureFrame` | D→C | `width: u32`, `height: u32`, `mime_type: String` (`image/png`), `data: Bytes` (encoded PNG, max 950,000 bytes) |

`InspectWindow` / `CaptureTarget` are rejected with `ERR_POLICY_BLOCKED` when the target window fails `PolicyGuard`; `CaptureFrame` stays within the `1 MiB` control-plane payload cap via the `950,000`-byte image limit (downscaled PNG fallback).

### 6.3 Seat, Target Binding & Overlay (`0x0200–0x02FF`)

`OverlayConfig` is shared by `CreateSeat.overlay` and `ConfigureOverlay.overlay`:

```text
OverlayConfig {
    visible:              bool,
    exclude_from_capture: bool,
    rgba_color:           u32,     // 0xRRGGBBAA
    cursor_style:         u8,
    badge_text:           String,
    theme_json:           String,  // preset name or JSON CursorTheme; max 8192 UTF-8 bytes
}
```

`theme_json` accepts a built-in preset name (`dart`, `classic-arrow`, `modern-arrow`, `dark-core`), an inline JSON `CursorTheme` object, or an empty string to inherit the daemon default. Values over `8192` bytes are rejected with `ERR_INVALID_PAYLOAD`; an unparseable non-empty theme falls back to the daemon default with a warning.

| Opcode | Name | Dir | Payload Summary |
| :--- | :--- | :--- | :--- |
| `0x0201` | `CreateSeat` | C→D | `workspace_id: u32`, `label: String`, `requested_caps: u64`, `flags: u32` (`ALLOW_SERIALIZED_FALLBACK`, etc.), `overlay: OverlayConfig` |
| `0x0202` | `SeatCreated` | D→C | `seat_id: u32`, `granted_caps: u64`, `default_tier: u8`, `keymap_format: u8`, `keymap_fd_or_bytes` |
| `0x0203` | `DestroySeat` | C→D | `seat_id: u32` |
| `0x0204` | `BindTarget` | C→D | `seat_id: u32`, `target_kind: u8` (`None`/`WindowId`/`Pid`/`CdpEndpoint`), `target_ref: Bytes`, `lease_mode: u8` |
| `0x0205` | `TargetBound` | D→C | `seat_id: u32`, `resolved_tier: u8`, `granted_caps: u64`, `lease_id: u32` |
| `0x0206` | `ConfigureOverlay` | C→D | `seat_id: u32`, `overlay: OverlayConfig` (`visible`, `exclude_from_capture`, `rgba_color`, `cursor_style`, `badge_text`, `theme_json`) |
| `0x0207` | `OpenShmRing` | C→D | `seat_id: u32`, `capacity_entries: u32` (`0` = default 256, clamped to max 4096, rounded up to power of two) |
| `0x0208` | `ShmRingReady` | D→C | `seat_id: u32`, `shm_descriptor: String` (`Local\mio-shm-<pid>-<seat_id>-<gen>` on Windows), `ring_bytes: u32`, `signal_handle: u64` |
| `0x020A` | `TransferLease` | C→D | `from_seat_id: u32`, `to_seat_id: u32`, `window_id: u64` (atomically transfers an exclusive window lease without an unleased gap; replies with `TargetBound`) |
| `0x020B` | `AcquireRegionLock` | C→D | `seat_id: u32`, `window_id: u64`, `rect: Rect` (reserves a non-overlapping sub-window rectangle; zero `width`/`height` releases the seat's lock) |
| `0x020C` | `RegionLockAck` | D→C | `seat_id: u32`, `window_id: u64`, `lock_id: u32` (`0` when released) |

### 6.4 Atomic Input Frames (`0x0300–0x03FF`)
Input mutations are batched inside a single `InputFrame` payload (or streamed as `FrameBegin` … `FrameCommit`) so the backend applies them atomically:

```text
InputFrame {
    seat_id:    u32,
    frame_seq:  u32,
    ops:        Vec<InputOp>, // Max 64 ops per frame
}
```

| `InputOp` Tag | Name | Fields | Semantics |
| :--- | :--- | :--- | :--- |
| `0x01` | `PointerMoveAbs` | `region_id: u32`, `x: f32`, `y: f32` | Logical coordinates inside `region_id` (0..width, 0..height). |
| `0x02` | `PointerMoveRel` | `dx: f32`, `dy: f32` | Relative motion delta (logical px). |
| `0x03` | `PointerButton` | `button: u16` (`BTN_LEFT=1`, `RIGHT=2`, `MIDDLE=3`, `X1=4`, `X2=5`), `state: u8` (`0=Up, 1=Down`) | Press or release button at current seat pointer position. |
| `0x04` | `PointerScroll` | `dx: f32`, `dy: f32`, `unit: u8` (`0=Lines, 1=Pixels`) | Continuous or discrete scroll. |
| `0x05` | `TouchContact` | `contact_id: u16`, `phase: u8` (`Down`/`Move`/`Up`/`Cancel`), `region_id: u32`, `x: f32`, `y: f32`, `pressure: u16` | Direct multi-contact synthetic pointer injection. |
| `0x06` | `KeyEvent` | `usage: u32` (USB HID Usage Page `0x07` keycode), `state: u8` (`0=Up, 1=Down, 2=Repeat`), `modifiers: u16` | Physical keycode for shortcuts (`Ctrl+C`, `Alt+Tab`, arrows). OS backend maps USB HID usage → Win32 VK/scancode, Linux `evdev`/XKB, or macOS CGKeyCode. |
| `0x07` | `TextCommit` | `text: String` (UTF-8, max 4096 bytes), `mode: u8` (`0=Append/Type, 1=ReplaceValue`) | Layout-independent text input. Enables true simultaneous typing via UIA `ValuePattern`, `WM_CHAR`, Wayland virtual keyboard/text-input, AX, or CDP. |
| `0x08` | `SemanticAction` | `action: u8` (`Invoke=1`, `Focus=2`, `ScrollIntoView=3`, `Toggle=4`, `Select=5`), `element_locator: Bytes` | Direct accessibility / CDP element execution without coordinate guessing. |
| `0x09` | `OverlayAnnotate` | `kind: u8` (`Clear=0`, `HighlightRect=1`, `PulseClick=2`, `Label=3`), `x: f32`, `y: f32`, `w: f32`, `h: f32`, `ttl_ms: u32`, `text: String` | Non-interactive visual overlay cues for human supervision. |

| Opcode | Name | Dir | Payload Summary |
| :--- | :--- | :--- | :--- |
| `0x0301` | `SubmitFrame` | C→D | `InputFrame` |
| `0x0302` | `FrameAck` | D→C | `seat_id: u32`, `frame_seq: u32`, `applied_tier: u8`, `latency_us: u32`, `status: u16` |

### 6.5 Arbitration, Safety & Telemetry Events (`0x0400–0x04FF`)
| Opcode | Name | Dir | Payload Summary |
| :--- | :--- | :--- | :--- |
| `0x0401` | `HumanActivity` | D→C | `workspace_id: u32`, `kind: u8` (`Pointer`/`Keyboard`), `region_id: u32`, `x: f32`, `y: f32` (coordinates optional/privacy-configurable) |
| `0x0402` | `SeatYield` | D→C | `seat_id: u32`, `reason: u8` (`HumanPreempt`, `UserHotkey`, `LeaseRevoked`), `resume_after_ms: u32` |
| `0x0403` | `SeatResume` | D→C | `seat_id: u32` (daemon permits seat to resume after human idle threshold) |
| `0x0404` | `DeliveryTierChanged` | D→C | `seat_id: u32`, `window_id: u64`, `new_tier: u8`, `reason: u8` |
| `0x0405` | `PolicyBlocked` | D→C | `seat_id: u32`, `window_id: u64`, `policy_reason: u16` (`ProtectedProcess`, `ElevatedUIPI`, `FullscreenExclusive`, `SensitiveApp`, `UserDenylist`) |
| `0x0406` | `EmergencyStop` | D→C | Global kill-switch triggered by user (e.g., `Ctrl+Alt+Pause` or tray button); all seats halted immediately. |
| `0x0407` | `ResumeEmergencyStop` | C→D | *(empty payload)* Clears the daemon-wide emergency stop, clears `yielded`/blocked state for halted seats, restores overlays, and emits `SeatResume` per resumed seat. |

---

## 7. Standard Keycodes & Coordinate System

1. **Keycodes:** The wire protocol standardizes on **USB HID Usage Page `0x07` (Keyboard/Keypad)** codes (identical to W3C DOM `KeyboardEvent.code` / WebHID mappings). Each OS backend translates once at the edge:
   * Windows: HID Usage → Scan Code (Set 1) + Virtual-Key (`VK_*`).
   * Linux: HID Usage → `evdev` `KEY_*` / `xkbcommon` keycode.
   * macOS: HID Usage → Carbon/CoreGraphics virtual keycode.
2. **Coordinates:** All pointer coordinates are **logical pixels (`f32`) relative to a `region_id`**, decoupled from OS DPI scaling and multi-monitor negative offsets. The daemon converts `(region_id, x, y)` into native physical or normalized coordinates (`0..65535` for Win32 absolute, compositor surface coordinates for Wayland).
3. **Clamping & Bounds Safety:** Out-of-bounds coordinates are clamped to the target region unless relative motion is explicitly requested; NaN/Inf values are rejected with `ERR_INVALID_PAYLOAD`.

---

## 8. Error Codes (`u16`)

| Code | Name | Meaning |
| :--- | :--- | :--- |
| `0` | `OK` | Success |
| `1` | `ERR_VERSION_MISMATCH` | Unsupported protocol major version |
| `2` | `ERR_UNAUTHORIZED` | Missing/invalid local auth token or OS permission denied |
| `3` | `ERR_INVALID_PAYLOAD` | Malformed binary frame, NaN coords, or oversized message |
| `4` | `ERR_UNKNOWN_HANDLE` | Invalid `workspace_id`, `seat_id`, or `region_id` |
| `5` | `ERR_CAPABILITY_UNSUPPORTED` | Requested capability unavailable on current OS/backend |
| `6` | `ERR_POLICY_BLOCKED` | Target rejected by Anti-Cheat / Security Policy Guard |
| `7` | `ERR_SEAT_YIELDED` | Frame rejected because seat is yielded to human user |
| `8` | `ERR_LEASE_CONTESTED` | Another seat holds an exclusive lease on the target window |
| `9` | `ERR_RATE_LIMITED` | Seat exceeded configured input rate quota |
| `10` | `ERR_BACKEND_FAULT` | OS API returned an unexpected transient failure |
