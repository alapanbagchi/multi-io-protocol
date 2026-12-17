# MIO Python SDK

A clean, lightweight, zero-dependency Python 3.10+ `ctypes` wrapper around the
MIO C ABI (`include/mio.h` and `mio_client_cabi.dll`).

## Requirements

- Python 3.10+
- A built `mio_client_cabi.dll` (e.g. `target/debug/mio_client_cabi.dll` or
  `target/release/mio_client_cabi.dll`) and a running `mio-daemon`.

The loader checks, in order: an explicit `dll_path`, `MIO_DLL_PATH`,
`./target/release/mio_client_cabi.dll`, `./target/debug/mio_client_cabi.dll`,
then the OS loader / `PATH`. No third-party packages are required.

## Quick Start

```python
from mio import MioClient

with MioClient(auth_token="optional-secret") as mio:
    print("daemon time ns:", mio.ping())
    print("workspaces:", mio.list_workspaces())
    print("windows:", mio.list_windows(workspace_id=1))

    with mio.create_seat(label="agent-1", color=0x3B82F6FF, badge="A1") as seat:
        seat.bind_window(0x1234, lease="exclusive")
        seat.move_abs(320, 240)
        seat.click()
        seat.type_text("hello from Python")
        seat.semantic_action("invoke", locator="automation-id=submit")
        tree = mio.inspect_window(0x1234, max_depth=4, max_elements=64)
        width, height, png = mio.capture_window(0x1234)
        print(tree, width, height, len(png))
        print(mio.poll_event(timeout_ms=0))
```

`MioClient(endpoint=..., client_name=..., requested_caps=..., heartbeat_ms=...,
dll_path=..., auth_token=None)` supports an optional local bearer token
(`None`/empty sends no token bytes). Client methods include:

- `ping(nonce=1)`, `close()`, `poll_event(timeout_ms=0)`
- `list_workspaces()`, `list_windows(workspace_id=1)`
- `inspect_window(window_id, workspace_id=1, max_depth=4, max_elements=64)`
- `capture_window(window_id, workspace_id=1, max_width=1280)`
- `capture_region(region_id=1, workspace_id=1, max_width=1280)`
- `resume_emergency_stop()`, `create_seat(...)`

`capture_window` / `capture_region` return `(width, height, png_bytes)` and
free the native allocation automatically.

`Seat` works as a context manager and destroys the seat on exit. Every method is
also available directly:

- `configure_overlay(visible=True, exclude_from_capture=True, color=..., cursor_style=0, badge=..., theme=...)`
- `move_abs(x, y, region_id=1)`, `move_rel(dx, dy)`
- `click(button=1)` (atomic press + release), `button(button, down)`
- `scroll(dx, dy, pixels=False)`, `key(hid_usage, down=True, modifiers=0)`
- `type_text(text, replace=False)`, `semantic_action(action, locator="")`
- `bind_window(window_id, lease="exclusive")`, `bind_cdp(ws_url)`, `unbind()`
- `submit_ops(ops)`, `destroy()`

Errors raise `MioError` (a `RuntimeError`) with the raw C ABI status on
`.status` and its symbolic name on `.status_name`.

## Themes

Pass a preset name (`"figma-dart"`, `"classic-os"`, `"fluent-win11"`,
`"dark-core"`) or a Python `dict`. Dicts are compacted with `json.dumps` and
forwarded as the daemon's per-seat JSON cursor theme:

```python
custom_theme = {
    "name": "agent-neon",
    "points": [[0.0, 0.0], [16.0, 6.0], [9.0, 9.0], [6.0, 16.0]],
    "fill": "accent",
    "outline_rgba": 0x38BDF8FF,
}
```

## Multi-Agent Example (with Custom JSON Cursor Theme)

```python
from mio import MioClient

neon = {"name": "neon", "points": [[0, 0], [16, 6], [9, 9], [6, 16]],
        "fill": "accent", "outline_rgba": 0x38BDF8FF}
with MioClient() as mio:
    with mio.create_seat(label="agent-a", color=0x3B82F6FF, badge="A") as a, \
         mio.create_seat(label="agent-b", color=0xF97316FF, badge="B", theme=neon) as b:
        a.move_abs(320, 240); a.click(); a.type_text("hello from A")
        b.configure_overlay(color=0xF97316FF, badge="B2", theme=neon)
        b.move_rel(40, 0); b.scroll(0, -2); b.key(0x04, down=True, modifiers=0x02)
        b.key(0x04, down=False, modifiers=0x02)
        event = mio.poll_event(0)
        print(event["kind_name"] if event else "no events")
```

## C ABI Mapping

`sdk/python/mio_ffi.py` mirrors `include/mio.h` field-for-field, including
`MioStatus` constants, input op kinds (including `SEMANTIC_ACTION`), event
kinds, target/lease/semantic-action constants, struct layouts (including
`MioCaptureFrame`), and every exported function. `sdk/python/mio.py` provides
the high-level `MioClient`; `sdk/python/mio_seat.py` provides `Seat`.

The C ABI exposes session/seat operations plus `mio_bind_target`,
`mio_list_workspaces_json`, `mio_list_windows_json`, `mio_inspect_window_json`,
`mio_capture_target`, `mio_resume_emergency_stop`, and the heap-release helpers
`mio_free_string` / `mio_free_bytes`.

Run the test suite from the repository root:

```bash
python -m unittest discover -s sdk/python
```
