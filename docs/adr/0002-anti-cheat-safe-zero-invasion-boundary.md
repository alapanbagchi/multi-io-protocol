# ADR-0002: Anti-Cheat-Safe Zero-Invasion Boundary

* **Status:** Accepted
* **Date:** 2026-12-11

## Context

Prior Windows multi-cursor and split-screen systems achieved true simultaneous multi-window keyboard and mouse focus using two invasive mechanisms:
1. **In-process DLL injection & API hooking:** Tools such as ProtoInput (used by Nucleus Co-Op) inject hook DLLs (`ProtoInputHooks32/64.dll`) into target processes to intercept `GetForegroundWindow`, `GetFocus`, `WndProc`, and Raw Input / DirectInput streams [[1]](#references)[[2]](#references).
2. **Kernel-mode input class filter drivers:** Packages such as Interception install upper/lower filter drivers in the Windows keyboard (`kbdclass`) and mouse (`mouclass`) device stacks [[3]](#references).

On modern desktops, both approaches collide directly with OS security enforcement and kernel anti-cheat systems:
* Windows **Kernel-Mode Code Signing** and **Virtualization-Based Protection of Code Integrity (HVCI / Memory Integrity)** block unsigned or non-compliant legacy kernel drivers from loading [[4]](#references)[[5]](#references).
* Even Microsoft's official **Virtual HID Framework (VHF)** (`vhf.sys`) creates virtual kernel HID sources [[6]](#references), which still require kernel driver signing/distribution and still funnel into Windows' single global mouse cursor and single foreground keyboard focus queue unless paired with targeted window routing.
* Standard Windows security boundaries—**User Interface Privilege Isolation (UIPI)**—explicitly block lower-integrity processes from injecting `SendInput` or window messages (`PostMessageW`) into higher-integrity (elevated) windows [[7]](#references)[[8]](#references), and **Protected Processes (PPL)** restrict external process handle access [[9]](#references).
* Foreign-process DLL injection and kernel input filter drivers exhibit the same technical footprint used by game cheats (aimbots, input macros, memory hooks) and endpoint malware, causing modern kernel anti-cheat systems and enterprise EDRs to flag or block execution.

## Decision

MIO enforces a **strict Zero-Invasion Boundary** across all platforms:
1. **No foreign-process DLL injection or API hooking** (`CreateRemoteThread`, injected `SetWindowsHookEx` DLLs, IAT/inline detours) is permitted anywhere in MIO.
2. **No custom kernel input filter drivers** are shipped or required. All input delivery and human-activity monitoring use documented, OS-sanctioned user-mode APIs or standard OS compositor/session protocols.
3. **Strict OS permission and privilege compliance:**
   * **Windows:** Respect UIPI integrity boundaries [[7]](#references)[[8]](#references) without attempting elevation bypasses.
   * **Linux:** Request input/screen permissions exclusively through standard compositor protocols or the XDG Desktop Portal (`org.freedesktop.portal.RemoteDesktop`) [[10]](#references).
   * **macOS:** Operate strictly within user-granted TCC Accessibility (`AXUIElement`) and Input Monitoring (`CGEventTapCreate`) permissions [[11]](#references)[[12]](#references); do not depend on undocumented private APIs by default.
4. **Mandatory `PolicyGuard` in `mio-core`:** Before binding any target or dispatching any frame, inspect the target process/window and return `TIER_BLOCKED_BY_POLICY` for:
   * Protected processes (queried via `GetProcessInformation` with `ProcessProtectionLevelInfo` on Windows) [[9]](#references)
   * Elevated processes above the daemon's integrity level (UIPI) [[7]](#references)
   * Fullscreen-exclusive surfaces and user/default denylisted apps (games, anti-cheat launchers, password managers, OS elevation/lock prompts)

## Alternatives Considered

* **Optional ProtoInput-style hooking module:** Rejected because shipping DLL-injection primitives alongside a workstation daemon increases AV/EDR false positives and creates anti-cheat risk for users running MIO on daily-driver machines.
* **Custom VHF kernel virtual mouse/keyboard driver:** Rejected because VHF alone does not bypass Windows' single-focus/single-cursor model while imposing kernel driver signing, HVCI compliance, and anti-cheat compatibility risk [[4]](#references)[[5]](#references)[[6]](#references).

## Consequences

* **Positive:** Clean user-mode distribution without kernel driver signing friction; HVCI-compatible; respects OS security boundaries (UIPI, Portal, TCC) and avoids the DLL-injection and kernel-filter vectors targeted by anti-cheats and EDRs.
* **Negative:** On Windows shared desktops, custom-rendered apps that neither expose UIA/CDP nor accept synthetic pointer/`PostMessage` events cannot receive simultaneous background input without foreground focus.
* **Mitigation:** Report exact per-window concurrency via `DeliveryTier` (see [ADR-0004](0004-tiered-delivery-backends-per-os.md)) and use `IsolatedSession` workspaces when arbitrary apps require true simultaneous hardware-level focus (see [ADR-0003](0003-dual-workspace-model-shared-and-isolated.md)). Note that no user-mode tool can guarantee third-party anti-cheat vendor policy in perpetuity; the `PolicyGuard` denylist provides defense-in-depth by refusing to interact with games/protected processes altogether.

## References

1. `Ilyaki/ProtoInput` — Windows multi-instance input hooking engine — https://github.com/Ilyaki/ProtoInput
2. `SplitScreen-Me/splitscreenme-nucleus` (Nucleus Co-Op) — https://github.com/SplitScreen-Me/splitscreenme-nucleus
3. `oblitum/Interception` — Windows kernel keyboard/mouse filter driver — https://github.com/oblitum/Interception
4. Microsoft Learn, *"Kernel-Mode Code Signing Requirements"* — https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-requirements--windows-vista-and-later-
5. Microsoft Learn, *"Enable virtualization-based protection of code integrity (HVCI)"* — https://learn.microsoft.com/en-us/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity
6. Microsoft Learn, *"Write a HID source driver by using Virtual HID Framework (VHF)"* — https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/virtual-hid-framework--vhf-
7. Microsoft Learn, *`SendInput` function (UIPI remarks)* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
8. Microsoft Learn, *`PostMessageW` function (UIPI remarks)* — https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew
9. Microsoft Learn, *`GetProcessInformation` function (`ProcessProtectionLevelInfo`)* — https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocessinformation
10. XDG Desktop Portal Specification, *`org.freedesktop.portal.RemoteDesktop`* — https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html
11. Apple Developer Documentation, *`AXUIElement`* — https://developer.apple.com/documentation/applicationservices/axuielement
12. Apple Developer Documentation, *`CGEvent.tapCreate`* — https://developer.apple.com/documentation/coregraphics/cgevent/tapcreate(tap:place:options:eventsOfInterest:callback:userInfo:)
