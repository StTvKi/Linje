"""Exercise the actual Darwin rename operations on disposable bundles."""

import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile, ZipInfo

import macos_install as installer


class InstallTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="Linje ø ")
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.dist = self.root / "dist"
        self.dist.mkdir()

    def stage(self, name, version, year=2026):
        staging = Path(tempfile.mkdtemp(dir=self.root))
        path = Path(name + ".app") / "Contents/MacOS/program"
        binary = staging / path
        binary.parent.mkdir(parents=True)
        binary.write_bytes(version)
        binary.chmod(0o755)
        with ZipFile(staging / (name + ".zip"), "w") as archive:
            archive.writestr(ZipInfo(str(path), (year, 1, 1, 0, 0, 0)), version)
        return staging

    @patch.object(installer, "verify")
    def test_update_keeps_directory_and_repeat_keeps_everything(self, verify):
        for name in ("Linje Writer", "Linje Binder", "Linje Solve"):
            with self.subTest(product=name):
                app = self.dist / (name + ".app")
                archive = self.dist / (name + ".zip")
                binary = app / "Contents/MacOS/program"
                installer.publish(self.stage(name, b"old"), self.dist, name, "program")
                identity = app.stat().st_ino
                installer.publish(self.stage(name, b"new"), self.dist, name, "program")
                self.assertEqual(identity, app.stat().st_ino)
                self.assertEqual(binary.read_bytes(), b"new")
                with ZipFile(archive) as package:
                    self.assertEqual(package.read(str(binary.relative_to(self.dist))), b"new")
                before = [p.stat().st_ino for p in (app, binary, archive)]
                installer.publish(self.stage(name, b"new", 2027), self.dist, name, "program")
                self.assertEqual(before, [p.stat().st_ino for p in (app, binary, archive)])
        self.assertEqual(len(list(self.dist.iterdir())), 6)

    @patch.object(installer, "verify")
    def test_running_app_keeps_its_executable_and_archive_until_exit(self, verify):
        name = "Linje Binder"
        helper = self.root / "helper"
        subprocess.run(["xcrun", "clang", "-x", "c", "-", "-o", helper], check=True,
                       input=b'#include <stdio.h>\nint main(void) { puts("ready"); fflush(stdout); getchar(); }')
        original = helper.read_bytes()
        installer.publish(self.stage(name, original), self.dist, name, "program")
        binary = self.dist / "Linje Binder.app/Contents/MacOS/program"
        archive = self.dist / "Linje Binder.zip"
        before = (binary.stat().st_ino, archive.read_bytes())
        update = self.stage(name, b"updated")
        with subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as app:
            try:
                self.assertEqual(app.stdout.readline(), b"ready\n")
                installer.publish(self.stage(name, original), self.dist, name, "program")
                with self.assertRaisesRegex(RuntimeError, "Linje Binder.app"):
                    installer.publish(update, self.dist, name, "program")
                self.assertEqual((binary.stat().st_ino, archive.read_bytes()), before)
                # Simulate a launch too late for the first check. The old
                # executable is now in staging and the swap must roll back.
                check = installer.check_not_running
                with patch.object(installer, "check_not_running",
                                  lambda path, app: None if path == binary else check(path, app)):
                    with self.assertRaisesRegex(RuntimeError, "Linje Binder.app"):
                        installer.publish(update, self.dist, name, "program")
                self.assertEqual((binary.stat().st_ino, archive.read_bytes()), before)
                self.assertIsNone(app.poll())
            finally:
                app.stdin.close()
        installer.publish(update, self.dist, name, "program")
        self.assertEqual(binary.read_bytes(), b"updated")

    @patch.object(installer, "verify")
    def test_failed_verification_restores_both_outputs(self, verify):
        installer.publish(self.stage("Linje Solve", b"old"), self.dist, "Linje Solve", "program")
        old_zip = (self.dist / "Linje Solve.zip").read_bytes()
        verify.side_effect = ValueError("failed verification")
        with self.assertRaisesRegex(ValueError, "failed verification"):
            installer.publish(self.stage("Linje Solve", b"new"), self.dist, "Linje Solve", "program")
        self.assertEqual((self.dist / "Linje Solve.app/Contents/MacOS/program").read_bytes(), b"old")
        self.assertEqual((self.dist / "Linje Solve.zip").read_bytes(), old_zip)

    def test_numbered_copies_are_preserved_and_product_names_are_exact(self):
        (self.dist / "Linje Binder 2.app").mkdir()
        (self.dist / "Linje Binder (3).zip").write_bytes(b"keep")
        (self.dist / "Linje Binder.app").mkdir()
        installer.preserve_copies(self.dist, "Linje Writer", self.root)
        self.assertEqual(len(list(self.dist.iterdir())), 3)
        installer.preserve_copies(self.dist, "Linje Binder", self.root)
        saved, = self.root.glob("previous.*")
        self.assertTrue((saved / "Linje Binder 2.app.previous").is_dir())
        self.assertEqual((saved / "Linje Binder (3).zip.previous").read_bytes(), b"keep")
        self.assertEqual(list(self.dist.iterdir()), [self.dist / "Linje Binder.app"])


if __name__ == "__main__":
    unittest.main()
