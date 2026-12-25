# ADR-0005: Non-Disruptive Seat Arbitration, Swarm Leases & Capture-Excluded Overlays

* **Status:** Accepted — Implemented (Windows v0.1); Linux and macOS Backends Deferred (Future Scope)
* **Date:** 2026-12-11
* **Updated:** 2026-12-25
* **Scope:** Windows Raw Input watcher, swarm leases, region locks, and DirectComposition overlay (implemented and tested); Linux and macOS equivalents are future scope.

## Context

Parallel AI agents running on a live desktop must move fast without breaking the human's workflow. Three technical risks arise unless the daemon solves them directly:

1. **Hook-Induced Input Lag:** Global low-level Windows hooks (`WH_MOUSE_LL` / `WH_KEYBOARD_LL` via `SetWindowsHookExW`) sit synchronously on the physical input path [[3]](#references)[[4]](#references). Microsoft documents a severe failure mode when a hook slows down [[3]](#references):

> "If the hook procedure times out, the system passes the message to the next hook. However, on Windows 7 and later, the hook is silently removed without being called. There is no way for the application to know whether the hook is removed." — Microsoft Learn (`LowLevelMouseProc`) [[3]](#references)

2. **Multi-Agent Collisions and Stuck State:** Concurrent agents need conflict-free window ownership and sub-window coordination. If an agent crashes mid-drag or while holding `Ctrl`, stuck buttons or modifiers break both other agents and the user.
3. **Vision Feedback Loops:** Agents take screenshots continuously. If rendered agent cursors appear inside screenshots, vision models mistake overlay arrows and badges for clickable UI controls.

## Decision

### 1. Passive, Zero-Lag Human Activity Observation

Run a dedicated watcher thread using strictly passive, non-blocking OS APIs so human input never waits on `mio-daemon`:
* **Windows (implemented):** Register Raw Input (`RegisterRawInputDevices`) with `RIDEV_INPUTSINK` on a hidden message-only window [[1]](#references)[[2]](#references):

> "If set, this enables the caller to receive the input even when the caller is not in the foreground. Note that `hwndTarget` must be specified." — Microsoft Learn (`RAWINPUTDEVICE`) [[2]](#references)

* **Linux (future scope):** Observe physical seat activity passively through compositor or `libinput` streams [[8]](#references).
* **macOS (future scope):** Use a listen-only event tap (`CGEventTapOptions.listenOnly`) [[10]](#references):

> "Specifies that a new event tap is a passive listener." — Apple Developer Documentation (`CGEventTapOptions.listenOnly`) [[10]](#references)

When the watcher detects physical human input on `SharedDesktop`, the broker emits `SeatYield` for overlapping seats and resumes them after `--idle-threshold-ms`.
Pressing **`Ctrl+Alt+Pause`** triggers a global `EmergencyStop` across every seat until cleared via the tray menu, `mio-cli resume-stop`, or `mio_resume_emergency_stop`.

### 2. Mandatory Dead-Man Release

`mio-core` tracks every seat's pressed keys, modifier mask, mouse buttons, and active touch contacts.
On any `SeatYield`, `PolicyBlocked`, `EmergencyStop`, heartbeat expiry, or pipe disconnect, the daemon immediately emits matching release events before tearing down the seat.

### 3. Per-Window Leases and Swarm Coordination

* **Window leases (`Exclusive`, `SharedReadOnly`, `ExclusivePreempt`):** Prevent agents from interleaving conflicting clicks or text inside the same window.
* **Atomic lease transfer (`TransferLease`, opcode `0x020A`):** Hands an exclusive window lease from one agent seat to another with zero unleased gap.
* **Sub-window region locks (`AcquireRegionLock`, opcode `0x020B`):** Lets multiple agents reserve non-overlapping rectangular panes inside one shared window safely.

### 4. GPU-Composited, Capture-Excluded, Agent-Customizable Overlays

Render agent cursors, badges, click pulses, highlights, and 250 ms fading **teleport ghost trails** on a dedicated click-through overlay.
Keep this overlay thread separate from input dispatch:
* **Windows (implemented in `mio-overlay`):** Use one borderless topmost click-through window (`WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`) [[6]](#references) backed by Direct3D 11, Direct2D, and DirectComposition [[7]](#references):

> "Microsoft DirectComposition is a Windows component that enables high-performance bitmap composition with transforms, effects, and animations." — Microsoft Learn (*DirectComposition*) [[7]](#references)

  * Coalesce redraws through an atomic `WM_APP_REDRAW` latch and reuse one shared Direct2D brush per render loop.
  * Support 4 built-in presets (`dart`, `classic-arrow`, `modern-arrow`, `dark-core`) plus live per-seat custom JSON polygon themes cached as GPU `ID2D1PathGeometry`.
  * Hide agent overlays from screen capture by default with `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)` (`0x00000011`, Windows 10 Version 2004+) [[5]](#references):

> "The window is displayed only on a monitor. Everywhere else, the window does not appear at all. One use for this affinity is for windows that show video recording controls, so that the controls are not included in the capture." — Microsoft Learn (`SetWindowDisplayAffinity`) [[5]](#references)

* **Linux (future scope):** Use compositor-native per-seat cursors and `wlr-layer-shell-unstable-v1` surfaces excluded from screencopy [[9]](#references).
* **macOS (future scope):** Use a borderless click-through `NSWindow` and exclude the overlay explicitly through `ScreenCaptureKit` (`SCContentFilter(display:excludingWindows:)`) [[12]](#references):

> "Creates a filter that captures the contents of a display, excluding the specified windows." — Apple Developer Documentation (`SCContentFilter`) [[12]](#references)

  * Do **not** rely on `NSWindow.SharingType.none` for macOS capture exclusion; Apple documents it as obsolete [[11]](#references):

> "A legacy constant that macOS no longer uses." — Apple Developer Documentation (`NSWindow.SharingType.none`) [[11]](#references)

## Alternatives Considered

* **Low-level Windows hooks (`WH_MOUSE_LL` / `WH_KEYBOARD_LL`):** Rejected. They sit in the synchronous input path, risk silent removal under `LowLevelHooksTimeout` [[3]](#references), and trigger anti-cheat scrutiny.
* **Always-visible overlays in screen captures:** Rejected because agent cursor badges pollute vision-model screenshots. Agents can still opt in (`exclude_from_capture: false`) for human demos or recordings.
* **`NSWindow.SharingType.none` on macOS:** Rejected after verifying Apple's documentation marks it unused on modern macOS [[11]](#references).

## Consequences

### Positive

* Zero added latency to the human's physical mouse or keyboard.
* Multiple agents can coordinate cleanly across windows (`TransferLease`) and inside panes (`AcquireRegionLock`) without stuck keys after crashes.
* Vision models capture clean application frames on Windows 10 2004+ while humans still see crisp GPU agent cursors and teleport trails on screen [[5]](#references)[[7]](#references).

### Negative

* `WDA_EXCLUDEFROMCAPTURE` requires Windows 10 Version 2004 (build 19041) or newer and applies per overlay window rather than per cursor sprite [[5]](#references).
* Future macOS capture exclusion requires `ScreenCaptureKit` filter integration rather than a single window property [[12]](#references).

### Mitigations

* Detect affinity errors gracefully on older Windows builds and clear `CAP_CAPTURE_EXCLUDE` so clients know the exact state.
* Expose per-seat cursor telemetry over the protocol so vision pipelines can composite selected cursors locally when needed.

## References

1. Microsoft Learn, *`RegisterRawInputDevices` function (`winuser.h`)* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerrawinputdevices
2. Microsoft Learn, *`RAWINPUTDEVICE` structure (`RIDEV_INPUTSINK`)* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawinputdevice
3. Microsoft Learn, *`LowLevelMouseProc` callback function (`LowLevelHooksTimeout`)* — https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc
4. Microsoft Learn, *`SetWindowsHookExW` function (`winuser.h`)* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowshookexw
5. Microsoft Learn, *`SetWindowDisplayAffinity` function (`WDA_EXCLUDEFROMCAPTURE`)* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity
6. Microsoft Learn, *"Extended Window Styles"* — https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles
7. Microsoft Learn, *"DirectComposition"* — https://learn.microsoft.com/en-us/windows/win32/directcomp/directcomposition-portal
8. Freedesktop.org, *`libinput`* (future Linux scope) — https://www.freedesktop.org/wiki/Software/libinput/
9. Wayland Explorer, *`wlr-layer-shell-unstable-v1` protocol* (future Linux scope) — https://wayland.app/protocols/wlr-layer-shell-unstable-v1
10. Apple Developer Documentation, *`CGEventTapOptions.listenOnly`* (future macOS scope) — https://developer.apple.com/documentation/coregraphics/cgeventtapoptions/listenonly
11. Apple Developer Documentation, *`NSWindow.SharingType.none`* (future macOS scope) — https://developer.apple.com/documentation/appkit/nswindow/sharingtype/none
12. Apple Developer Documentation, *`SCContentFilter.init(display:excludingWindows:)`* (future macOS scope) — https://developer.apple.com/documentation/screencapturekit/sccontentfilter/init(display:excludingwindows:)
