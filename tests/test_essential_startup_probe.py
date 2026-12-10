"""Regressions for diagnostics and cleanup in the Linux WebView probe."""
from contextlib import redirect_stderr
import io
import os
import subprocess
import unittest
from unittest.mock import patch

from tools.essential_startup_probe import LOG_CHUNK_BYTES, probe


@unittest.skipUnless(hasattr(os, "pread") and hasattr(os, "killpg"), "requires POSIX probe primitives")
class EssentialStartupProbeTests(unittest.TestCase):
    markers = (
        b"essential-runtime-ipc:desktop_path_only\n"
        b"essential-knowledge-ipc:stored_unverified\n"
        b"essential-hardware-ipc:desktop_native_partial\n"
        b"essential-offline-collective-ipc:fixture_match\n"
    )

    def test_exit_after_ipc_still_fails_with_the_correct_diagnostic(self):
        process_log = b"." * (18 * LOG_CHUNK_BYTES - 7) + self.markers

        def start_process(*args, stdout, **kwargs):
            stdout.write(process_log)
            stdout.flush()
            return process

        stderr = io.StringIO()
        with (
            patch("tools.essential_startup_probe.subprocess.Popen", side_effect=start_process) as popen,
            patch("tools.essential_startup_probe.os.killpg", side_effect=[None, ProcessLookupError()]),
            redirect_stderr(stderr),
        ):
            process = popen.return_value
            process.poll.return_value = 19
            process.wait.side_effect = [subprocess.TimeoutExpired("fixture", 5), 19]
            with self.assertRaisesRegex(RuntimeError, r"Essential exited after native IPC \(exit 19\)"):
                probe("fixture", {}, "fixture_match")
        self.assertIn("essential-offline-collective-ipc:fixture_match", stderr.getvalue())

    def test_probe_scans_output_produced_during_the_final_wait(self):
        def finish_startup(seconds):
            log = popen.call_args.kwargs["stdout"]
            log.write(self.markers)
            log.flush()

        with (
            patch("tools.essential_startup_probe.subprocess.Popen") as popen,
            patch("tools.essential_startup_probe.time.monotonic", side_effect=[0, 44.95, 45]),
            patch("tools.essential_startup_probe.time.sleep", side_effect=finish_startup) as sleep,
            patch("tools.essential_startup_probe.os.killpg"),
        ):
            popen.return_value.poll.return_value = None
            probe("fixture", {}, "fixture_match")
        self.assertAlmostEqual(sleep.call_args.args[0], 0.05)
