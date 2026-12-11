# ADR-0005: Human-First Arbitration & Capture-Excluded Overlays

* **Status:** Accepted
* **Date:** 2026-12-11

## Context

When autonomous desktop agents share a live screen with a human (as in OpenAI Skydive and Cua) [[12]](#references)[[13]](#references), three failure modes arise unless handled directly at the daemon layer:
1. **Input Contention & Hook-Induced Lag:** Using synchronous global low-level Windows hooks (`WH_MOUSE_LL` / `WH_KEYBOARD_LL` via `SetWindowsHookExW`) puts the daemon in the OS's critical physical input path. Microsoft documents that low-level hook procedures must return within `LowLevelHooksTimeout` (capped at 1000 ms on Windows 10 1709+), or Windows silently removes the hook without notifying the application [[3]](#references)[[4]](#references).
2. **Stuck Keys & Orphaned State:** If an agent crashes, disconnects, or yields mid-drag or while holding a modifier key, leaving virtual buttons or keys depressed breaks both the human's desktop and sibling agents.
3. **Vision Self-Observation Loops:** Multimodal vision agents continuously capture desktop frames. Rendering visible colored agent cursors and bounding-box highlights directly into captured frames causes vision models to misinterpret overlay graphics as UI controls.

## Decision

### 1. Passive, Non-Blocking Human-First Preemption
`mio-daemon` runs a dedicated **Human Input Watcher** thread using strictly passive, non-intercepting OS observation APIs:
* **Windows:** Raw Input (`RegisterRawInputDevices` with `RIDEV_INPUTSINK` on a dedicated message-only `HWND`) [[1]](#references)[[2]](#references). Because `WM_INPUT` is delivered asynchronously rather than synchronously blocking the OS input queue, human mouse/keyboard latency is unaffected and Windows cannot silently strip the listener via `LowLevelHooksTimeout` [[3]](#references).
* **Linux:** Passive physical seat (`seat0`) activity monitoring via compositor/`libinput` event streams [[8]](#references).
* **macOS:** Listen-only event tap via `CGEvent.tapCreate` with `kCGEventTapOptionListenOnly` [[10]](#references).

When physical human activity is detected on `SharedDesktop`, the watcher updates an atomic timestamp and triggers immediate `SeatYield` events for overlapping shared-desktop seats. `IsolatedVisual` / `IsolatedSession` workspaces are unaffected unless the global **Emergency Kill-Switch** (`Ctrl+Alt+Pause`) is triggered.

### 2. Mandatory Dead-Man Release Invariant
`mio-core` tracks every seat's live pressed `keycodes`, modifier mask, mouse button mask, and active synthetic touch contact IDs. On any `SeatYield`, `PolicyBlocked`, `EmergencyStop`, heartbeat timeout, or socket disconnect, the daemon synchronously dispatches matching `Up`/`Cancel` release events before releasing window leases or destroying the seat.

### 3. Per-Window Lease Arbitration
Seats may acquire `Exclusive` or `SharedReadOnly` leases on a target window handle so two concurrent agents cannot interleave keystrokes into the same window control unless explicitly coordinated.

### 4. GPU-Composited, Capture-Excluded Overlays
Visual agent cursors, badges, and Skydive-style highlight annotations are rendered on a dedicated topmost click-through overlay layer decoupled from input dispatch:
* **Windows:** Single borderless overlay window configured with `WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` [[6]](#references), hardware-composited via **DirectComposition** [[7]](#references), and hidden from DWM screen capture via **`SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`** (`0x00000011`, supported on Windows 10 Version 2004 and later) [[5]](#references).
* **Linux (Wayland):** Compositor-native per-seat cursors plus optional **`wlr-layer-shell-unstable-v1`** overlay surfaces [[9]](#references) excluded from screencopy when supported by the compositor.
* **macOS (Phase 2):** Floating borderless `NSWindow` with `ignoresMouseEvents = true` and `NSWindow.sharingType = .none` [[11]](#references). *Implementation caveat:* Apple notes that `NSWindow.sharingType` interaction with newer capture frameworks such as ScreenCaptureKit varies across macOS versions [[11]](#references); therefore, macOS capture exclusion must be integration-tested per OS release and paired with explicit ScreenCaptureKit window-exclusion filters (`SCContentFilter`) where available.

## Alternatives Considered

* **`WH_MOUSE_LL` / `WH_KEYBOARD_LL` for Human Detection:** Rejected because synchronous low-level hooks sit directly on the OS input path, degrade desktop responsiveness under load, risk silent unregistration under `LowLevelHooksTimeout` [[3]](#references)[[4]](#references), and draw heightened anti-cheat/EDR scrutiny.
* **Always-Visible Overlays in Capture Frames:** Rejected because multi-agent cursor badges contaminate vision-model frames; agents that explicitly want *their own* cursor visible in their observation loop can composite it locally from MIO telemetry coordinates.

## Consequences

* **Positive:** Zero added latency to physical human input; deterministic human takeover; zero stuck modifier/button state after agent crashes; clean desktop captures on Windows 10 2004+ via `WDA_EXCLUDEFROMCAPTURE` [[5]](#references).
* **Negative:** `WDA_EXCLUDEFROMCAPTURE` establishes Windows 10 Version 2004 (build 19041) as the minimum Windows target for capture-excluded overlays [[5]](#references), and applies at the window level rather than per-sprite.
* **Mitigation:** Require Windows 10 2004+ for `CAP_CAPTURE_EXCLUDE` (falling back gracefully with `CAP_CAPTURE_EXCLUDE = 0` on older builds), and expose cursor state telemetry so vision pipelines can selectively composite only their own cursor locally.

## References

1. Microsoft Learn, *`RegisterRawInputDevices` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerrawinputdevices
2. Microsoft Learn, *`RAWINPUTDEVICE` structure (`RIDEV_INPUTSINK`)* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawinputdevice
3. Microsoft Learn, *`LowLevelMouseProc` callback function (`LowLevelHooksTimeout`)* — https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc
4. Microsoft Learn, *`SetWindowsHookExW` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowshookexw
5. Microsoft Learn, *`SetWindowDisplayAffinity` function (`WDA_EXCLUDEFROMCAPTURE`)* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity
6. Microsoft Learn, *"Extended Window Styles"* — https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles
7. Microsoft Learn, *"DirectComposition"* — https://learn.microsoft.com/en-us/windows/win32/directcomp/directcomposition-portal
8. Freedesktop.org, *`libinput`* — https://www.freedesktop.org/wiki/Software/libinput/
9. Wayland Explorer, *`wlr-layer-shell-unstable-v1` protocol* — https://wayland.app/protocols/wlr-layer-shell-unstable-v1
10. Apple Developer Documentation, *`CGEvent.tapCreate`* — https://developer.apple.com/documentation/coregraphics/cgevent/tapcreate(tap:place:options:eventsOfInterest:callback:userInfo:)
11. Apple Developer Documentation, *`NSWindow.sharingType`* — https://developer.apple.com/documentation/appkit/nswindow/sharingtype
12. OpenAI Help Center, *"Using Skydive on Mac and Windows"* — https://help.openai.com/en/articles/20001745-using-skydive-on-mac-and-windows
13. `trycua/cua` — Open-source cross-platform Computer-Use infrastructure — https://github.com/trycua/cua
