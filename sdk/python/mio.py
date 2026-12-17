"""Ergonomic, zero-dependency Python 3 API for the MIO C ABI."""
from __future__ import annotations

import ctypes
import json
from collections.abc import Mapping
from ctypes import byref, c_uint32, c_uint64, c_void_p
from typing import Any

try:
    from .mio_common import *
    from .mio_seat import Seat
except ImportError:  # pragma: no cover - flat import when run from sdk/python
    from mio_common import *
    from mio_seat import Seat


class MioClient:
    """Connected MIO client session supporting one or more virtual seats."""

    def __init__(self, endpoint: str = DEFAULT_ENDPOINT, client_name: str = "mio-python",
                 requested_caps: int = 0x1FF, heartbeat_ms: int = 60_000,
                 dll_path: str | None = None, auth_token: str | bytes | None = None) -> None:
        self._lib = load_mio_library(dll_path)
        self.endpoint, self.client_name = endpoint, client_name
        self.requested_caps, self.auth_token = requested_caps, auth_token
        self._handle: int | None = None
        name_raw, endpoint_raw = _encode_str(client_name), _encode_str(endpoint)
        auth_raw = _encode_optional(auth_token)
        cfg = _struct(MioHelloConfig, client_name=name_raw, requested_caps=requested_caps,
                      heartbeat_ms=heartbeat_ms, auth_token=auth_raw)
        out = c_void_p()
        status = self._lib.mio_connect(endpoint_raw, byref(cfg), byref(out))
        check_status(status, "mio_connect")
        self._handle = out.value

    def _ensure_open(self) -> int:
        if self._handle is None:
            raise RuntimeError("MIO client is closed")
        return self._handle

    def __enter__(self) -> MioClient:
        return self

    def __exit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        self.close()

    def close(self) -> None:
        """Disconnect and release the native client handle (idempotent)."""
        if self._handle is not None:
            self._lib.mio_disconnect(self._handle)
            self._handle = None

    def ping(self, nonce: int = 1) -> int:
        """Send a heartbeat ping and return the daemon monotonic timestamp."""
        out_time = c_uint64()
        status = self._lib.mio_ping(self._ensure_open(), nonce, byref(out_time))
        check_status(status, "mio_ping")
        return out_time.value

    def _take_json(self, out: c_void_p, status: int, context: str) -> Any:
        check_status(status, context)
        ptr = out.value
        if not ptr:
            raise RuntimeError(f"{context}: DLL returned a NULL JSON pointer")
        try:
            raw = ctypes.string_at(ptr)
        finally:
            self._lib.mio_free_string(ptr)
        return json.loads(raw.decode("utf-8"))

    def list_workspaces(self) -> list[dict[str, Any]]:
        """List workspaces and their regions as dicts."""
        out = c_void_p()
        status = self._lib.mio_list_workspaces_json(self._ensure_open(), byref(out))
        return self._take_json(out, status, "mio_list_workspaces_json")["workspaces"]

    def list_windows(self, workspace_id: int = 1) -> list[dict[str, Any]]:
        """List windows visible in ``workspace_id``."""
        out = c_void_p()
        status = self._lib.mio_list_windows_json(
            self._ensure_open(), workspace_id, byref(out))
        return self._take_json(out, status, "mio_list_windows_json")["windows"]

    def inspect_window(self, window_id: int, workspace_id: int = 1,
                       max_depth: int = 4, max_elements: int = 64) -> dict[str, Any]:
        """Inspect a window's semantic accessibility tree."""
        out = c_void_p()
        status = self._lib.mio_inspect_window_json(
            self._ensure_open(), workspace_id, window_id,
            max_depth, max_elements, byref(out))
        return self._take_json(out, status, "mio_inspect_window_json")

    def _capture(self, workspace_id: int, window_id: int, region_id: int,
                 max_width: int) -> tuple[int, int, bytes]:
        frame = MioCaptureFrame()
        status = self._lib.mio_capture_target(
            self._ensure_open(), workspace_id, window_id,
            region_id, max_width, byref(frame))
        check_status(status, "mio_capture_target")
        addr = ctypes.cast(frame.data, c_void_p).value
        try:
            data = ctypes.string_at(addr, frame.data_len) if addr and frame.data_len else b""
        finally:
            if addr:
                self._lib.mio_free_bytes(addr, frame.data_len)
        return (frame.width, frame.height, data)

    def capture_window(self, window_id: int, workspace_id: int = 1,
                       max_width: int = 1280) -> tuple[int, int, bytes]:
        """Capture a window and return ``(width, height, png_bytes)``."""
        return self._capture(workspace_id, window_id, 0, max_width)

    def capture_region(self, region_id: int = 1, workspace_id: int = 1,
                       max_width: int = 1280) -> tuple[int, int, bytes]:
        """Capture a region and return ``(width, height, png_bytes)``."""
        return self._capture(workspace_id, 0, region_id, max_width)

    def resume_emergency_stop(self) -> None:
        """Clear an active daemon-wide emergency stop."""
        status = self._lib.mio_resume_emergency_stop(self._ensure_open())
        check_status(status, "mio_resume_emergency_stop")

    def create_seat(self, workspace_id: int = 1, label: str = "python-agent",
                    color: int = DEFAULT_COLOR, badge: str = "PyAgent",
                    theme: str | Mapping[str, Any] | None = "figma-dart",
                    cursor_style: int = 0, visible: bool = True,
                    exclude_from_capture: bool = True, flags: int = 0,
                    requested_caps: int | None = None) -> Seat:
        """Create a virtual seat and return its ergonomic :class:`Seat` handle."""
        label_raw, badge_raw = _encode_str(label), _encode_str(badge)
        theme_raw = _encode_theme(theme)
        caps = self.requested_caps if requested_caps is None else requested_caps
        cfg = _struct(MioSeatConfig, label=label_raw, requested_caps=caps, flags=flags,
                      overlay_visible=bool(visible),
                      exclude_from_capture=bool(exclude_from_capture),
                      rgba_color=color, cursor_style=cursor_style,
                      badge_text=badge_raw, theme_json=theme_raw)
        out_id = c_uint32()
        status = self._lib.mio_create_seat(
            self._ensure_open(), workspace_id, byref(cfg), byref(out_id))
        check_status(status, "mio_create_seat")
        return Seat(self, out_id.value)

    def poll_event(self, timeout_ms: int = 0) -> dict[str, Any] | None:
        """Poll for an event; return ``None`` on timeout / no event."""
        event = MioEvent()
        status = self._lib.mio_poll_event(self._ensure_open(), timeout_ms, byref(event))
        check_status(status, "mio_poll_event")
        if event.kind == MIO_EVENT_NONE:
            return None
        return {
            "kind": event.kind,
            "kind_name": EVENT_KIND_NAMES.get(event.kind, f"UNKNOWN_{event.kind}"),
            "seat_id": event.seat_id, "workspace_id": event.workspace_id,
            "window_id": event.window_id, "code": event.code, "x": event.x, "y": event.y,
        }
