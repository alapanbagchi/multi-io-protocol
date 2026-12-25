# Readme First: How to Read the MIO ADRs

Read this guide before you read the Architecture Decision Records (ADRs) in this folder.
This guide explains how to read each Markdown file and how to use the references to understand why MIO works the way it does.

## 1. Why This Folder Exists

Code shows **what** MIO does today.
ADRs show **why** MIO uses this design and why the project rejected other designs.

MIO solves a hard OS problem.
AI agents run in parallel, but desktop operating systems assume one physical mouse and one keyboard focus.
Each ADR records one permanent design boundary that gives agents parallel I/O without disrupting a human's workflow.

## 2. How We Write These Files (ASD-STE100)

We write every ADR in **ASD-STE100** (Simplified Technical English, Issue 9) [[1]](#references).
ASD-STE100 removes ambiguity for human engineers, international contributors, and AI coding agents.

We apply six strict rules across all ADR prose:
* **Short sentences:** Procedural instructions contain 20 words or fewer. Descriptive sentences contain 25 words or fewer.
* **Active voice:** Every sentence names the actor and the action (for example, "The daemon checks the window" instead of "The window is checked").
* **No contractions:** Write "do not", "does not", and "cannot" instead of "don't", "doesn't", or "can't".
* **One word per meaning:** Use consistent terms across every file (for example, always "use", "stop", "send", "check", and "prevent").
* **Short noun phrases:** Avoid stacked noun clusters longer than three words.
* **Verbatim quotes stay untouched:** Direct quotes from external specifications appear in Markdown blockquotes (`> "..."`) with exact original wording.

## 3. How to Read an ADR File

Every ADR file uses a fixed six-part layout. Read each section in order:

1. **Header Metadata (`Status`, `Date`, `Updated`, `Scope`):**
   * Check `Scope` first.
   * **Implemented (Windows v0.1)** means the code exists, runs, and passes tests on Windows 10/11 today.
   * **Deferred (Future Scope)** means the wire protocol reserves the design, but the OS backend is not built yet.
2. **Context:**
   * Explains the OS constraint, hardware limit, or security risk that forced a decision.
   * Contains primary-source quotes that prove the constraint is real.
3. **Decision:**
   * States the exact rules that the codebase enforces.
   * Maps each rule to the actual Rust crate (`mio-proto`, `mio-core`, `mio-backend-win`, `mio-overlay`, `mio-mcp`, `mio-cabi`).
4. **Alternatives Considered:**
   * Lists designs we rejected and the exact technical reason we rejected each one.
   * Read this section before you propose a major refactor.
5. **Consequences (`Positive`, `Negative`, `Mitigations`):**
   * States the trade-offs honestly.
   * Shows how the current code reduces each trade-off.
6. **References:**
   * Lists the primary sources cited by inline numbers (`[[1]](#references)`).

## 4. Recommended Reading Order

Follow this path based on your goal:

* **New to MIO:** Read [ADR-0001](0001-rust-core-with-c-abi.md) → [ADR-0002](0002-anti-cheat-safe-zero-invasion-boundary.md) → [ADR-0004](0004-tiered-delivery-backends-per-os.md) → [ADR-0005](0005-human-first-arbitration-and-overlay-isolation.md) → [ADR-0003](0003-dual-workspace-model-shared-and-isolated.md).
* **Security or anti-cheat review:** Read [ADR-0002](0002-anti-cheat-safe-zero-invasion-boundary.md) and [ADR-0005](0005-human-first-arbitration-and-overlay-isolation.md) first.
* **Agent or MCP integration:** Read [ADR-0004](0004-tiered-delivery-backends-per-os.md) and [ADR-0005](0005-human-first-arbitration-and-overlay-isolation.md) first.
* **Building a Linux or macOS backend:** Read [ADR-0002](0002-anti-cheat-safe-zero-invasion-boundary.md), [ADR-0003](0003-dual-workspace-model-shared-and-isolated.md), [ADR-0004](0004-tiered-delivery-backends-per-os.md), and [ADR-0005](0005-human-first-arbitration-and-overlay-isolation.md).

## 5. How to Use the References for Deeper Context

Do not treat the `References` section as decoration.
Every inline citation (`[[N]](#references)`) links a MIO rule directly to an official OS manual, protocol specification, or empirical security study.

Follow these four steps when you want deeper context on any design choice:

1. **Locate the blockquote in `Context` or `Decision`.**
   * The quote extracts the exact sentence from the upstream manual that drives our code.
   * Example: In [ADR-0005](0005-human-first-arbitration-and-overlay-isolation.md), the `LowLevelMouseProc` quote proves that Windows silently removes slow global hooks. That single fact explains why MIO uses passive Raw Input (`RIDEV_INPUTSINK`) instead of `WH_MOUSE_LL`.
2. **Click the numbered reference link (`[[N]](#references)`) to jump to the source URL.**
   * Every URL points to a primary source (Microsoft Learn, Apple Developer Documentation, Freedesktop / Wayland, Chrome DevTools Protocol, CISA, MSRC, or Chromium).
   * We avoid secondary blogs and unverified wiki claims.
3. **Read the upstream "Remarks", "Parameters", and "Requirements" sections.**
   * OS vendors document version floors, permission flags, and threading limits inside those sections.
   * Example: Reading Microsoft Learn for `SetWindowDisplayAffinity` explains why `WDA_EXCLUDEFROMCAPTURE` needs Windows 10 Version 2004 or newer.
   * Example: Reading Microsoft Learn for `SwitchDesktop` explains why hidden Win32 desktops cannot receive silent `SendInput` calls.
4. **Recheck upstream docs before you change an architectural boundary.**
   * Operating systems evolve over time.
   * During our reference audit of [ADR-0005](0005-human-first-arbitration-and-overlay-isolation.md), Apple's official documentation revealed that `NSWindow.SharingType.none` is now a legacy unused constant. That check redirected our future macOS design to `ScreenCaptureKit` (`SCContentFilter`).

## 6. How to Add or Update an ADR

When you propose a new OS backend, wire change, or security change:

1. Copy the six-part layout from an existing ADR.
2. Mark clearly what you implemented and tested vs what remains future scope.
3. Back every OS limit or API rule with a primary source URL and a verbatim quote.
4. Check every non-quote sentence against the ASD-STE100 rules in Section 2.
5. Add the new entry to [`docs/adr/README.md`](README.md).

## References

1. Aerospace, Security and Defence Industries Association of Europe (ASD), *ASD-STE100 Simplified Technical English Specification* — https://www.asd-ste100.org/
