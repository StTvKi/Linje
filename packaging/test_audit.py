"""Verify the policy for Cargo packages shared across multiple targets."""

import io
import json
import subprocess
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch

from audit import check, target_packages


def report(version, kind="vulnerability", code=1):
    finding = {"package": {"name": "example", "version": version}}
    is_vulnerability = kind == "vulnerability"
    data = {
        "vulnerabilities": {"count": int(is_vulnerability),
                            "list": [finding] if is_vulnerability else []},
        "warnings": {} if is_vulnerability else {kind: [finding]},
    }
    return subprocess.CompletedProcess(["cargo", "audit"], code, json.dumps(data))


class AuditTests(unittest.TestCase):
    packages = {("example", "1.0.0")}

    @patch("audit.subprocess.check_output")
    def test_multiple_workspace_roots_and_feature_markers(self, output):
        output.return_value = "app v0.1.0 (/path with spaces)\n\nexample v1.0.0 (*)\n"
        self.assertEqual(target_packages("x86_64-pc-windows-msvc"), self.packages | {("app", "0.1.0")})
        output.return_value = ""
        with self.assertRaises(ValueError):
            target_packages("x86_64-pc-windows-msvc")

    def test_only_matching_version_blocks_and_both_are_reported(self):
        with redirect_stdout(io.StringIO()) as log:
            self.assertTrue(check(report("0.1.0"), self.packages))
            self.assertFalse(check(report("1.0.0"), self.packages))
        self.assertIn("[other targets] vulnerability example 0.1.0", log.getvalue())
        self.assertIn("[desktop] vulnerability example 1.0.0", log.getvalue())

    def test_unsound_is_blocking_and_maintenance_is_visible(self):
        with redirect_stdout(io.StringIO()) as log:
            self.assertFalse(check(report("1.0.0", "unsound", 0), self.packages))
            self.assertTrue(check(report("1.0.0", "unmaintained", 0), self.packages))
        self.assertIn("unmaintained", log.getvalue())

    def test_tool_errors_fail_the_check(self):
        with self.assertRaises(subprocess.CalledProcessError):
            check(report("0.1.0", code=2), self.packages)
        with self.assertRaises(subprocess.CalledProcessError):
            check(report("1.0.0", "notice", 1), self.packages)
        with self.assertRaises(ValueError):
            check(subprocess.CompletedProcess([], 1, ""), self.packages)


if __name__ == "__main__":
    unittest.main()
