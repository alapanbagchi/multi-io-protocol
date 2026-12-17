"""Unit tests for the zero-dependency MIO Python ctypes SDK."""
from __future__ import annotations

import ctypes
import json
import unittest
from pathlib import Path

from mio import MioError, Seat, _encode_str, _encode_theme, _pack_ops, check_status
from mio_ffi import (
    MIO_BACKEND_FAULT, MIO_CAPABILITY_UNSUPPORTED, MIO_DISCONNECTED, MIO_EVENT_DELIVERY_TIER_CHANGED,
    MIO_EVENT_EMERGENCY_STOP, MIO_EVENT_HUMAN_ACTIVITY, MIO_EVENT_NONE, MIO_EVENT_POLICY_BLOCKED,
    MIO_EVENT_SEAT_RESUME, MIO_EVENT_SEAT_YIELD, MIO_INPUT_OP_KEY_EVENT, MIO_INPUT_OP_POINTER_BUTTON,
    MIO_INPUT_OP_POINTER_MOVE_ABS, MIO_INPUT_OP_POINTER_MOVE_REL, MIO_INPUT_OP_POINTER_SCROLL,
    MIO_INPUT_OP_SEMANTIC_ACTION, MIO_INPUT_OP_TEXT_COMMIT, MIO_INPUT_OP_TOUCH_CONTACT,
    MIO_INVALID_ARG, MIO_INVALID_PAYLOAD, MIO_IO_ERROR, MIO_LEASE_CONTESTED, MIO_NULL_POINTER,
    MIO_OK, MIO_PANIC, MIO_POLICY_BLOCKED, MIO_PROTOCOL_ERROR, MIO_RATE_LIMITED,
    MIO_SEAT_YIELDED, MIO_UNAUTHORIZED, MIO_UNKNOWN_HANDLE, MIO_VERSION_MISMATCH,
    MioCaptureFrame, MioEvent, MioFrameAck, MioHelloConfig, MioInputOp, MioOverlayConfig,
    MioSeatConfig, load_mio_library,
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

class TestStructLayouts(DllTestCase):
    def test_constants_match_header(self) -> None:
        statuses = [MIO_OK, MIO_INVALID_ARG, MIO_NULL_POINTER, MIO_IO_ERROR,
                    MIO_PROTOCOL_ERROR, MIO_DISCONNECTED, MIO_PANIC,
                    MIO_VERSION_MISMATCH, MIO_UNAUTHORIZED, MIO_INVALID_PAYLOAD,
                    MIO_UNKNOWN_HANDLE, MIO_CAPABILITY_UNSUPPORTED,
                    MIO_POLICY_BLOCKED, MIO_SEAT_YIELDED, MIO_LEASE_CONTESTED,
                    MIO_RATE_LIMITED, MIO_BACKEND_FAULT]
        self.assertEqual(statuses, [0, -1, -2, -3, -4, -5, -6, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10])
        self.assertEqual([
            MIO_INPUT_OP_POINTER_MOVE_ABS, MIO_INPUT_OP_POINTER_MOVE_REL,
            MIO_INPUT_OP_POINTER_BUTTON, MIO_INPUT_OP_POINTER_SCROLL,
            MIO_INPUT_OP_TOUCH_CONTACT, MIO_INPUT_OP_KEY_EVENT, MIO_INPUT_OP_TEXT_COMMIT,
            MIO_INPUT_OP_SEMANTIC_ACTION,
        ], [1, 2, 3, 4, 5, 6, 7, 8])
        self.assertEqual([
            MIO_EVENT_NONE, MIO_EVENT_HUMAN_ACTIVITY, MIO_EVENT_SEAT_YIELD,
            MIO_EVENT_SEAT_RESUME, MIO_EVENT_DELIVERY_TIER_CHANGED,
            MIO_EVENT_POLICY_BLOCKED, MIO_EVENT_EMERGENCY_STOP,
        ], [0, 1, 2, 3, 4, 5, 6])
    def test_field_names_match_header(self) -> None:
        expected = {
            MioHelloConfig: ["client_name", "requested_caps", "heartbeat_ms", "auth_token"],
            MioSeatConfig: ["label", "requested_caps", "flags", "overlay_visible",
                            "exclude_from_capture", "rgba_color", "cursor_style",
                            "badge_text", "theme_json"],
            MioOverlayConfig: ["visible", "exclude_from_capture", "rgba_color",
                               "cursor_style", "badge_text", "theme_json"],
            MioInputOp: ["kind", "region_id", "x", "y", "code", "state", "modifiers", "text"],
            MioEvent: ["kind", "seat_id", "workspace_id", "window_id", "code", "x", "y"],
            MioFrameAck: ["seat_id", "frame_seq", "applied_tier", "latency_us", "status"],
            MioCaptureFrame: ["width", "height", "data", "data_len"],
        }
        for struct_cls, names in expected.items():
            self.assertEqual([field[0] for field in struct_cls._fields_], names)
    def test_x64_layout_matches_header(self) -> None:
        if ctypes.sizeof(ctypes.c_void_p) != 8:
            self.skipTest("x64 layout check requires 64-bit pointers")
        expected = {
            MioHelloConfig: (32, {"client_name": 0, "requested_caps": 8,
                                  "heartbeat_ms": 16, "auth_token": 24}),
            MioSeatConfig: (48, {"label": 0, "requested_caps": 8, "flags": 16, "overlay_visible": 20,
                                 "exclude_from_capture": 21, "rgba_color": 24, "cursor_style": 28,
                                 "badge_text": 32, "theme_json": 40}),
            MioOverlayConfig: (32, {"visible": 0, "exclude_from_capture": 1, "rgba_color": 4,
                                    "cursor_style": 8, "badge_text": 16, "theme_json": 24}),
            MioInputOp: (32, {"kind": 0, "region_id": 4, "x": 8, "y": 12, "code": 16,
                              "state": 20, "modifiers": 22, "text": 24}),
            MioEvent: (40, {"kind": 0, "seat_id": 4, "workspace_id": 8, "window_id": 16,
                            "code": 24, "x": 28, "y": 32}),
            MioFrameAck: (20, {"seat_id": 0, "frame_seq": 4, "applied_tier": 8,
                               "latency_us": 12, "status": 16}),
            MioCaptureFrame: (24, {"width": 0, "height": 4, "data": 8, "data_len": 16}),
        }
        for struct_cls, (size, offsets) in expected.items():
            self.assertEqual(ctypes.sizeof(struct_cls), size, struct_cls.__name__)
            for name, offset in offsets.items():
                self.assertEqual(getattr(struct_cls, name).offset, offset, f"{struct_cls.__name__}.{name}")
    def test_function_bindings_loaded(self) -> None:
        expected = {
            "mio_connect": 3, "mio_ping": 3, "mio_create_seat": 4,
            "mio_configure_overlay": 3, "mio_submit_frame": 6,
            "mio_poll_event": 3, "mio_destroy_seat": 2, "mio_bind_target": 7,
            "mio_list_workspaces_json": 2, "mio_list_windows_json": 3,
            "mio_inspect_window_json": 6, "mio_capture_target": 6,
            "mio_resume_emergency_stop": 1,
        }
        for name, arg_count in expected.items():
            fn = getattr(self.lib, name)
            self.assertEqual(len(fn.argtypes), arg_count, name)
            self.assertIs(fn.restype, ctypes.c_int32, name)
        for name, arg_count in (("mio_disconnect", 1), ("mio_free_string", 1),
                                ("mio_free_bytes", 2)):
            fn = getattr(self.lib, name)
            self.assertIsNone(fn.restype, name)
            self.assertEqual(len(fn.argtypes), arg_count, name)

class TestNullSafetyAndErrors(DllTestCase):
    def test_null_pointer_safety_through_real_dll(self) -> None:
        lib = self.lib
        out_client = ctypes.c_void_p(0x1234)
        hello = MioHelloConfig()
        endpoint = b"test-endpoint"
        self.assertEqual(lib.mio_connect(None, ctypes.byref(hello), ctypes.byref(out_client)), MIO_NULL_POINTER)
        self.assertIsNone(out_client.value)
        self.assertEqual(lib.mio_connect(endpoint, None, ctypes.byref(out_client)), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_connect(endpoint, ctypes.byref(hello), None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_ping(None, 1, ctypes.byref(ctypes.c_uint64())), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_ping(None, 1, None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_create_seat(None, 1, ctypes.byref(MioSeatConfig()), ctypes.byref(ctypes.c_uint32())), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_create_seat(None, 1, None, ctypes.byref(ctypes.c_uint32())), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_create_seat(None, 1, ctypes.byref(MioSeatConfig()), None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_configure_overlay(None, 1, ctypes.byref(MioOverlayConfig())), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_configure_overlay(None, 1, None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_submit_frame(None, 1, 1, ctypes.byref(MioInputOp()), 1, ctypes.byref(MioFrameAck())), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_submit_frame(None, 1, 1, None, 1, ctypes.byref(MioFrameAck())), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_submit_frame(None, 1, 1, ctypes.byref(MioInputOp()), 1, None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_poll_event(None, 0, ctypes.byref(MioEvent())), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_poll_event(None, 0, None), MIO_NULL_POINTER)
        self.assertEqual(lib.mio_destroy_seat(None, 1), MIO_NULL_POINTER)
        lib.mio_disconnect(None)  # must be a safe no-op
    def test_mio_error_maps_dll_status(self) -> None:
        status = self.lib.mio_poll_event(None, 0, None)
        self.assertEqual(status, MIO_NULL_POINTER)
        with self.assertRaises(MioError) as caught:
            check_status(status, "mio_poll_event")
        err = caught.exception
        self.assertIsInstance(err, RuntimeError)
        self.assertEqual(err.status, MIO_NULL_POINTER)
        self.assertEqual(err.status_name, "NULL_POINTER")
        self.assertIn("mio_poll_event", str(err))
        self.assertIn("NULL_POINTER", str(err))
        with self.assertRaises(MioError) as caught2:
            check_status(MIO_POLICY_BLOCKED)
        self.assertEqual(caught2.exception.status, MIO_POLICY_BLOCKED)
        self.assertEqual(caught2.exception.status_name, "POLICY_BLOCKED")
        self.assertIsNone(check_status(MIO_OK))

class TestThemeAndOpPacking(DllTestCase):
    def test_theme_dict_encodes_to_json_bytes(self) -> None:
        theme = {
            "name": "sdk-test",
            "points": [[0.0, 0.0], [12.0, 4.0], [4.0, 12.0]],
            "fill": "accent",
            "outline_rgba": 0x38BDF8FF,
        }
        encoded = _encode_theme(theme)
        self.assertIsInstance(encoded, bytes)
        self.assertEqual(json.loads(encoded.decode("utf-8")), theme)
        self.assertEqual(
            encoded,
            json.dumps(theme, separators=(",", ":"), ensure_ascii=False).encode("utf-8"),
        )
        self.assertEqual(_encode_theme("figma-dart"), b"figma-dart")
        self.assertEqual(_encode_theme(b"dark-core"), b"dark-core")
        self.assertIsNone(_encode_theme(None))
        with self.assertRaises(TypeError):
            _encode_theme(123)  # type: ignore[arg-type]
        with self.assertRaises(ValueError):
            _encode_str("bad\x00name")
    def test_op_struct_packing(self) -> None:
        specs = [
            {"kind": MIO_INPUT_OP_POINTER_MOVE_ABS, "region_id": 2, "x": 10.5, "y": 20.25},
            {"kind": MIO_INPUT_OP_POINTER_MOVE_REL, "x": -3.0, "y": 4.0},
            {"kind": MIO_INPUT_OP_POINTER_BUTTON, "code": 1, "state": 1},
            {"kind": MIO_INPUT_OP_POINTER_SCROLL, "x": 0.0, "y": -2.0, "state": 1},
            {"kind": MIO_INPUT_OP_KEY_EVENT, "code": 0x04, "state": 1, "modifiers": 0x02},
            {"kind": MIO_INPUT_OP_TEXT_COMMIT, "state": 1, "text": "hello café"},
        ]
        array, keepalive = _pack_ops(specs)
        self.assertEqual(len(array), 6)
        self.assertEqual(array[0].kind, MIO_INPUT_OP_POINTER_MOVE_ABS)
        self.assertEqual(array[0].region_id, 2)
        self.assertAlmostEqual(array[0].x, 10.5, places=5)
        self.assertAlmostEqual(array[0].y, 20.25, places=5)
        self.assertAlmostEqual(array[1].x, -3.0, places=5)
        self.assertEqual((array[2].code, array[2].state), (1, 1))
        self.assertEqual((array[3].y, array[3].state), (-2.0, 1))
        self.assertEqual((array[4].code, array[4].state, array[4].modifiers), (0x04, 1, 0x02))
        self.assertEqual(array[5].text, "hello café".encode("utf-8"))
        self.assertTrue(any(b"caf\xc3\xa9" in raw for raw in keepalive))
        with self.assertRaises(ValueError):
            _pack_ops([{"x": 1.0}])
        with self.assertRaises(TypeError):
            _pack_ops([object()])  # type: ignore[list-item]
    def test_prebuilt_op_and_atomic_click_frame(self) -> None:
        raw = b"typed"
        op = MioInputOp()
        op.kind, op.state, op.text = MIO_INPUT_OP_TEXT_COMMIT, 0, raw
        array, keepalive = _pack_ops([op])
        self.assertEqual(array[0].text, raw)
        self.assertTrue(keepalive)
        class FakeLib:
            captured: list = []
            def mio_submit_frame(self, _client, _seat_id, _seq, ops, count, _ack_ptr):
                self.captured = [(ops[i].kind, ops[i].state) for i in range(count)]
                return MIO_OK
        class FakeClient:
            _handle = 1
            def __init__(self) -> None:
                self._lib = FakeLib()
            def _ensure_open(self) -> int:
                return 1
        fake = FakeClient()
        seat = Seat(fake, 42)
        ack = seat.click(button=2)
        self.assertEqual(fake._lib.captured, [
            (MIO_INPUT_OP_POINTER_BUTTON, 1),
            (MIO_INPUT_OP_POINTER_BUTTON, 0),
        ])
        self.assertEqual(seat.frame_seq, 1)
        self.assertEqual(ack["seat_id"], 0)

if __name__ == "__main__":
    unittest.main()
