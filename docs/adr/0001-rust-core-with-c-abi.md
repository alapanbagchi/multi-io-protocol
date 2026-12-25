# ADR-0001: Rust Native Core with Exported C ABI

* **Status:** Accepted - Implemented (Windows v0.1)
* **Date:** 2026-12-11
* **Updated:** 2026-12-25
* **Scope:** Core workspace (tested on Windows 10/11); Linux and macOS crates are future scope.

## Context

MIO runs as a long-lived native daemon for concurrent AI agents.
The daemon parses binary IPC frames, reads lock-free shared-memory rings, manages parallel seat states, and calls OS APIs.
Memory safety bugs at parser and IPC boundaries cause severe vulnerabilities in C and C++ systems.

Microsoft Security Response Center (MSRC) studied Microsoft CVEs over a ten-year period [[1]](#references):

> "As was pointed out in our previous post, the root cause of approximately 70% of security vulnerabilities that Microsoft fixes and assigns a CVE (Common Vulnerabilities and Exposures) are due to memory safety issues." - MSRC [[1]](#references)

The Chromium security team reported the same failure rate in its browser codebase [[2]](#references):

> "The Chromium project finds that around 70% of our serious security bugs are memory safety problems. Our next major project is to prevent such bugs at source." - The Chromium Projects [[2]](#references)

CISA recommends memory-safe languages for new system components and parser boundaries [[3]](#references):

> "Memory safe programming languages (MSLs) can eliminate memory safety vulnerabilities. Therefore, transitioning to MSLs would likely greatly lessen the need to invest in activities aimed at reducing these vulnerabilities or minimizing their impact." - CISA [[3]](#references)

At the same time, agent loops need deterministic, sub-millisecond dispatch with zero garbage-collection pauses.
External runtimes in C, C++, TypeScript, Go, or Zig must also bind to MIO natively.

## Decision

1. Write the entire MIO workspace in **Rust** (10 crates in Windows v0.1).
2. Enforce `#![forbid(unsafe_code)]` in `mio-proto`, `mio-core`, `mio-bridge-cdp`, `mio-cli`, `mio-mcp`, and the non-Win32 modules of `mio-overlay`.
3. Keep `unsafe` blocks strictly inside small, audited FFI wrappers in `mio-backend-win`, `mio-overlay/src/win/`, `mio-daemon`, `mio-client`, and `mio-cabi`.
4. Keep source files small and readable (target `<= 235` lines per Rust source file).
5. Do not ship Python SDKs or garbage-collected runtimes inside this repository.
6. Use Microsoft's official `windows` crate (`windows-rs`, currently `0.58`) for Win32, COM, UI Automation, and DirectComposition bindings [[4]](#references):

> "The windows and windows-sys crates let you call any Windows API past, present, and future using code generated on the fly directly from the metadata describing the API and right into your Rust package where you can call them as if they were just another Rust module." - Microsoft (`windows-rs`) [[4]](#references)

7. Export a flat `extern "C"` ABI from `mio-cabi` (`mio_client_cabi.dll`) with a maintained header at [`include/mio.h`](../../include/mio.h).
8. Provide a native Rust stdio MCP server (`mio-mcp`) so AI agents can call MIO directly without extra language glue [[8]](#references).
9. Reserve pure-Rust Linux crates (`reis` [[5]](#references), `wayland-client` [[6]](#references), `x11rb` [[7]](#references)) for future Linux backend work.

## Alternatives Considered

* **C or C++:** Gives native speed, but relies on manual bounds checking and manual thread safety. That reintroduces the 70% memory-safety bug class reported by MSRC and Chromium [[1]](#references)[[2]](#references).
* **Go, C#, or JVM:** Gives memory safety, but adds garbage-collection pauses and a heavy runtime when embedded as a shared C library.
* **Bundled Python SDK:** Rejected to keep MIO a pure native systems stack with zero interpreter dependencies.

## Consequences

### Positive

* The Rust compiler prevents data races and memory corruption across the binary codec, broker, CDP client, CLI, and MCP server.
* Release benchmarks on Windows 11 achieve 18–87 µs Named Pipe ping RTT and 34.4 µs bound-window dispatch without GC jitter.
* Any language with C FFI can link against `mio_client_cabi.dll` through [`include/mio.h`](../../include/mio.h).
* LLM agents connect directly through `mio-mcp.exe` (27 native tools).

### Negative

* Win32 COM and handle wrappers still require explicit `unsafe` code inside `mio-backend-win` and `mio-overlay/src/win/`.
* Rust builds take longer than C builds.
* Maintainers must keep [`include/mio.h`](../../include/mio.h) synchronized with `crates/mio-cabi` during ABI changes.

### Mitigations

* Isolate every Win32 handle inside an RAII wrapper in `mio-backend-win` and `mio-overlay`.
* Guard every C ABI entry point with panic-catching FFI wrappers and null-pointer tests (`crates/mio-cabi/tests/cabi_tests.rs`).
* Maintain property tests (`proptest`) and fuzz targets (`fuzz/`) for `mio-proto`.

## References

1. Microsoft Security Response Center (MSRC), *"We Need a Safer Systems Programming Language"* (July 18, 2019) - https://msrc.microsoft.com/blog/2019/07/we-need-a-safer-systems-programming-language/
2. The Chromium Projects, *"Memory Safety"* - https://www.chromium.org/Home/chromium-security/memory-safety/
3. Cybersecurity and Infrastructure Security Agency (CISA), *"The Case for Memory Safe Roadmaps"* (December 2023) - https://www.cisa.gov/resources-tools/resources/case-memory-safe-roadmaps
4. Microsoft, *`windows-rs`: Rust for Windows* - https://github.com/microsoft/windows-rs
5. `reis` - Pure-Rust `libei` and `libeis` protocol crate (future Linux scope) - https://docs.rs/reis/latest/reis/
6. `wayland-client` - Rust Wayland client bindings (future Linux scope) - https://docs.rs/wayland-client/latest/wayland_client/
7. `x11rb` - Rust X11 protocol bindings (future Linux scope) - https://docs.rs/x11rb/latest/x11rb/
8. Model Context Protocol, *Specification (2024-11-05)* - https://spec.modelcontextprotocol.io/specification/2024-11-05/
