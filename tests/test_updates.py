import hashlib, json, shutil, tempfile, subprocess, sys
from pathlib import Path
import unittest
import time
from unittest.mock import patch
from io import BytesIO
import updater

class ReleaseTest(unittest.TestCase):
    def setUp(self):
        self.payload = b"MZ" + bytes(range(256))*1300
        self.asset = dict(name="LumaCue.exe", size=len(self.payload),
                          browser_download_url=updater.HOME+"/releases/download/v2.0.0/LumaCue.exe",
                          digest="sha256:"+hashlib.sha256(self.payload).hexdigest())
        self.meta = dict(tag_name="v2.0.0",draft=False,prerelease=False,assets=[self.asset])
        self.folder = self.enterContext(tempfile.TemporaryDirectory())
        self.fetch = self.enterContext(patch.object(updater,"urlopen"))

    def check_release(self, version="1.9.9"):
        self.fetch.return_value = BytesIO(json.dumps(self.meta).encode())
        return updater.latest(version)

    def test_expired_chain_uses_verified_fallback_for_both_requests(self):
        import ssl
        error = updater.URLError(ssl.SSLCertVerificationError("certificate has expired"))
        asset = BytesIO(self.payload)
        asset.geturl = lambda: self.asset["browser_download_url"]
        self.fetch.side_effect = [error, BytesIO(json.dumps(self.meta).encode()), error, asset]
        release = updater.latest("1.4.0")
        self.assertEqual(updater.download(release, self.folder).read_bytes(), self.payload)
        for index in (1, 3):
            ctx = self.fetch.call_args_list[index].kwargs["context"]
            self.assertTrue(ctx.check_hostname)
            self.assertEqual(ctx.verify_mode, ssl.CERT_REQUIRED)
            self.assertGreater(ctx.cert_store_stats()["x509_ca"], 0)

    def test_repeated_certificate_error_stops_install(self):
        import ssl
        release = self.check_release()
        self.fetch.side_effect = updater.URLError(ssl.SSLCertVerificationError("expired"))
        with self.assertRaisesRegex(ValueError, "Windows"):
            updater.download(release, self.folder)
        self.assertEqual(list(Path(self.folder).iterdir()), [])

    def test_notes_before_download(self):
        self.meta["body"] = "## Что нового\r\n- **Проверка** [версии](https://example.org)"
        release = self.check_release()
        self.assertEqual(release[4], "Что нового\n• Проверка версии")
        self.assertEqual(self.fetch.call_count, 1)
        self.assertTrue(updater.notes(None))

    def test_release(self):
        self.assertIsNone(self.check_release("2.0.0"))
        self.assertIsNone(self.check_release("2.0.1"))
        release = self.check_release()
        self.assertEqual(release[0],"v2.0.0")
        response = BytesIO(self.payload)
        response.geturl = lambda: release[1]
        self.fetch.return_value = response
        self.assertEqual(updater.download(release,self.folder).read_bytes(), self.payload)

    def test_invalid_assets(self):
        release = self.check_release()
        for bad in [b"",self.payload[:-1],self.payload+b"!",b"x"*len(self.payload)]:
            response = BytesIO(bad)
            response.geturl = lambda: release[1]
            self.fetch.return_value = response
            with self.assertRaises(ValueError):
                updater.download(release,self.folder)
            self.assertFalse(list(Path(self.folder).iterdir()))
        self.asset["browser_download_url"] = "https://example.org/LumaCue.exe"
        with self.assertRaises(ValueError):
            self.check_release()

    def test_draft_and_preview(self):
        for key in ("draft","prerelease"):
            self.meta[key] = True
            self.assertIsNone(self.check_release())
            self.meta[key] = False

    @unittest.skipUnless(Path("build/edge/Upgrade.exe").exists(),"Build the Windows helpers first")
    def test_helper_leaves_bundle_before_exit(self):
        import os
        base = Path(self.folder)
        helper = base / "_MEI123" / "Upgrade.exe"
        helper.parent.mkdir()
        helper.write_bytes(b"test-helper")
        with patch.dict(os.environ, {"LOCALAPPDATA": str(base), "_PYI_APPLICATION_HOME_DIR":str(helper.parent)}), patch.object(updater.subprocess,"Popen") as start:
            updater.install(helper, base / "App.exe", base / ".lumacue-check.tmp", "0"*64)
            call = start.call_args
            copied = Path(call.args[0][0])
            self.assertNotEqual(copied.parent, helper.parent)
            self.assertEqual(copied.read_bytes(), helper.read_bytes())
            self.assertEqual(call.kwargs["env"]["PYINSTALLER_RESET_ENVIRONMENT"],"1")
            self.assertNotIn("_PYI_APPLICATION_HOME_DIR",call.kwargs["env"])
            self.assertEqual(call.args[0][-1],"0")
            with patch.object(sys, "frozen", True, create=True), patch.object(os,"getppid",return_value=12345):
                updater.install(helper, base / "App.exe", base / ".lumacue-check.tmp", "0"*64)
                self.assertEqual(start.call_args.args[0][-1],"12345")

    def test_swap(self):
        folder = Path(self.folder) / "Путь с пробелами"
        folder.mkdir()
        target = folder / "Local build.exe"
        target.write_bytes(b"old")
        staged = folder / ".lumacue-test.tmp"
        
        for name in ("settings.ini", "fonts/example.ttf"):
            path = folder / name
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(b"private")
        # A tiny local executable which exits immediately.
        import os
        shutil.copyfile(Path(os.environ["SystemRoot"])/"System32"/"hostname.exe",staged)
        digest = hashlib.sha256(staged.read_bytes()).hexdigest()
        subprocess.run(["build/edge/Upgrade.exe","1999999999",str(target),str(staged),digest],
                       check=True,timeout=12,creationflags=subprocess.CREATE_NO_WINDOW)
        self.assertEqual(hashlib.sha256(target.read_bytes()).hexdigest(),digest)
        for attempt in range(50):
            try:
                target.unlink()
                break
            except PermissionError:
                time.sleep(.1)
        self.assertEqual(Path(str(target)+".bak").read_bytes(),b"old")
        for name in ("settings.ini","fonts/example.ttf"):
            self.assertEqual((folder/name).read_bytes(),b"private")


