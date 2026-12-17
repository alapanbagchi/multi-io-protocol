"""Parity tests for the expanded C ABI and Python SDK surface."""
from __future__ import annotations

import ctypes
import unittest
from pathlib import Path

from mio import Seat, _pack_ops
from mio_ffi import (
    MIO_LEASE_EXCLUSIVE, MIO_LEASE_EXCLUSIVE_PREEMPT, MIO_LEASE_NONE,
    MIO_NULL_POINTER, MIO_OK, MIO_SEMANTIC_ACTION_INVOKE,
    MIO_SEMANTIC_ACTION_SCROLL_INTO_VIEW, MIO_SEMANTIC_ACTION_SELECT,
    MIO_TARGET_CDP_ENDPOINT, MIO_TARGET_NONE, MIO_TARGET_WINDOW_ID,
    MIO_INPUT_OP_SEMANTIC_ACTION, MioCaptureFrame, load_mio_library,
)

ROOT = Path(__file__).resolve().parents[2]
DLL_PATH = ROOT / "target" / "debug" / "mio_client_cabi.dll"


class DllTestCase(unittest.TestCase):
    lib = None

    @classmethod
    def setUpClass(cls) -> None:
        if not DLL_PATH.is_file():
            raise unittest.SkipTest(f"MIO DLL not built: {DLL_PATH}")
        cls.lib = load_mio_library(str(DLL_PATH))


class TestNewConstants(DllTestCase):
    def test_constants_match_header(self) -> None:
        self.assertEqual([
            MIO_TARGET_NONE, MIO_TARGET_WINDOW_ID, MIO_TARGET_CDP_ENDPOINT,
        ], [0, 1, 3])
        self.assertEqual([
            MIO_LEASE_NONE, MIO_LEASE_EXCLUSIVE, MIO_LEASE_EXCLUSIVE_PREEMPT,
        ], [0, 2, 3])
        self.assertEqual(MIO_SEMANTIC_ACTION_INVOKE, 1)
        self.assertEqual(MIO_SEMANTIC_ACTION_SCROLL_INTO_VIEW, 3)
        self.assertEqual(MIO_SEMANTIC_ACTION_SELECT, 5)
        self.assertEqual(MIO_INPUT_OP_SEMANTIC_ACTION, 8)


class TestNewNullSafety(DllTestCase):
    def test_null_pointer_safety_through_real_dll(self) -> None:
        lib = self.lib
        out_json = ctypes.c_void_p(0x1234)
        tier, lease_id = ctypes.c_uint8(), ctypes.c_uint32()
        frame = MioCaptureFrame()
        self.assertEqual(lib.mio_bind_target(None, 1, 0, None, 0,
                                              ctypes.byref(tier), ctypes.byref(lease_id)),
                         MIO_NULL_POINTER)
        self.assertEqual(lib.mio_bind_target(None, 1, 1, b"1", 2,
                                              None, ctypes.byref(lease_id)), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_bind_target(None, 1, 1, b"1", 2,
                                              ctypes.byref(tier), None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_list_workspaces_json(None, ctypes.byref(out_json)),
                         MIO_NULL_POINTER)
        self.assertEqual(lib.mio_list_workspaces_json(None, None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_list_windows_json(None, 1, ctypes.byref(out_json)),
                         MIO_NULL_POINTER)
        self.assertEqual(lib.mio_list_windows_json(None, 1, None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_inspect_window_json(None, 1, 0x10, 4, 64,
                                                      ctypes.byref(out_json)), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_inspect_window_json(None, 1, 0x10, 4, 64, None),
                         MIO_NULL_POINTER)
        self.assertEqual(lib.mio_capture_target(None, 1, 0, 1, 1280, ctypes.byref(frame)),
                         MIO_NULL_POINTER)
        self.assertEqual(lib.mio_capture_target(None, 1, 0, 1, 1280, None),
                         MIO_NULL_POINTER)
        self.assertEqual(lib.mio_resume_emergency_stop(None), MIO_NULL_POINTER)
        lib.mio_free_string(None)
        lib.mio_free_string(0)
        lib.mio_free_bytes(None, 0)
        lib.mio_free_bytes(None, 16)
        lib.mio_free_bytes(0, 0)


class TestSemanticPacking(DllTestCase):
    def test_semantic_action_mapping_packs_optional_locator(self) -> None:
        array, keepalive = _pack_ops([
            {"kind": MIO_INPUT_OP_SEMANTIC_ACTION, "state": MIO_SEMANTIC_ACTION_INVOKE,
             "text": "automation-id=ok"},
            {"kind": MIO_INPUT_OP_SEMANTIC_ACTION, "state": MIO_SEMANTIC_ACTION_SELECT},
        ])
        self.assertEqual((array[0].kind, array[0].state), (8, 1))
        self.assertEqual(array[0].text, b"automation-id=ok")
        self.assertTrue(any(b"automation-id=ok" in raw for raw in keepalive))
        self.assertEqual((array[1].kind, array[1].state), (8, 5))
        self.assertFalse(array[1].text)


class FakeSeatLib:
    def __init__(self) -> None:
        self.binds: list[tuple] = []
        self.frames: list[tuple[int, int, int, bytes | None]] = []

    def mio_bind_target(self, _client, seat_id, kind, ref, lease, out_tier, out_lease):
        self.binds.append((seat_id, kind, ref, lease))
        out_tier._obj.value, out_lease._obj.value = 2, 77
        return MIO_OK

    def mio_submit_frame(self, _client, _seat, _seq, ops, count, _ack):
        op = ops[0]
        text = op.text
        self.frames.append((count, op.kind, op.state, text))
        return MIO_OK


class FakeClient:
    _handle = 1

    def __init__(self, lib: FakeSeatLib) -> None:
        self._lib = lib

    def _ensure_open(self) -> int:
        return 1


class TestSeatParity(unittest.TestCase):
    def test_bind_and_semantic_action_calls(self) -> None:
        lib = FakeSeatLib()
        seat = Seat(FakeClient(lib), 42)
        self.assertEqual(seat.bind_window(0x1234), (2, 77))
        self.assertEqual(seat.bind_window("0x1234", lease="preempt"), (2, 77))
        self.assertEqual(seat.bind_cdp("ws://127.0.0.1:9222/devtools/page/1"), (2, 77))
        self.assertIsNone(seat.unbind())
        self.assertEqual(lib.binds, [
            (42, MIO_TARGET_WINDOW_ID, b"4660", MIO_LEASE_EXCLUSIVE),
            (42, MIO_TARGET_WINDOW_ID, b"0x1234", MIO_LEASE_EXCLUSIVE_PREEMPT),
            (42, MIO_TARGET_CDP_ENDPOINT, b"ws://127.0.0.1:9222/devtools/page/1",
             MIO_LEASE_EXCLUSIVE),
            (42, MIO_TARGET_NONE, None, MIO_LEASE_NONE),
        ])
        seat.semantic_action("invoke", "automation-id=submit")
        seat.semantic_action("scroll_into_view")
        self.assertEqual(lib.frames, [
            (1, MIO_INPUT_OP_SEMANTIC_ACTION, MIO_SEMANTIC_ACTION_INVOKE,
             b"automation-id=submit"),
            (1, MIO_INPUT_OP_SEMANTIC_ACTION, MIO_SEMANTIC_ACTION_SCROLL_INTO_VIEW, None),
        ])
        with self.assertRaises(ValueError):
            seat.semantic_action("bogus")
        with self.assertRaises(ValueError):
            seat.bind_window(1, lease="bogus")


if __name__ == "__main__":
    unittest.main()
