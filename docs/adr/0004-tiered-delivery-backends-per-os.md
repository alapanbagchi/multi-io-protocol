# ADR-0004: Tiered Per-OS Input Delivery Backends

* **Status:** Accepted - Windows Tiers 2–5 Implemented & Tested; Linux and macOS Backends Deferred (Future Scope)
* **Date:** 2026-12-11
* **Updated:** 2026-12-25
* **Scope:** Windows 10/11 delivery router (`mio-backend-win`, `mio-bridge-cdp`, `mio-mcp`) tested; Linux and macOS tiers are future scope.

## Context

Desktop operating systems expose different input primitives. No single API drives every window concurrently without stealing focus.

On **Windows**, hardware input feeds one global cursor and one foreground focus queue. However, Windows offers three official, non-invasive paths for parallel agent control:
1. **UI Automation (`IUIAutomation`)** provides semantic control patterns (`IInvokeProvider`, `IValueProvider`) and tree inspection [[7]](#references)[[8]](#references)[[9]](#references).
   * Its default transaction timeout is **20 seconds**, which can stall background threads if a target app hangs [[10]](#references):

> "The default transaction timeout value is 20 seconds." - Microsoft Learn (`IUIAutomation2::put_TransactionTimeout`) [[10]](#references)

   * Uncached property queries cross process boundaries on every field read. Microsoft recommends batched **`IUIAutomationCacheRequest`** calls to avoid this penalty [[11]](#references):

> "Retrieving properties and control patterns through UI Automation requires cross-process calls that can slow down performance. By caching values of proprieties and control patterns in a batch operation, you can enhance the performance of your application." - Microsoft Learn (*UI Automation Caching*) [[11]](#references)

2. **Synthetic Pointer Injection** (`CreateSyntheticPointerDevice` + `InjectSyntheticPointerInput`) injects `PT_TOUCH` or `PT_PEN` contacts without warping the user's physical mouse cursor [[12]](#references)[[13]](#references)[[14]](#references):

> "Configures the pointer injection device for the calling application, and initializes the maximum number of simultaneous pointers that the app can inject." - Microsoft Learn (`CreateSyntheticPointerDevice`) [[12]](#references)

3. **Targeted Win32 Messages (`PostMessageW`)** deliver mouse, drag, scroll, key, and UTF-8 text events to resolved child windows (such as `Chrome_RenderWidgetHostHWND` or `RichEditD2DPT`). This avoids focus stealing while obeying UIPI [[15]](#references).

For **Chromium and Electron apps**, the **Chrome DevTools Protocol (CDP) `Input` domain** (`Input.dispatchMouseEvent`, `Input.dispatchKeyEvent`, `Input.insertText`) drives pages concurrently and independently of window focus [[17]](#references).

For future **Linux** and **macOS** backends:
* Wayland supports dynamic per-client seats via `ext-transient-seat-v1` [[1]](#references) plus `wlr-virtual-pointer-unstable-v1` [[2]](#references), `virtual-keyboard-unstable-v1` [[3]](#references), and **`libei`** over XDG Desktop Portal `RemoteDesktop` [[4]](#references)[[5]](#references):

> "libei is a library for Emulated Input, primarily aimed at the Wayland stack." - Freedesktop (`libei`) [[4]](#references)

* Legacy X11 supports multi-pointer master pairs via XInput 2 (`XIChangeHierarchy` in `XI2proto.txt`) [[6]](#references).
* macOS exposes `AXUIElement` [[18]](#references) and `CGEvent.postToPid(_:)` [[19]](#references) for non-global targeting.

## Decision

Implement a **Tiered Delivery Router** in each OS backend. Select the highest-concurrency, zero-invasion mechanism for each target and report the active `DeliveryTier` truthfully on every bind and input ACK.

| Tier | Enum Variant | Active Windows v0.1 Mechanism | Future Linux / macOS Mechanism | Concurrency Guarantee |
| :--- | :--- | :--- | :--- | :--- |
| **1** | `NativeMultiSeat` | Reserved for future `IsolatedSession` | Wayland `ext-transient-seat-v1` + `libei` / `wlr-virtual-pointer` + `virtual-keyboard` [[1]](#references)–[[5]](#references); X11 XI2 MPX [[6]](#references) | Simultaneous cursors and independent keyboard focus |
| **2** | `SemanticDirect` | Loopback CDP (`mio-bridge-cdp`) [[17]](#references); cached UIA MTA worker (`IUIAutomationCacheRequest`, bounded `TransactionTimeout`, BFS depth 24 / 512 elements, empty-wrapper filter) [[7]](#references)–[[11]](#references) | macOS `AXUIElement` [[18]](#references); Linux `AT-SPI2` [[20]](#references); cross-OS CDP [[17]](#references) | Simultaneous semantic invocation, inspection, and text updates without focus stealing |
| **3** | `SyntheticPointer` | Occlusion-safe cached child resolution + targeted `PostMessageW` (mouse, drag, scroll, keys, `WM_CHAR` + full `VK_RETURN` sequence) [[15]](#references) + `CreateSyntheticPointerDevice` (`PT_TOUCH`/`PT_PEN`, `POINTER_FEEDBACK_NONE`) [[12]](#references)[[14]](#references) | macOS `CGEvent.postToPid(_:)` [[19]](#references) | Concurrent multi-window clicks, drags, and typing without moving the human cursor or stealing focus |
| **4** | `CooperativeSerialized` | Opt-in only (`SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK`): arbitrator-serialized `SendInput` [[16]](#references) | Opt-in serialized `CGEventPost` | Serialized foreground fallback for legacy surfaces |
| **5** | `BlockedByPolicy` | `PolicyGuard` block ([ADR-0002](0002-anti-cheat-safe-zero-invasion-boundary.md)) | `PolicyGuard` block | Input dropped; `PolicyBlocked` event emitted |

Pair the delivery tiers with two agent-first transport optimizations implemented in Windows v0.1:
1. **Event-driven lock-free SPSC `ShmRing`:** Uses `CreateFileMappingW` and a Win32 `WaitForMultipleObjects` wake thread for continuous high-frequency pointer streams (measured 33.8 µs arrival in release).
2. **Agent-native MCP macros (`mio-mcp`):** Provide instant coordinate teleports, atomic `mio_run_batch`, and fast structured UIA diffs (`verify_mode: "uia"`). Also provide Set-of-Mark (`mio_capture_annotated` / `mio_act_mark`), semantic locators (`mio_click_element`, `mio_fill_form`), and waiters (`mio_wait_for_ui`, `mio_wait_for_visual_change`). These tools reduce LLM round-trips.

## Alternatives Considered

* **Global `SendInput` / `CGEventPost` only:** Destroys parallelism and disrupts the human's cursor and keyboard focus.
* **Accessibility APIs only (UIA / AX / AT-SPI2):** Fails on canvas surfaces, drag gestures, and controls with incomplete accessibility trees.
* **Uncached UIA traversal:** Caused ~145 ms per Chrome inspection and concurrent worker contention. Replaced with `IUIAutomationCacheRequest`, cutting steady-state Chrome inspection to 32–36 ms.

## Consequences

### Positive

* Windows v0.1 runs multiple agents concurrently on separate unfocused Chrome and Win32 windows at 29–118 µs per click dispatch and 2.0 µs per bound character.
* Agents always know which tier handled each frame (`applied_tier` in `InputAck` and `DeliveryTierChanged` events).
* `IUIAutomationCacheRequest` and bounded `TransactionTimeout` keep UIA inspection fast and prevent hung apps from blocking the daemon [[10]](#references)[[11]](#references).

### Negative

* Each OS backend must probe and cache per-window capabilities and maintain child-control caches (`child_cache.rs`).
* Future X11 XI2 support must remove every virtual master device (`XIRemoveMaster`) on disconnect to avoid leaving orphaned input devices [[6]](#references).
* Chromium windows require `--remote-debugging-port` and `--force-renderer-accessibility` to keep their `RootWebArea` UIA tree live while unfocused.

### Mitigations

* Bound PID security caches (256 entries) and HWND/child caches (512 entries, 150–250 ms TTL) so stale window handles expire automatically.
* Require explicit opt-in (`SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK`) before touching Tier 4 foreground `SendInput`.

## References

1. Wayland Explorer, *`ext-transient-seat-v1` protocol* (future Linux scope) - https://wayland.app/protocols/ext-transient-seat-v1
2. Wayland Explorer, *`wlr-virtual-pointer-unstable-v1` protocol* (future Linux scope) - https://wayland.app/protocols/wlr-virtual-pointer-unstable-v1
3. Wayland Explorer, *`virtual-keyboard-unstable-v1` protocol* (future Linux scope) - https://wayland.app/protocols/virtual-keyboard-unstable-v1
4. Freedesktop.org, *`libei` - Emulated Input library and protocol* (future Linux scope) - https://gitlab.freedesktop.org/libinput/libei
5. XDG Desktop Portal Specification, *`org.freedesktop.portal.RemoteDesktop`* (future Linux scope) - https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html
6. X.Org Foundation, *The X Input Extension Version 2.x Protocol Specification (`XI2proto.txt`)* (future Linux scope) - https://gitlab.freedesktop.org/xorg/proto/xorgproto/-/blob/master/specs/XI2proto.txt
7. Microsoft Learn, *`IUIAutomation` interface* - https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nn-uiautomationclient-iuiautomation
8. Microsoft Learn, *`IInvokeProvider` interface* - https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-iinvokeprovider
9. Microsoft Learn, *`IValueProvider` interface* - https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-ivalueprovider
10. Microsoft Learn, *`IUIAutomation2::put_TransactionTimeout` method* - https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomation2-put_transactiontimeout
11. Microsoft Learn, *Caching in UI Automation Clients (`IUIAutomationCacheRequest`)* - https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-cachingclientoverview
12. Microsoft Learn, *`CreateSyntheticPointerDevice` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice
13. Microsoft Learn, *`CreateSyntheticPointerDevice2` function (`winuser.h`)* (future Windows 11 `PT_TOUCHPAD`) - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice2
14. Microsoft Learn, *`InjectSyntheticPointerInput` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-injectsyntheticpointerinput
15. Microsoft Learn, *`PostMessageW` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew
16. Microsoft Learn, *`SendInput` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
17. Chrome DevTools Protocol, *`Input` Domain* - https://chromedevtools.github.io/devtools-protocol/tot/Input/
18. Apple Developer Documentation, *`AXUIElement`* (future macOS scope) - https://developer.apple.com/documentation/applicationservices/axuielement
19. Apple Developer Documentation, *`CGEvent.postToPid(_:)`* (future macOS scope) - https://developer.apple.com/documentation/coregraphics/cgevent/posttopid(_:)
20. GNOME / GTK Documentation, *AT-SPI2* (future Linux scope) - https://docs.gtk.org/atspi2/
