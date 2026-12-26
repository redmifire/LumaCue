import os
from pathlib import Path
import tempfile
import unittest
from preferences import prepare_data, Profile


class PortableDataTest(unittest.TestCase):
    def test_move_once_and_clean_only_expired_downloads(self):
        base = Path(self.enterContext(tempfile.TemporaryDirectory()))
        original = b"[SERVER]\nport=5999\n[REQUESTS]\ntoken=private\n"
        (base / "settings.ini").write_bytes(original)
        (base / "fonts").mkdir()
        (base / "fonts" / "test.otf").write_bytes(b"font")
        (base / "LumaCue.exe.bak").write_bytes(b"previous")
        for name in (".lumacue-1234abcd.tmp", "other.tmp", ".lumacue-important.tmp"):
            (base / name).touch()
            os.utime(base / name, (1600000000,1600000000))
        (base / ".lumacue-1234abce.tmp").touch()
        for _ in range(2):
            prepare_data(base, base / "LumaCue.exe")
        data = base / "LumaCue.data"
        self.assertEqual((data / "settings.ini").read_bytes(),original)
        self.assertEqual(Profile(data / "settings.ini").read()["REQUESTS"]["token"],"private")
        self.assertEqual((data / "fonts" / "test.otf").read_bytes(),b"font")
        self.assertEqual((data / "LumaCue.exe.bak").read_bytes(),b"previous")
        self.assertFalse((base / ".lumacue-1234abcd.tmp").exists())
        for name in ("other.tmp", ".lumacue-important.tmp", ".lumacue-1234abce.tmp"):
            self.assertTrue((base / name).exists())
        (base / "settings.ini").write_bytes(b"[SERVER]\nport=8888")
        prepare_data(base)
        self.assertEqual((data / "settings.ini").read_bytes(),original)
        self.assertTrue((base / "settings.ini").exists())
