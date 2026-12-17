"""Shared helpers, constants, and errors for the MIO Python SDK."""
from __future__ import annotations

import json
from collections.abc import Iterable, Mapping
from typing import Any

try:
    from . import mio_ffi
except ImportError:  # pragma: no cover - flat import when run from sdk/python
    import mio_ffi

for _ffi_name in mio_ffi.__all__:
    globals()[_ffi_name] = getattr(mio_ffi, _ffi_name)

DEFAULT_ENDPOINT = r"\\.\pipe\mio-daemon-v0"
DEFAULT_COLOR = 0x3B82F6FF


class MioError(RuntimeError):
    """Raised when a MIO C ABI call returns a non-OK ``MioStatus``."""

    def __init__(self, status: int, context: str | None = None) -> None:
        self.status = int(status)
        self.status_name = STATUS_NAMES.get(self.status, f"UNKNOWN_STATUS_{self.status}")
        where = f"{context}: " if context else ""
        super().__init__(f"{where}{self.status_name} ({self.status})")


def check_status(status: int, context: str | None = None) -> None:
    """Raise :class:`MioError` unless ``status`` is ``MIO_OK``."""
    if status != MIO_OK:
        raise MioError(status, context)


def _encode_str(text: str) -> bytes:
    if "\x00" in text:
        raise ValueError("strings passed to MIO must not contain NUL bytes")
    return text.encode("utf-8")


def _encode_optional(value: str | bytes | None) -> bytes | None:
    """Encode an optional UTF-8 string or byte token for a C string field."""
    if value is None:
        return None
    if isinstance(value, (bytes, bytearray)):
        raw = bytes(value)
        if b"\x00" in raw:
            raise ValueError("strings passed to MIO must not contain NUL bytes")
        return raw
    if isinstance(value, str):
        return _encode_str(value)
    raise TypeError("value must be a string, bytes, or None")


def _encode_theme(theme: str | Mapping[str, Any] | bytes | None) -> bytes | None:
    """Encode a preset name, JSON-serializable dict, or raw bytes for C."""
    if theme is None:
        return None
    if isinstance(theme, Mapping):
        return json.dumps(theme, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    if isinstance(theme, str):
        return _encode_str(theme)
    if isinstance(theme, (bytes, bytearray)):
        return bytes(theme)
    raise TypeError("theme must be a preset name, dict, bytes, or None")


def _struct(cls: type, **fields: Any) -> Any:
    obj = cls()
    for name, value in fields.items():
        setattr(obj, name, value)
    return obj


def _pack_ops(ops: Iterable[MioInputOp | Mapping[str, Any]]) -> tuple[Any, list[bytes]]:
    """Pack high-level op dicts or ``MioInputOp`` structs into a C array."""
    packed: list[MioInputOp] = []
    keepalive: list[bytes] = []
    for item in ops:
        op = MioInputOp()
        if isinstance(item, MioInputOp):
            for field in ("kind", "region_id", "x", "y", "code", "state", "modifiers"):
                setattr(op, field, getattr(item, field))
            text = item.text
        elif isinstance(item, Mapping):
            kind = item.get("kind")
            if kind is None:
                raise ValueError("input op mapping requires 'kind'")
            op.kind, op.region_id = kind, item.get("region_id", 0)
            op.x, op.y = item.get("x", 0.0), item.get("y", 0.0)
            op.code, op.state = item.get("code", 0), item.get("state", 0)
            op.modifiers, text = item.get("modifiers", 0), item.get("text")
        else:
            raise TypeError("input ops must be MioInputOp instances or dict mappings")
        if text is not None:
            raw = _encode_str(text) if isinstance(text, str) else bytes(text)
            keepalive.append(raw)
            op.text = raw
        packed.append(op)
    return (MioInputOp * len(packed))(*packed), keepalive


__all__ = [
    "MioError", "check_status", "DEFAULT_ENDPOINT", "DEFAULT_COLOR",
    "_encode_str", "_encode_optional", "_encode_theme", "_struct", "_pack_ops",
] + list(mio_ffi.__all__)
