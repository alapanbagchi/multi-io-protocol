# ADR-0003: Unified Dual-Workspace Model (Shared & Isolated)

* **Status:** Accepted
* **Date:** 2026-12-11

## Context

Computer-use agents require two distinct operating modes:
1. **Shared Visible Desktop:** Real-time human-in-the-loop collaboration where an agent operates alongside the user on live apps with a dedicated cursor/overlay and yields immediately when the human intervenes (as seen in OpenAI Skydive and Cua) [[1]](#references)[[2]](#references).
2. **Isolated Parallel Workspaces:** Horizontal concurrency where multiple agents execute tasks simultaneously without cluttering the user's physical display or contending over a single foreground window focus.

Furthermore, a widespread Windows misconception must be explicitly avoided in the architecture: while Win32 allows creating additional logical desktop objects via `CreateDesktopW` within a window station [[3]](#references)[[4]](#references), Windows delivers global hardware/synthesized input (`SendInput`) only to the **active** interactive desktop (requiring `SwitchDesktop` to become active) [[5]](#references)[[6]](#references). Therefore, hidden Win32 desktops cannot serve as a silent, concurrent `SendInput` target on Windows.

## Decision

Model both shared and isolated execution under a single first-class **`Workspace`** object in the MIO wire protocol, exposing identical `Region`, `Seat`, `InputFrame`, and `DeliveryTier` semantics across three workspace kinds:

1. **`WorkspaceKind::SharedDesktop` (`workspace_id = 1`):**
   * Always present; maps to the user's live physical monitor layout (`Region`s) with human-first preemption and optional capture-excluded cursor overlays.
2. **`WorkspaceKind::IsolatedVisual` (Off-Screen Virtual Display, Same Session):**
   * **Windows:** Pairs with a WHQL-signed **Indirect Display Driver (`IddCx`)** virtual monitor [[7]](#references) for visual decluttering, combined with zero-focus-theft background input tiers (UIA / CDP / Synthetic Pointer).
   * **macOS:** Deferred from the default public-API profile. While third-party macOS tools commonly use `CGVirtualDisplay`, it is an **undocumented private CoreGraphics API** outside the public SDK; under [ADR-0002](0002-anti-cheat-safe-zero-invasion-boundary.md), public virtual display support on macOS requires an Apple-sanctioned **DriverKit** extension [[15]](#references) or falls back to `IsolatedSession`.
3. **`WorkspaceKind::IsolatedSession` (True Independent Focus & Display Context):**
   * **Windows:** Integrates with Microsoft's native **Windows 11 Agent Workspace / Experimental Agentic Features** platform (isolated agent account & execution boundary) [[8]](#references)[[9]](#references) or an isolated Windows session/container hosting a bridged child `mio-daemon` worker—giving each workspace its own active interactive desktop.
   * **Linux:** Provisions lightweight **headless Wayland compositor instances** (using `wlroots` headless backend / virtual outputs) [[10]](#references) with zero-copy capture via `wlr-screencopy-unstable-v1` [[11]](#references) or PipeWire [[12]](#references). Each isolated workspace has independent focus and cursors at a fraction of VM overhead.
   * **macOS (Phase 2):** Uses Apple's public **`Virtualization.framework`** [[13]](#references) (paired with `ScreenCaptureKit` for host/window capture where applicable [[14]](#references)) to provide full independent focus and display isolation via documented Apple APIs.

## Alternatives Considered

* **Shared Desktop Only:** Prevents true simultaneous hardware-level focus across arbitrary non-UIA/non-CDP Windows applications.
* **Full VM-Only Isolation:** Breaks real-time collaborative workflows where an agent works directly inside the human's active desktop and authenticated apps [[1]](#references)[[2]](#references).
* **Win32 `CreateDesktopW` Hidden Desktops for `SendInput`:** Rejected because `SendInput` targets the active input desktop and cannot drive inactive hidden desktops without calling `SwitchDesktop` (which visibly switches the user's screen) [[4]](#references)[[5]](#references)[[6]](#references).

## Consequences

* **Positive:** Agent runtimes implement one MIO protocol client and scale transparently from 1 collaborative shared-desktop cursor to N parallel isolated workspaces.
* **Negative:** `mio-daemon` must implement workspace lifecycle orchestration and host↔session IPC bridging for `IsolatedSession` backends; macOS `IsolatedVisual` is gated on public DriverKit rather than private CoreGraphics APIs.
* **Mitigation:** Ship `SharedDesktop` first (Windows + Linux), followed by Linux headless Wayland `IsolatedSession` (minimal footprint), then Windows `IddCx` / Agent Workspace integration.

## References

1. OpenAI Help Center, *"Using Skydive on Mac and Windows"* — https://help.openai.com/en/articles/20001745-using-skydive-on-mac-and-windows
2. `trycua/cua` — Open-source cross-platform Computer-Use infrastructure — https://github.com/trycua/cua
3. Microsoft Learn, *"Desktops (Window Stations and Desktops)"* — https://learn.microsoft.com/en-us/windows/win32/winstation/desktops
4. Microsoft Learn, *`CreateDesktopW` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createdesktopw
5. Microsoft Learn, *`SwitchDesktop` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-switchdesktop
6. Microsoft Learn, *`SendInput` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
7. Microsoft Learn, *"Indirect Display Driver Model Overview (`IddCx`)"* — https://learn.microsoft.com/en-us/windows-hardware/drivers/display/indirect-display-driver-model-overview
8. Microsoft Support, *"Experimental agentic features (Windows 11 Agent Workspace)"* — https://support.microsoft.com/en-us/windows/ai/ai-features/experimental-agentic-features
9. Microsoft Developer, *"Agentic Windows Platform"* — https://developer.microsoft.com/en-us/windows/agentic
10. Freedesktop / `wlroots` — Modular Wayland compositor library (headless & virtual output backends) — https://gitlab.freedesktop.org/wlroots/wlroots
11. Wayland Explorer, *`wlr-screencopy-unstable-v1` protocol* — https://wayland.app/protocols/wlr-screencopy-unstable-v1
12. PipeWire — Linux multimedia and screen-capture graph — https://pipewire.org/
13. Apple Developer Documentation, *`Virtualization` Framework* — https://developer.apple.com/documentation/virtualization
14. Apple Developer Documentation, *`ScreenCaptureKit` Framework* — https://developer.apple.com/documentation/screencapturekit
15. Apple Developer Documentation, *`DriverKit` Framework* — https://developer.apple.com/documentation/driverkit
