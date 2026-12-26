# ADR-0002: Anti-Cheat-Safe Zero-Invasion Boundary

* **Status:** Accepted - Implemented (Windows v0.1)
* **Date:** 2026-12-11
* **Updated:** 2026-12-26
* **Scope:** Windows 10/11 policy guard and IPC security (tested); Linux and macOS permission rules are future scope.

## Context

Earlier Windows multi-cursor tools used two invasive methods to control multiple windows at once:
1. **DLL injection and API hooking:** Tools such as ProtoInput inject DLLs into target processes to hook `WndProc`, `GetForegroundWindow`, and Raw Input [[1]](#references)[[2]](#references).
2. **Kernel input filter drivers:** Tools such as Interception install filter drivers in the Windows keyboard and mouse stacks [[3]](#references).

Modern Windows security systems and kernel anti-cheats (such as Riot Vanguard [[13]](#references)[[14]](#references), Easy Anti-Cheat [[15]](#references), and BattlEye [[16]](#references)) actively block or flag both methods, and Windows driver block rules restrict vulnerable or abusive kernel drivers [[17]](#references):
* **Kernel-Mode Code Signing** requires valid kernel signatures on 64-bit Windows [[4]](#references):

> "64-bit versions of Windows starting with Windows Vista The kernel-mode code signing policy requires that a kernel-mode driver be signed as..." - Microsoft Learn [[4]](#references)

* **Memory Integrity (HVCI)** enforces strict virtualization-based protection over kernel code [[5]](#references):

> "When this is enabled kernel mode memory protections are enforced and the Code Integrity validation path is protected by the Virtualization Based Security feature." - Microsoft Learn [[5]](#references)

* Microsoft's **Virtual HID Framework (VHF)** creates virtual HID sources from a KMDF kernel driver [[6]](#references). VHF still requires kernel driver signing and still feeds Windows' single global mouse cursor and foreground focus queue.
* **User Interface Privilege Isolation (UIPI)** blocks lower-integrity processes from sending input to elevated windows [[7]](#references)[[8]](#references):

> "This function is subject to UIPI. Applications are permitted to inject input only into applications that are at an equal or lesser integrity level." - Microsoft Learn (`SendInput`) [[7]](#references)

> "Starting with Windows Vista, message posting is subject to UIPI. The thread of a process can post messages only to message queues of threads in processes of lesser or equal integrity level." - Microsoft Learn (`PostMessageW`) [[8]](#references)

* **Protected Process Light (PPL)** protects system, anti-malware, and third-party protected processes from external access. `GetProcessInformation` exposes this state through `ProcessProtectionLevelInfo` [[9]](#references).

MIO must deliver fast, parallel I/O for AI agents on daily-driver machines without tripping anti-cheats, EDR tools, or OS security controls.

## Decision

Enforce a strict **Zero-Invasion Boundary** across every crate and every future OS backend:

1. **Do not inject code into foreign processes.** Never use `CreateRemoteThread`, injected `SetWindowsHookEx` DLLs, IAT patching, or `WndProc` detours.
2. **Do not ship or require custom kernel input filter drivers.** Run `mio-daemon` 100% in standard unprivileged user mode.
3. **Do not mutate the system clipboard.** Deliver text through direct semantic or targeted window channels so agent typing never overwrites user clipboard data.
4. **Respect OS privilege boundaries strictly:**
   * **Windows (implemented):** Obey UIPI integrity rules without elevation bypasses [[7]](#references)[[8]](#references). Lock the local Named Pipe with a current-user-SID DACL. Enforce loopback-only URLs (`127.0.0.1`, `localhost`, `[::1]`) in `mio-bridge-cdp`. Support optional bearer token auth and privacy-redacted rotating JSONL audit logs.
   * **Linux (future scope):** Negotiate input only through Wayland compositor protocols or `org.freedesktop.portal.RemoteDesktop` [[10]](#references).
   * **macOS (future scope):** Operate only within user-granted TCC Accessibility (`AXUIElement`) and Input Monitoring permissions [[11]](#references)[[12]](#references).
5. **Run a mandatory `PolicyGuard` before target binding and dispatch.** In `mio-backend-win` (`policy_probe.rs` and bounded PID/HWND `policy_cache.rs`), block targets and return `DeliveryTier::BlockedByPolicy` for:
   * Protected processes where `GetProcessInformation(ProcessProtectionLevelInfo)` reports any protection level other than `PROTECTION_LEVEL_NONE` [[9]](#references).
   * Elevated processes with a higher integrity level than `mio-daemon` [[7]](#references).
   * Fullscreen-exclusive surfaces (such as games) and denylisted or secure-desktop windows.

## Alternatives Considered

* **Optional hooking backend (ProtoInput style):** Rejected because DLL-injection code in a workstation daemon triggers anti-cheat bans and EDR alerts [[1]](#references).
* **Custom VHF kernel driver:** Rejected because VHF does not solve Windows single-focus contention while adding kernel signing, HVCI, and anti-cheat risk [[4]](#references)[[5]](#references)[[6]](#references).

## Consequences

### Positive

* `mio-daemon` installs and runs in unprivileged user mode with full Secure Boot and HVCI compatibility [[5]](#references).
* Cached PID and HWND security checks execute in microseconds on the hot path while blocking games, PPL processes, and elevated prompts.
* Local Named Pipes prevent cross-user hijacking through strict Windows SID DACLs.

### Negative

* Some custom-rendered Windows apps expose no UIA or CDP tree and reject background `PostMessageW` or synthetic pointers. Those apps cannot accept unfocused input on a shared desktop.
* No user-mode program can control future policy changes by third-party anti-cheat vendors.

### Mitigations

* Report exact per-window concurrency honestly via `DeliveryTier` (see [ADR-0004](0004-tiered-delivery-backends-per-os.md)).
* Block fullscreen-exclusive and protected processes by default in `PolicyGuard` so MIO never touches active games.
* Use isolated session workspaces (future scope; see [ADR-0003](0003-dual-workspace-model-shared-and-isolated.md)) when legacy apps require exclusive foreground focus.

## References

1. `Ilyaki/ProtoInput` - Windows multi-instance input hooking engine - https://github.com/Ilyaki/ProtoInput
2. `SplitScreen-Me/splitscreenme-nucleus` (Nucleus Co-Op) - https://github.com/SplitScreen-Me/splitscreenme-nucleus
3. `oblitum/Interception` - Windows kernel keyboard/mouse filter driver - https://github.com/oblitum/Interception
4. Microsoft Learn, *"Kernel-Mode Code Signing Policy"* - https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-
5. Microsoft Learn, *"Enable virtualization-based protection of code integrity (HVCI)"* - https://learn.microsoft.com/en-us/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity
6. Microsoft Learn, *"Write a HID source driver by using Virtual HID Framework (VHF)"* - https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/virtual-hid-framework--vhf-
7. Microsoft Learn, *`SendInput` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
8. Microsoft Learn, *`PostMessageW` function (`winuser.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew
9. Microsoft Learn, *`GetProcessInformation` function (`processthreadsapi.h`)* - https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocessinformation
10. XDG Desktop Portal Specification, *`org.freedesktop.portal.RemoteDesktop`* (future Linux scope) - https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html
11. Apple Developer Documentation, *`AXUIElement`* (future macOS scope) - https://developer.apple.com/documentation/applicationservices/axuielement
12. Apple Developer Documentation, *`CGEvent.tapCreate`* (future macOS scope) - https://developer.apple.com/documentation/coregraphics/cgevent/tapcreate(tap:place:options:eventsOfInterest:callback:userInfo:)
13. Riot Games Support, *"What is Vanguard?"* - https://support-valorant.riotgames.com/hc/en-us/articles/360046160933-What-is-Vanguard
14. Riot Games Support, *"Addressing Virtualization-based security (VBS) settings on Windows 10 (VAN9005)"* - https://support-valorant.riotgames.com/hc/en-us/articles/16941220890899-Addressing-Virtualization-based-security-VBS-settings-on-Windows-10-VAN9005-VALORANT
15. Epic Online Services, *"Easy Anti-Cheat Documentation"* - https://dev.epicgames.com/docs/game-services/anti-cheat
16. BattlEye, *"Support FAQ"* - https://www.battleye.com/support/faq/
17. Microsoft Learn, *"Microsoft recommended driver block rules"* - https://learn.microsoft.com/en-us/windows/security/application-security/application-control/app-control-for-business/design/microsoft-recommended-driver-block-rules
