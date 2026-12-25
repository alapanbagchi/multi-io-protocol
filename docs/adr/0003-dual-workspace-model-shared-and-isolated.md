# ADR-0003: Unified Dual-Workspace Model (Shared & Isolated)

* **Status:** Accepted - `SharedDesktop` Implemented (Windows v0.1); `IsolatedVisual` and `IsolatedSession` Deferred (Future Scope)
* **Date:** 2026-12-11
* **Updated:** 2026-12-25
* **Scope:** Wire contract in `mio-proto` and `mio-core` (implemented); Windows `SharedDesktop` (implemented and tested); isolated workspaces and non-Windows backends (future scope).

## Context

Multiprocessing AI agents need two execution modes under one consistent API:
1. **Shared Desktop:** Multiple agents operate on live user windows in parallel without stealing foreground focus or disrupting the human's workflow.
2. **Isolated Workspaces:** Agents run in off-screen displays or separate OS sessions when tasks need horizontal scale or exclusive foreground focus.

On Windows, engineers often assume that Win32 `CreateDesktopW` lets an application send silent `SendInput` events to a hidden desktop [[1]](#references)[[2]](#references).
Microsoft's Win32 documentation proves that this assumption is false [[1]](#references)[[3]](#references):

> "This active desktop, also known as the input desktop, is the one that is currently visible to the user and that receives user input. Applications can use the `OpenInputDesktop` function to get a handle to the input desktop. Applications that have the required access can use the `SwitchDesktop` function to specify a different input desktop." - Microsoft Learn (*Desktops*) [[1]](#references)

> "Makes the specified desktop visible and activates it. This enables the desktop to receive input from the user." - Microsoft Learn (`SwitchDesktop`) [[3]](#references)

Because `SendInput` targets only the active input desktop, hidden Win32 desktops cannot run silent parallel `SendInput` streams without visibly switching the user's screen [[1]](#references)[[3]](#references)[[4]](#references).

## Decision

Model shared and isolated environments as one **`Workspace`** type (`WorkspaceKind`) in `mio-proto`.
Agent clients then use identical `Region`, `Seat`, `InputFrame`, and `DeliveryTier` messages across all modes:

1. **`WorkspaceKind::SharedDesktop` (`workspace_id = 1`) - Implemented on Windows v0.1:**
   * Always exists and exposes the live monitor layout as `Region` records.
   * Uses Per-Monitor-V2 DPI awareness (`DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`) and refreshes monitor bounds on `WM_DISPLAYCHANGE`, emitting `WorkspaceTopologyChanged`.
   * Runs background agent input through non-disruptive tiers (CDP, UIA, targeted Win32 messages, synthetic pointers) with passive human-activity yield.
2. **`WorkspaceKind::IsolatedVisual` (Off-Screen Virtual Display, Same Session) - Future Scope:**
   * **Windows:** Pair an external WHQL-signed Indirect Display Driver (`IddCx`) UMDF driver [[5]](#references) with focus-free input tiers. This creates off-screen virtual monitors in user mode without kernel instability.
   * **macOS:** Do not use undocumented private CoreGraphics APIs (`CGVirtualDisplay`). Require a public `DriverKit` display extension [[13]](#references) or route to `IsolatedSession`.
3. **`WorkspaceKind::IsolatedSession` (Independent Focus & Display Session) - Future Scope:**
   * **Windows:** Integrate with Windows 11 Agent Workspace [[6]](#references)[[7]](#references) or an isolated Windows session running a child `mio-daemon` worker. Each session then owns an independent active input desktop.
   * **Linux:** Spawn lightweight headless Wayland compositors with `wlroots` [[8]](#references) and capture frames through `wlr-screencopy-unstable-v1` [[9]](#references) or PipeWire [[10]](#references).
   * **macOS:** Use Apple's public `Virtualization` framework [[11]](#references) and `ScreenCaptureKit` [[12]](#references).
4. **Truthful v0.1 Behavior:** Windows v0.1 returns `ErrorCode::Unsupported` for isolated workspace creation until those drivers and OS integrations land. It never emulates isolation with broken hidden desktops.

## Alternatives Considered

* **Shared Desktop Only:** Blocks future scaling for legacy fullscreen or focus-locked apps that refuse background delivery.
* **VM-Only Isolation:** Adds heavy RAM, boot, and pixel-streaming overhead, and blocks agents from working directly inside the user's authenticated live apps.
* **Hidden Win32 Desktops (`CreateDesktopW`):** Rejected because `SendInput` reaches only the active visible input desktop [[1]](#references)[[3]](#references)[[4]](#references).

## Consequences

### Positive

* Agent clients write one wire and MCP integration that works on `SharedDesktop` today and scales to isolated workspaces later without protocol breakage.
* Per-Monitor-V2 DPI and `WM_DISPLAYCHANGE` keep `Region` coordinates exact across scaled multi-monitor setups on Windows.
* `IddCx` keeps future Windows virtual displays in user mode (UMDF), preserving system stability [[5]](#references).

### Negative

* Windows v0.1 supports only `SharedDesktop` (`workspace_id = 1`); isolated workspace creation returns `Unsupported`.
* External WHQL signing is required to ship an `IddCx` virtual monitor driver on Windows.

### Mitigations

* Keep workspace management behind the OS-agnostic `PlatformBackend` trait in `mio-core` so future Windows, Linux, and macOS workspace providers plug in cleanly.
* Document `SharedDesktop` vs future isolated scope explicitly in [`README.md`](../../README.md).

## References

1. Microsoft Learn, *"Desktops (Window Stations and Desktops)"* - https://learn.microsoft.com/en-us/windows/win32/winstation/desktops
2. Microsoft Learn, *`CreateDesktopW` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createdesktopw
3. Microsoft Learn, *`SwitchDesktop` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-switchdesktop
4. Microsoft Learn, *`SendInput` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
5. Microsoft Learn, *"Indirect Display Driver Model Overview (`IddCx`)"* - https://learn.microsoft.com/en-us/windows-hardware/drivers/display/indirect-display-driver-model-overview
6. Microsoft Support, *"Experimental agentic features (Windows 11 Agent Workspace)"* - https://support.microsoft.com/en-us/windows/ai/ai-features/experimental-agentic-features
7. Microsoft Developer, *"Agentic Windows Platform"* - https://developer.microsoft.com/en-us/windows/agentic
8. Freedesktop / `wlroots` - Modular Wayland compositor library (future Linux scope) - https://gitlab.freedesktop.org/wlroots/wlroots
9. Wayland Explorer, *`wlr-screencopy-unstable-v1` protocol* (future Linux scope) - https://wayland.app/protocols/wlr-screencopy-unstable-v1
10. PipeWire - Linux multimedia and screen-capture graph (future Linux scope) - https://pipewire.org/
11. Apple Developer Documentation, *`Virtualization` Framework* (future macOS scope) - https://developer.apple.com/documentation/virtualization
12. Apple Developer Documentation, *`ScreenCaptureKit` Framework* (future macOS scope) - https://developer.apple.com/documentation/screencapturekit
13. Apple Developer Documentation, *`DriverKit` Framework* (future macOS scope) - https://developer.apple.com/documentation/driverkit
