# ADR-0004: Tiered Per-OS Input Delivery Backends

* **Status:** Accepted
* **Date:** 2026-12-11

## Context

Desktop operating systems expose fundamentally asymmetric input primitives:
* **Linux (Wayland):** Supports dynamic multi-seat isolation natively via `ext-transient-seat-v1` [[1]](#references), paired with `wlr-virtual-pointer-unstable-v1` [[2]](#references), `virtual-keyboard-unstable-v1` [[3]](#references), and Freedesktop **`libei`** (emulated input negotiated over XDG Desktop Portal `RemoteDesktop`) [[4]](#references)[[5]](#references). On legacy X11, **XInput 2 (XI2 / MPX)** supports multiple master pointer/keyboard pairs via `XIChangeHierarchy` (`XIAddMaster`) [[6]](#references)[[7]](#references), though orphaned master devices must be cleanly removed (`XIRemoveMaster`) on disconnect to avoid breaking input in desktop apps.
* **Windows:** Merges physical/virtual mouse and keyboard hardware into one global cursor and one active foreground focus. However, Microsoft provides three distinct zero-invasion channels for concurrent or non-hijacking interaction:
  1. **UI Automation (`IUIAutomation`)** control patterns (`IInvokeProvider`, `IValueProvider`) for focus-free semantic invocation and text updates [[8]](#references)[[9]](#references)[[10]](#references)—with explicit COM/RPC transaction timeout control via `IUIAutomation2::put_TransactionTimeout` (defaulting to 20 seconds, which must be lowered on background workers to avoid stalls) [[11]](#references).
  2. **Synthetic Pointer Injection (`CreateSyntheticPointerDevice` on Windows 10 1809+ for `PT_TOUCH`/`PT_PEN`, and `CreateSyntheticPointerDevice2` on Windows 11 adding `PT_TOUCHPAD`)** via `InjectSyntheticPointerInput`, supporting simultaneous multi-contact pointer IDs without warping the mouse cursor [[12]](#references)[[13]](#references)[[14]](#references).
  3. **Targeted Win32 Window Messages (`PostMessageW`)** for background Win32 controls (subject to UIPI) [[15]](#references).
* **Chromium / Electron Apps (Cross-OS):** Modern desktop workflows rely heavily on browsers and Electron apps, which expose the **Chrome DevTools Protocol (CDP) `Input` domain** (`Input.dispatchMouseEvent`, `Input.dispatchKeyEvent`, `Input.insertText`) for true simultaneous, focus-independent interaction when an opt-in debugging endpoint is available [[17]](#references).
* **macOS:** Has no native multi-cursor window-server layer, but exposes **Accessibility (`AXUIElement`)** for cursor-free programmatic control [[18]](#references) and **`CGEvent.postToPid(_:)`** for PID-targeted event delivery [[19]](#references) (noting that non-native/Electron apps may reject untrusted background `CGEvent` clicks without focus, making CDP + AX critical).

Prior art such as `trycua/cua` demonstrates that combining Accessibility/UIA + synthetic pointers/PID posting + compositor-native seats yields far higher concurrency and reliability than single-API wrappers [[21]](#references).

## Decision

Implement a **Tiered Delivery Router** in each OS backend that selects the highest-concurrency, zero-invasion delivery mechanism supported by the target window and truthfully reports the active **`DeliveryTier`** over the MIO wire protocol:

| Tier | Constant | Primary OS Mechanisms | Concurrency Guarantee |
| :--- | :--- | :--- | :--- |
| **1** | `TIER_NATIVE_MULTI_SEAT` | Linux Wayland `ext-transient-seat-v1` + `libei` / `wlr-virtual-pointer` + `virtual-keyboard` [[1]](#references)–[[5]](#references); X11 XI2 MPX (`XIChangeHierarchy`) [[6]](#references)[[7]](#references); or any `IsolatedSession` | True simultaneous cursors & independent per-window keyboard focus |
| **2** | `TIER_SEMANTIC_DIRECT` | Cross-OS CDP `Input` domain (`mio-bridge-cdp`) [[17]](#references); Windows `IUIAutomation` (`IInvokeProvider`, `IValueProvider`, low `TransactionTimeout`) [[8]](#references)–[[11]](#references); macOS `AXUIElement` [[18]](#references); Linux `AT-SPI2` [[20]](#references) | True simultaneous typing & invocation without focus stealing or cursor warping |
| **3** | `TIER_SYNTHETIC_POINTER` | Windows `CreateSyntheticPointerDevice`/`2` + `InjectSyntheticPointerInput` (`PT_TOUCH`/`PT_PEN`) [[12]](#references)–[[14]](#references) + `PostMessageW` [[15]](#references); macOS public `CGEvent.postToPid(_:)` [[19]](#references) | Concurrent multi-contact clicks/drags without moving the user's physical cursor; background typing on compatible controls |
| **4** | `TIER_COOPERATIVE_SERIALIZED` | Opt-in only (`ALLOW_SERIALIZED_FALLBACK`): arbitrator-serialized `SendInput` [[16]](#references) / `CGEventPost`, immediately yielded on human activity | Serialized foreground fallback for legacy/canvas apps |
| **5** | `TIER_BLOCKED_BY_POLICY` | `PolicyGuard` block (see [ADR-0002](0002-anti-cheat-safe-zero-invasion-boundary.md)) | All input dropped; `PolicyBlocked` event emitted |

To make Tier 2 and Tier 3 seamless, the MIO wire protocol treats **`TextCommit` (UTF-8)** and **`SemanticAction`** as first-class `InputOp`s alongside raw `Pointer*`, `TouchContact`, and USB HID `KeyEvent` ops.

## Alternatives Considered

* **Global `SendInput` / `CGEventPost` Only:** Eliminates simultaneous multi-agent execution and causes perpetual focus/cursor hijacking.
* **Accessibility Only (UIA / AX / AT-SPI2):** Cannot drive custom-rendered canvases, drag-and-drop gestures, or applications with incomplete accessibility trees.

## Consequences

* **Positive:** Maximizes true concurrent input across all three OSes without violating [ADR-0002](0002-anti-cheat-safe-zero-invasion-boundary.md); agents never suffer silent degradation because `DeliveryTierChanged` reports exact runtime routing.
* **Negative:** Requires per-OS tier probing and caching (`WindowId -> DeliveryTier`), plus strict cleanup of X11 XI2 master devices (`XIRemoveMaster`) on seat teardown [[6]](#references).
* **Mitigation:** Run Windows UIA calls on dedicated COM MTA worker threads with explicit `IUIAutomation2::put_TransactionTimeout` caps [[11]](#references) so unresponsive apps cannot block the core arbitrator. Note also that even under Wayland/X11 multi-seat, many GUI toolkits assume a single active focus inside any *one* window, so per-window `Exclusive` leases (see [ADR-0005](0005-human-first-arbitration-and-overlay-isolation.md)) remain mandatory for safe concurrent editing.

## References

1. Wayland Explorer, *`ext-transient-seat-v1` protocol* — https://wayland.app/protocols/ext-transient-seat-v1
2. Wayland Explorer, *`wlr-virtual-pointer-unstable-v1` protocol* — https://wayland.app/protocols/wlr-virtual-pointer-unstable-v1
3. Wayland Explorer, *`virtual-keyboard-unstable-v1` protocol* — https://wayland.app/protocols/virtual-keyboard-unstable-v1
4. Freedesktop.org, *`libei` — Emulated Input library and protocol* — https://gitlab.freedesktop.org/libinput/libei
5. XDG Desktop Portal Specification, *`org.freedesktop.portal.RemoteDesktop`* — https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html
6. X.Org Foundation, *The X Input Extension Version 2.x Protocol Specification (`XI2proto.txt`)* — https://gitlab.freedesktop.org/xorg/proto/xorgproto/-/blob/master/specs/XI2proto.txt
7. ArchWiki, *"Multi-pointer X"* — https://wiki.archlinux.org/title/Multi-pointer_X
8. Microsoft Learn, *`IUIAutomation` interface* — https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nn-uiautomationclient-iuiautomation
9. Microsoft Learn, *`IInvokeProvider` interface* — https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-iinvokeprovider
10. Microsoft Learn, *`IValueProvider` interface* — https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-ivalueprovider
11. Microsoft Learn, *`IUIAutomation2::put_TransactionTimeout` method* — https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomation2-put_transactiontimeout
12. Microsoft Learn, *`CreateSyntheticPointerDevice` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice
13. Microsoft Learn, *`CreateSyntheticPointerDevice2` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice2
14. Microsoft Learn, *`InjectSyntheticPointerInput` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-injectsyntheticpointerinput
15. Microsoft Learn, *`PostMessageW` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew
16. Microsoft Learn, *`SendInput` function* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
17. Chrome DevTools Protocol, *`Input` Domain* — https://chromedevtools.github.io/devtools-protocol/tot/Input/
18. Apple Developer Documentation, *`AXUIElement`* — https://developer.apple.com/documentation/applicationservices/axuielement
19. Apple Developer Documentation, *`CGEvent.postToPid(_:)`* — https://developer.apple.com/documentation/coregraphics/cgevent/posttopid(_:)
20. GNOME / GTK Documentation, *AT-SPI2 (Assistive Technology Service Provider Interface)* — https://docs.gtk.org/atspi2/
21. `trycua/cua` — Open-source cross-platform Computer-Use infrastructure — https://github.com/trycua/cua
