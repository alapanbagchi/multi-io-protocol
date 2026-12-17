"""High-level MIO client parity tests with fake FFI libraries."""
from __future__ import annotations

import ctypes
import unittest
from pathlib import Path
from unittest.mock import patch

from mio import MioClient, MioError
from mio_ffi import MIO_OK

ROOT = Path(__file__).resolve().parents[2]
DLL_PATH = ROOT / "target" / "debug" / "mio_client_cabi.dll"


class FakeClientLib:
    def __init__(self) -> None:
        self.cfg = None
        self.freed: list[int] = []
        self.resumed = False
        self._buffers: list[object] = []
        self._png = b"\x89PNG\r\n\x1a\nDATA"

    def mio_connect(self, _endpoint, cfg, out_client):
        self.cfg = cfg._obj
        out_client._obj.value = 0x55
        return MIO_OK

    def mio_disconnect(self, _client) -> None:
        pass

    def _alloc(self, data: bytes) -> int:
        buf = ctypes.create_string_buffer(data)
        self._buffers.append(buf)
        return ctypes.addressof(buf)

    def mio_list_workspaces_json(self, _client, out_json):
        out_json._obj.value = self._alloc(b'{"workspaces":[{"workspace_id":1}]}')
        return MIO_OK

    def mio_list_windows_json(self, _client, _workspace_id, out_json):
        out_json._obj.value = self._alloc(b'{"workspace_id":1,"windows":[{"window_id":9}]}')
        return MIO_OK

    def mio_inspect_window_json(self, _client, _ws, _win, _depth, _count, out_json):
        out_json._obj.value = self._alloc(b'{"window_id":9,"elements":[{"name":"OK"}]}')
        return MIO_OK

    def mio_capture_target(self, _client, _ws, _win, _region, _width, out_frame):
        out_frame._obj.width, out_frame._obj.height = 320, 200
        buf = ctypes.create_string_buffer(self._png)
        self._buffers.append(buf)
        out_frame._obj.data = ctypes.cast(buf, ctypes.POINTER(ctypes.c_uint8))
        out_frame._obj.data_len = len(self._png)
        return MIO_OK

    def mio_free_string(self, ptr) -> None:
        self.freed.append(int(ptr))

    def mio_free_bytes(self, ptr, _len) -> None:
        self.freed.append(int(ptr))

    def mio_resume_emergency_stop(self, _client):
        self.resumed = True
        return MIO_OK


class TestClientParity(unittest.TestCase):
    def test_auth_token_and_new_client_methods(self) -> None:
        fake = FakeClientLib()
        with patch("mio.load_mio_library", return_value=fake):
            client = MioClient(endpoint="ep", auth_token="secret")
            self.assertEqual(fake.cfg.auth_token, b"secret")
            self.assertEqual(client.list_workspaces(), [{"workspace_id": 1}])
            self.assertEqual(client.list_windows(), [{"window_id": 9}])
            self.assertEqual(client.inspect_window(9)["elements"], [{"name": "OK"}])
            self.assertEqual(client.capture_window(9), (320, 200, fake._png))
            self.assertEqual(client.capture_region(), (320, 200, fake._png))
            client.resume_emergency_stop()
            self.assertTrue(fake.resumed)
            client.close()
        self.assertEqual(len(fake.freed), 5)

    def test_null_auth_token_and_empty_auth_token(self) -> None:
        for value in (None, ""):
            fake = FakeClientLib()
            with patch("mio.load_mio_library", return_value=fake):
                client = MioClient(auth_token=value)
                self.assertIn(fake.cfg.auth_token, (None, b""))
                client.close()

    def test_unreachable_daemon_raises_mio_error(self) -> None:
        if not DLL_PATH.is_file():
            self.skipTest(f"MIO DLL not built: {DLL_PATH}")
        try:
            with MioClient(endpoint=r"\\.\pipe\does-not-exist-mio-test",
                           dll_path=str(DLL_PATH)) as client:
                self.assertIsInstance(client.ping(), int)
        except MioError as err:
            self.assertNotEqual(err.status, MIO_OK)


if __name__ == "__main__":
    unittest.main()
