"""Regressions for diagnostics and cleanup in the Linux WebView probe."""
from contextlib import redirect_stderr
import io
import os
import subprocess
import unittest
from unittest.mock import patch

from tools.essential_startup_probe import probe


@unittest.skipUnless(hasattr(os, "pread") and hasattr(os, "killpg"), "requires POSIX probe primitives")
class EssentialStartupProbeTests(unittest.TestCase):
    def test_exit_after_ipc_still_fails_with_the_correct_diagnostic(self):
        markers = (
            b"essential-runtime-ipc:desktop_path_only\n"
            b"essential-knowledge-ipc:stored_unverified\n"
            b"essential-hardware-ipc:desktop_native_partial\n"
            b"essential-offline-collective-ipc:fixture_match\n"
        )
        stderr = io.StringIO()
        with (
            patch("tools.essential_startup_probe.subprocess.Popen") as popen,
            patch("tools.essential_startup_probe.os.pread", side_effect=[b"", markers, markers]),
            patch("tools.essential_startup_probe.os.killpg", side_effect=[None, ProcessLookupError()]),
            redirect_stderr(stderr),
        ):
            process = popen.return_value
            process.poll.return_value = 19
            process.wait.side_effect = [subprocess.TimeoutExpired("fixture", 5), 19]
            with self.assertRaisesRegex(RuntimeError, r"Essential exited after native IPC \(exit 19\)"):
                probe("fixture", {}, "fixture_match")
        self.assertIn("essential-offline-collective-ipc:fixture_match", stderr.getvalue())
