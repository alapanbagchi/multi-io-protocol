# MIO Fuzz Harnesses

`cargo-fuzz` targets for the untrusted IPC, JSON theme, and input validation
boundaries (see `docs/architecture.md` Section 6.1 and
`docs/adr/0001-rust-core-with-c-abi.md`).

Targets:
- `decode_envelope`: `decode_envelope` + `MessageHeader::decode`, verify re-encode/roundtrip.
- `theme_json`: `CursorTheme::parse_spec` + `from_json`, verify `validate()` and `to_json()`.
- `input_frame`: `decode_message(OP_SUBMIT_FRAME, ..)`, verify finite floats and op limits.

## Setup and run (nightly Rust)

```bash
rustup toolchain install nightly
cargo install cargo-fuzz

cargo +nightly fuzz run decode_envelope
cargo +nightly fuzz run theme_json
cargo +nightly fuzz run input_frame
```

Add `-- -max_total_time=60` to timebox a run. Corpora live in
`fuzz/corpus/<target>/` and crash artifacts in `fuzz/artifacts/<target>/`.
