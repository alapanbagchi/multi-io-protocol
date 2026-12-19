"""Virtual input seat with ergonomic input, overlay, binding, and cleanup."""
from __future__ import annotations

from collections.abc import Iterable, Mapping
from ctypes import byref, c_uint8, c_uint32
from typing import Any

try:
    from .mio_common import *
    from .mio_pacing import glide_cursor, stream_text_paced
except ImportError:  # pragma: no cover - flat import when run from sdk/python
    from mio_common import *
    from mio_pacing import glide_cursor, stream_text_paced

_LEASE_MODES = {"none": 0, "shared": 1, "exclusive": 2, "preempt": 3}
_SEMANTIC_ACTIONS = {
    "invoke": MIO_SEMANTIC_ACTION_INVOKE,
    "focus": MIO_SEMANTIC_ACTION_FOCUS,
    "scroll_into_view": MIO_SEMANTIC_ACTION_SCROLL_INTO_VIEW,
    "toggle": MIO_SEMANTIC_ACTION_TOGGLE,
    "select": MIO_SEMANTIC_ACTION_SELECT,
}


class Seat:
    """Virtual input seat with ergonomic input, overlay, and cleanup methods."""

    def __init__(self, client: Any, seat_id: int) -> None:
        self.client, self.seat_id = client, seat_id
        self.frame_seq, self._destroyed = 0, False

    def _ensure_alive(self) -> None:
        if self._destroyed:
            raise RuntimeError("seat has been destroyed")
        self.client._ensure_open()

    def __enter__(self) -> Seat:
        return self

    def __exit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        self.destroy()

    def configure_overlay(self, visible: bool = True, exclude_from_capture: bool = True,
                          color: int = DEFAULT_COLOR, cursor_style: int = 0,
                          badge: str = "PyAgent",
                          theme: str | Mapping[str, Any] | None = "figma-dart") -> None:
        """Update overlay visibility, color, badge, and cursor theme."""
        self._ensure_alive()
        badge_raw, theme_raw = _encode_str(badge), _encode_theme(theme)
        cfg = _struct(MioOverlayConfig, visible=bool(visible),
                      exclude_from_capture=bool(exclude_from_capture),
                      rgba_color=color, cursor_style=cursor_style,
                      badge_text=badge_raw, theme_json=theme_raw)
        status = self.client._lib.mio_configure_overlay(
            self.client._ensure_open(), self.seat_id, byref(cfg))
        check_status(status, "mio_configure_overlay")

    def submit_ops(self, ops: Iterable[MioInputOp | Mapping[str, Any]]) -> dict[str, Any]:
        """Submit one atomic input frame and return its acknowledgement dict."""
        items = list(ops)
        if not items:
            raise ValueError("ops must not be empty")
        self._ensure_alive()
        array, _keepalive = _pack_ops(items)
        self.frame_seq = (self.frame_seq + 1) & 0xFFFFFFFF
        ack = MioFrameAck()
        status = self.client._lib.mio_submit_frame(
            self.client._ensure_open(), self.seat_id, self.frame_seq,
            array, len(items), byref(ack))
        check_status(status, "mio_submit_frame")
        return {"seat_id": ack.seat_id, "frame_seq": ack.frame_seq,
                "applied_tier": ack.applied_tier, "latency_us": ack.latency_us,
                "status": ack.status}

    def move_abs(self, x: float, y: float, region_id: int = 1) -> dict[str, Any]:
        return self.submit_ops([{"kind": MIO_INPUT_OP_POINTER_MOVE_ABS,
                                 "region_id": region_id, "x": x, "y": y}])

    def move_rel(self, dx: float, dy: float) -> dict[str, Any]:
        return self.submit_ops([{"kind": MIO_INPUT_OP_POINTER_MOVE_REL, "x": dx, "y": dy}])

    def click(self, button: int = 1) -> dict[str, Any]:
        """Press and release ``button`` atomically in one frame."""
        return self.submit_ops([
            {"kind": MIO_INPUT_OP_POINTER_BUTTON, "code": button, "state": 1},
            {"kind": MIO_INPUT_OP_POINTER_BUTTON, "code": button, "state": 0},
        ])

    def button(self, button: int, down: bool) -> dict[str, Any]:
        return self.submit_ops([{"kind": MIO_INPUT_OP_POINTER_BUTTON,
                                 "code": button, "state": int(down)}])

    def scroll(self, dx: float, dy: float, pixels: bool = False) -> dict[str, Any]:
        return self.submit_ops([{"kind": MIO_INPUT_OP_POINTER_SCROLL,
                                 "x": dx, "y": dy, "state": int(pixels)}])

    def key(self, hid_usage: int, down: bool = True, modifiers: int = 0) -> dict[str, Any]:
        return self.submit_ops([{"kind": MIO_INPUT_OP_KEY_EVENT, "code": hid_usage,
                                 "state": int(down), "modifiers": modifiers}])

    def type_text(self, text: str, replace: bool = False) -> dict[str, Any]:
        return self.submit_ops([{"kind": MIO_INPUT_OP_TEXT_COMMIT,
                                 "state": int(replace), "text": text}])

    def glide_to(self, x0: float, y0: float, x1: float, y1: float,
                 duration_ms: float = 300.0, fps: float = 60.0, region_id: int = 1) -> None:
        """Smoothly glides the seat cursor from ``(x0, y0)`` to ``(x1, y1)``."""
        glide_cursor(self, x0, y0, x1, y1, duration_ms=duration_ms, fps=fps, region_id=region_id)

    def stream_text(self, text: str, chunks_per_sec: float = 30.0,
                    chunk_mode: str = "char") -> None:
        """Streams ``text`` with jitter-free 1 ms frame-locked pacing (``char`` or ``word``)."""
        stream_text_paced(self, text, chunks_per_sec=chunks_per_sec, chunk_mode=chunk_mode)

    def semantic_action(self, action: str | int, locator: str = "") -> dict[str, Any]:
        """Invoke a UIA/CDP semantic action with an optional element locator."""
        if isinstance(action, str):
            kind = _SEMANTIC_ACTIONS.get(action.lower())
            if kind is None:
                raise ValueError(f"invalid semantic action: {action!r}")
        else:
            kind = int(action)
            if kind not in _SEMANTIC_ACTIONS.values():
                raise ValueError(f"invalid semantic action kind: {kind}")
        op: dict[str, Any] = {"kind": MIO_INPUT_OP_SEMANTIC_ACTION, "state": kind}
        if locator:
            op["text"] = locator
        return self.submit_ops([op])

    def _bind_target(self, target_kind: int, target_ref: bytes | None,
                     lease: str | int = "exclusive") -> tuple[int, int]:
        self._ensure_alive()
        if isinstance(lease, str):
            mode = _LEASE_MODES.get(lease.lower())
            if mode is None:
                raise ValueError(f"invalid lease mode: {lease!r}")
        else:
            mode = int(lease)
            if mode not in _LEASE_MODES.values():
                raise ValueError(f"invalid lease mode: {mode}")
        tier, lease_id = c_uint8(), c_uint32()
        status = self.client._lib.mio_bind_target(
            self.client._ensure_open(), self.seat_id, target_kind, target_ref,
            mode, byref(tier), byref(lease_id))
        check_status(status, "mio_bind_target")
        return (tier.value, lease_id.value)

    def bind_window(self, window_id: int | str, lease: str = "exclusive") -> tuple[int, int]:
        """Bind the seat to a window handle (`int` or decimal/`0x` string)."""
        ref = _encode_str(window_id if isinstance(window_id, str) else str(window_id))
        return self._bind_target(MIO_TARGET_WINDOW_ID, ref, lease)

    def bind_cdp(self, ws_url: str) -> tuple[int, int]:
        """Bind the seat to a Chrome DevTools Protocol endpoint URL."""
        return self._bind_target(MIO_TARGET_CDP_ENDPOINT, _encode_str(ws_url), "exclusive")

    def unbind(self) -> None:
        """Bind the seat to the workspace-wide `None` target without a lease."""
        self._bind_target(MIO_TARGET_NONE, None, "none")

    def destroy(self) -> None:
        """Destroy the seat on the daemon (idempotent)."""
        if self._destroyed:
            return
        if self.client._handle is not None:
            status = self.client._lib.mio_destroy_seat(self.client._handle, self.seat_id)
            check_status(status, "mio_destroy_seat")
        self._destroyed = True
