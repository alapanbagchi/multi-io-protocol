"""Low-level ``ctypes`` bindings for the MIO C ABI (``include/mio.h``).

Every structure, field type, constant, and exported function signature matches
the C header verbatim. No third-party dependencies are required.
"""
from __future__ import annotations

import ctypes
import os
from ctypes import (POINTER, Structure, c_bool, c_char_p, c_float, c_int32,
                    c_size_t, c_uint8, c_uint16, c_uint32, c_uint64, c_void_p)
from pathlib import Path

# Status codes (MioStatus = int32_t).
MioStatus = c_int32
MIO_OK, MIO_INVALID_ARG, MIO_NULL_POINTER = 0, -1, -2
MIO_IO_ERROR, MIO_PROTOCOL_ERROR, MIO_DISCONNECTED, MIO_PANIC = -3, -4, -5, -6
MIO_VERSION_MISMATCH, MIO_UNAUTHORIZED, MIO_INVALID_PAYLOAD = 1, 2, 3
MIO_UNKNOWN_HANDLE, MIO_CAPABILITY_UNSUPPORTED, MIO_POLICY_BLOCKED = 4, 5, 6
MIO_SEAT_YIELDED, MIO_LEASE_CONTESTED, MIO_RATE_LIMITED = 7, 8, 9
MIO_BACKEND_FAULT = 10

STATUS_NAMES: dict[int, str] = dict((
    (MIO_OK, "OK"), (MIO_INVALID_ARG, "INVALID_ARG"),
    (MIO_NULL_POINTER, "NULL_POINTER"), (MIO_IO_ERROR, "IO_ERROR"),
    (MIO_PROTOCOL_ERROR, "PROTOCOL_ERROR"), (MIO_DISCONNECTED, "DISCONNECTED"),
    (MIO_PANIC, "PANIC"), (MIO_VERSION_MISMATCH, "VERSION_MISMATCH"),
    (MIO_UNAUTHORIZED, "UNAUTHORIZED"), (MIO_INVALID_PAYLOAD, "INVALID_PAYLOAD"),
    (MIO_UNKNOWN_HANDLE, "UNKNOWN_HANDLE"),
    (MIO_CAPABILITY_UNSUPPORTED, "CAPABILITY_UNSUPPORTED"),
    (MIO_POLICY_BLOCKED, "POLICY_BLOCKED"), (MIO_SEAT_YIELDED, "SEAT_YIELDED"),
    (MIO_LEASE_CONTESTED, "LEASE_CONTESTED"), (MIO_RATE_LIMITED, "RATE_LIMITED"),
    (MIO_BACKEND_FAULT, "BACKEND_FAULT"),
))

# Enums (1-byte discriminants, matching #[repr(u8)] in Rust).
MioTargetKind = c_uint8
(MIO_TARGET_NONE, MIO_TARGET_WINDOW_ID) = 0, 1
(MIO_TARGET_PID, MIO_TARGET_CDP_ENDPOINT) = 2, 3

MioLeaseMode = c_uint8
(MIO_LEASE_NONE, MIO_LEASE_SHARED_READ_ONLY) = 0, 1
(MIO_LEASE_EXCLUSIVE, MIO_LEASE_EXCLUSIVE_PREEMPT) = 2, 3

MioSemanticActionKind = c_uint8
(MIO_SEMANTIC_ACTION_INVOKE, MIO_SEMANTIC_ACTION_FOCUS) = 1, 2
(MIO_SEMANTIC_ACTION_SCROLL_INTO_VIEW, MIO_SEMANTIC_ACTION_TOGGLE) = 3, 4
MIO_SEMANTIC_ACTION_SELECT = 5

MioInputOpKind = c_uint8
(MIO_INPUT_OP_POINTER_MOVE_ABS, MIO_INPUT_OP_POINTER_MOVE_REL) = 1, 2
(MIO_INPUT_OP_POINTER_BUTTON, MIO_INPUT_OP_POINTER_SCROLL) = 3, 4
(MIO_INPUT_OP_TOUCH_CONTACT, MIO_INPUT_OP_KEY_EVENT) = 5, 6
MIO_INPUT_OP_TEXT_COMMIT = 7
MIO_INPUT_OP_SEMANTIC_ACTION = 8

MioEventKind = c_uint8
MIO_EVENT_NONE, MIO_EVENT_HUMAN_ACTIVITY = 0, 1
MIO_EVENT_SEAT_YIELD, MIO_EVENT_SEAT_RESUME = 2, 3
MIO_EVENT_DELIVERY_TIER_CHANGED, MIO_EVENT_POLICY_BLOCKED = 4, 5
MIO_EVENT_EMERGENCY_STOP = 6

EVENT_KIND_NAMES: dict[int, str] = {
    0: "NONE", 1: "HUMAN_ACTIVITY", 2: "SEAT_YIELD", 3: "SEAT_RESUME",
    4: "DELIVERY_TIER_CHANGED", 5: "POLICY_BLOCKED", 6: "EMERGENCY_STOP",
}


class MioHelloConfig(Structure):
    """Handshake configuration passed to ``mio_connect``."""
    _fields_ = [
        ("client_name", c_char_p), ("requested_caps", c_uint64),
        ("heartbeat_ms", c_uint32), ("auth_token", c_char_p),
    ]


class MioSeatConfig(Structure):
    """Configuration passed to ``mio_create_seat``."""
    _fields_ = [
        ("label", c_char_p), ("requested_caps", c_uint64), ("flags", c_uint32),
        ("overlay_visible", c_bool), ("exclude_from_capture", c_bool),
        ("rgba_color", c_uint32), ("cursor_style", c_uint8),
        ("badge_text", c_char_p), ("theme_json", c_char_p),
    ]


class MioOverlayConfig(Structure):
    """Configuration passed to ``mio_configure_overlay``."""
    _fields_ = [
        ("visible", c_bool), ("exclude_from_capture", c_bool),
        ("rgba_color", c_uint32), ("cursor_style", c_uint8),
        ("badge_text", c_char_p), ("theme_json", c_char_p),
    ]


class MioInputOp(Structure):
    """One flat input operation inside an atomic frame."""
    _fields_ = [
        ("kind", MioInputOpKind), ("region_id", c_uint32),
        ("x", c_float), ("y", c_float), ("code", c_uint32),
        ("state", c_uint8), ("modifiers", c_uint16), ("text", c_char_p),
    ]


class MioEvent(Structure):
    """Event returned by ``mio_poll_event``."""
    _fields_ = [
        ("kind", MioEventKind), ("seat_id", c_uint32),
        ("workspace_id", c_uint32), ("window_id", c_uint64),
        ("code", c_uint32), ("x", c_float), ("y", c_float),
    ]


class MioFrameAck(Structure):
    """Acknowledgement returned by ``mio_submit_frame``."""
    _fields_ = [
        ("seat_id", c_uint32), ("frame_seq", c_uint32),
        ("applied_tier", c_uint8), ("latency_us", c_uint32),
        ("status", c_uint16),
    ]


class MioCaptureFrame(Structure):
    """Encoded capture frame returned by ``mio_capture_target``."""
    _fields_ = [
        ("width", c_uint32), ("height", c_uint32),
        ("data", POINTER(c_uint8)), ("data_len", c_size_t),
    ]


def bind_library(lib: ctypes.CDLL) -> ctypes.CDLL:
    """Attach exact ``argtypes``/``restype`` metadata to a loaded library."""
    def bind(name: str, argtypes: list, restype: object = MioStatus) -> None:
        fn = getattr(lib, name)
        fn.argtypes, fn.restype = argtypes, restype

    bind("mio_connect", [c_char_p, POINTER(MioHelloConfig), POINTER(c_void_p)])
    bind("mio_ping", [c_void_p, c_uint64, POINTER(c_uint64)])
    bind("mio_create_seat", [c_void_p, c_uint32, POINTER(MioSeatConfig), POINTER(c_uint32)])
    bind("mio_configure_overlay", [c_void_p, c_uint32, POINTER(MioOverlayConfig)])
    bind("mio_submit_frame", [c_void_p, c_uint32, c_uint32, POINTER(MioInputOp),
                              c_size_t, POINTER(MioFrameAck)])
    bind("mio_poll_event", [c_void_p, c_uint32, POINTER(MioEvent)])
    bind("mio_destroy_seat", [c_void_p, c_uint32])
    bind("mio_bind_target", [c_void_p, c_uint32, c_uint8, c_char_p, c_uint8,
                             POINTER(c_uint8), POINTER(c_uint32)])
    bind("mio_list_workspaces_json", [c_void_p, c_void_p])
    bind("mio_list_windows_json", [c_void_p, c_uint32, c_void_p])
    bind("mio_inspect_window_json", [c_void_p, c_uint32, c_uint64, c_uint8,
                                     c_uint16, c_void_p])
    bind("mio_capture_target", [c_void_p, c_uint32, c_uint64, c_uint32,
                                c_uint32, POINTER(MioCaptureFrame)])
    bind("mio_resume_emergency_stop", [c_void_p])
    bind("mio_free_string", [c_void_p], None)
    bind("mio_free_bytes", [c_void_p, c_size_t], None)
    bind("mio_disconnect", [c_void_p], None)
    return lib


def load_mio_library(dll_path: str | os.PathLike[str] | None = None) -> ctypes.CDLL:
    """Load ``mio_client_cabi.dll`` and bind its prototypes.

    Search order: explicit ``dll_path``, ``MIO_DLL_PATH``,
    ``./target/release/mio_client_cabi.dll``,
    ``./target/debug/mio_client_cabi.dll``, then the OS loader / ``PATH``.
    """
    if dll_path is not None:
        path = Path(dll_path)
        if not path.is_file():
            raise FileNotFoundError(f"MIO library not found: {path}")
        return bind_library(ctypes.CDLL(str(path.resolve())))

    candidates = [Path(p) for p in (
        os.environ.get("MIO_DLL_PATH"), "target/release/mio_client_cabi.dll",
        "target/debug/mio_client_cabi.dll",
    ) if p]
    searched: list[str] = []
    for candidate in candidates:
        searched.append(str(candidate))
        if candidate.is_file():
            return bind_library(ctypes.CDLL(str(candidate.resolve())))
    searched.append("mio_client_cabi.dll (PATH)")
    try:
        return bind_library(ctypes.CDLL("mio_client_cabi.dll"))
    except OSError as exc:
        raise FileNotFoundError(
            "Unable to locate mio_client_cabi.dll; searched: " + ", ".join(searched)
        ) from exc


__all__ = [
    "MioStatus", "MioTargetKind", "MioLeaseMode", "MioSemanticActionKind",
    "MioInputOpKind", "MioEventKind", "MioHelloConfig", "MioSeatConfig",
    "MioOverlayConfig", "MioInputOp", "MioEvent", "MioFrameAck",
    "MioCaptureFrame", "STATUS_NAMES", "EVENT_KIND_NAMES", "bind_library",
    "load_mio_library",
] + [name for name in list(globals()) if name.startswith("MIO_")]
