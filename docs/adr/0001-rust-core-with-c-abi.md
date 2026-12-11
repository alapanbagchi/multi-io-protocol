# ADR-0001: Rust Native Core with Exported C ABI

* **Status:** Accepted
* **Date:** 2026-12-11

## Context

MIO runs as a long-lived native background daemon handling concurrent binary IPC streams, optional lock-free shared-memory ring buffers, multi-threaded per-seat state machines, and heavy OS-level FFI (Win32 COM/UI Automation, DirectComposition, Wayland/X11 sockets, and later macOS CoreGraphics/Accessibility).

Empirical security data across large C/C++ systems codebases demonstrates that manual memory management scales poorly at security boundaries:
* Microsoft Security Response Center (MSRC) reported in 2019 that **~70% of all Microsoft security vulnerabilities** assigned a CVE over the preceding decade were memory safety issues—a rate that remained flat despite code reviews, static analysis, and runtime mitigations [[1]](#references).
* The Google Chromium project independently reported that **~70% of its severe security bugs** are memory safety problems (such as use-after-free and buffer overflows) [[2]](#references).
* CISA, alongside international cybersecurity partners, recommends adopting memory-safe languages (MSLs) for new system components and high-risk parser/IPC boundaries [[3]](#references).

At the same time, MIO requires native, deterministic, zero-GC latency for real-time multimodal agents and must be consumable from Python, TypeScript/Node, C/C++, Go, Swift, and Rust runtimes.

## Decision

1. Implement the protocol codec (`mio-proto`), core arbitration & safety engine (`mio-core`), daemon (`mio-daemon`), overlay renderer (`mio-overlay`), and OS backends (`mio-backend-*`) in **Rust**.
2. Enforce `#[forbid(unsafe_code)]` in `mio-proto` and `mio-core`, confining all `unsafe` FFI interactions to minimal, audited RAII wrappers inside the OS backend crates.
3. Leverage maintained native Rust OS projections rather than hand-rolled C bindings:
   * **Windows:** Microsoft's official `windows-rs` projection (Win32/WinRT/COM with RAII lifecycle management) [[4]](#references).
   * **Linux:** Pure-Rust `reis` (`libei` / `libeis` protocol implementation) [[5]](#references), `wayland-client` [[6]](#references), and `x11rb` [[7]](#references).
4. Expose a stable, flat **`extern "C"` ABI** via `mio-cabi` and auto-generate `include/mio.h` using `cbindgen` [[8]](#references) so any language can link against MIO natively.

## Alternatives Considered

* **C / C++:** Matches native performance and direct SDK header inclusion, but places bounds checking on binary IPC parsing, concurrent state-machine synchronization, and COM/CFRef lifetime management entirely on manual discipline—reintroducing the ~70% memory-safety vulnerability class documented by MSRC and Chromium [[1]](#references)[[2]](#references).
* **Garbage-Collected Runtimes (Go / C# / JVM):** Provide memory safety, but introduce stop-the-world/concurrent GC pauses on high-frequency input loops and heavier runtime footprints when embedded as a native shared library via a C ABI.

## Consequences

* **Positive:** Compile-time memory and data-race safety across the entire IPC codec and concurrency core; deterministic native latency without GC pauses; official Microsoft and Linux Wayland Rust crates [[4]](#references)[[5]](#references)[[6]](#references); zero-copy C ABI interoperability via `cbindgen` [[8]](#references).
* **Negative:** Explicit `unsafe` wrapper boilerplate is still required at the OS FFI edge, and Rust compile times are slower than C.
* **Mitigation:** Keep `unsafe` confined strictly to thin RAII handle wrappers inside `mio-backend-*` and fuzz-test both `mio-proto` and `mio-cabi`.

## References

1. Microsoft Security Response Center (MSRC), *"We Need a Safer Systems Programming Language"* (July 2019) — https://msrc.microsoft.com/blog/2019/07/we-need-a-safer-systems-programming-language/
2. The Chromium Projects, *"Memory Safety"* — https://www.chromium.org/Home/chromium-security/memory-safety/
3. CISA, *"The Case for Memory Safe Roadmaps"* — https://www.cisa.gov/resources-tools/resources/case-memory-safe-roadmaps
4. Microsoft, *`windows-rs`: Rust for Windows* — https://github.com/microsoft/windows-rs
5. `reis` — Pure-Rust `libei` / `libeis` implementation — https://github.com/ids1024/reis (docs: https://docs.rs/reis/latest/reis/)
6. `wayland-client` Rust crate documentation — https://docs.rs/wayland-client/latest/wayland_client/
7. `x11rb` Rust X11 protocol bindings — https://docs.rs/x11rb/latest/x11rb/
8. Mozilla, *`cbindgen`: Generate C/C++11 headers for Rust libraries exposing a public C API* — https://github.com/mozilla/cbindgen
