# Architecture Decision Records (ADRs)

> **Start here:** Read [`Readme-First.md`](Readme-First.md) first. It explains the ASD-STE100 writing format, how to read status and scope tags, and how to use the primary-source references to understand every design boundary in MIO.

This directory stores the architectural decisions for **MIO**.
MIO is an agent-first multi-IO protocol and virtual seat runtime.
It runs parallel desktop agents without disrupting a human's workflow.

## Evidence and Style Standard

* **Primary sources only:** Every OS limit, API rule, and security statistic cites an official primary source with verbatim quotes.
* **Honest platform scope:** Every ADR states clearly what runs and passes tests on Windows 10/11 today. It marks Linux, macOS, and Windows isolated workspaces as future scope.
* **ASD-STE100:** All ADR prose follows Simplified Technical English rules (short active sentences, consistent terms, no contractions).

## ADR Index

| ID | Title | Status | Tested Platform |
| :--- | :--- | :--- | :--- |
| [Readme-First](Readme-First.md) | How to Read the MIO ADRs and Use References | Guide | All |
| [ADR-0001](0001-rust-core-with-c-abi.md) | Rust Native Core with Exported C ABI | Accepted - Implemented | Windows 10/11 |
| [ADR-0002](0002-anti-cheat-safe-zero-invasion-boundary.md) | Anti-Cheat-Safe Zero-Invasion Boundary | Accepted - Implemented | Windows 10/11 |
| [ADR-0003](0003-dual-workspace-model-shared-and-isolated.md) | Unified Dual-Workspace Model (Shared & Isolated) | Accepted - `SharedDesktop` Implemented; Isolated Deferred | Windows 10/11 (`SharedDesktop`) |
| [ADR-0004](0004-tiered-delivery-backends-per-os.md) | Tiered Per-OS Input Delivery Backends | Accepted - Windows Tiers 2–5 Implemented; Linux/macOS Deferred | Windows 10/11 |
| [ADR-0005](0005-human-first-arbitration-and-overlay-isolation.md) | Non-Disruptive Seat Arbitration, Swarm Leases & Capture-Excluded Overlays | Accepted - Implemented (Windows); Linux/macOS Deferred | Windows 10/11 |
