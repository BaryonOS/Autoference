"""Window selection uses only the owned process on the disposable desktop."""
import subprocess
import sys
import unittest
from unittest.mock import Mock, patch

with patch.dict(sys.modules, pyatspi=Mock()):
    from tools import essential_native_onboarding_probe as probe


class OwnedWindowTests(unittest.TestCase):
    @patch("builtins.print")
    def test_diagnostics_never_copy_application_names_roles_or_control_text(self, output):
        desktop = Mock(childCount=1)
        node = desktop.getChildAtIndex.return_value
        node.name = "Autoference fixture-sensitive"
        node.getRoleName.side_effect = ["text", "fixture-sensitive"]
        node.queryText.side_effect = NotImplementedError
        node.getState.return_value.contains.return_value = True
        with patch.object(probe.pyatspi.Registry, "getDesktop", return_value=desktop), \
                patch.object(probe, "nodes", return_value=[node, node]):
            probe.diagnostic()
        self.assertIn("focused:", str(output.call_args_list))
        self.assertNotIn("fixture-sensitive", str(output.call_args_list))
        node.queryText.assert_not_called()

    def test_type_failures_hide_arguments_and_child_diagnostics(self):
        args = ["xdotool", "type", "fixture-sensitive"]
        for error in (subprocess.CalledProcessError(1, args), subprocess.TimeoutExpired(args, 2)):
            with self.subTest(error=type(error)), patch.object(probe.subprocess, "check_output",
                    side_effect=error) as run:
                with self.assertRaisesRegex(RuntimeError, "^Could not enter fixture text$") as caught:
                    probe.command(*args)
                self.assertTrue(caught.exception.__suppress_context__)
                self.assertEqual(run.call_args.kwargs["stderr"], subprocess.DEVNULL)

    @patch("builtins.print")
    def test_failure_logs_only_startup_marker_categories(self, output):
        with patch.object(probe.subprocess, "Popen", return_value=self.process), \
                patch.object(probe, "owned_window", side_effect=AssertionError("window")), \
                patch.object(probe.os, "pread", return_value=b"essential-runtime-ipc:fixture-sensitive"), \
                patch.object(probe.os, "killpg"):
            with self.assertRaisesRegex(AssertionError, "window"):
                with probe.app("fixture", {}):
                    self.fail("unexpected activation")
        self.assertIn("essential-runtime-ipc", str(output.call_args_list))
        self.assertNotIn("fixture-sensitive", str(output.call_args_list))

    @patch.object(probe, "diagnostic")
    @patch.object(probe.time, "sleep")
    @patch.object(probe.time, "monotonic", side_effect=[0, 0.1, 1])
    def test_persistent_focus_failure_times_out_without_command_details(self, clock, sleep, diagnostic):
        predicate = Mock(side_effect=subprocess.CalledProcessError(1, ["xdotool", "fixture"]))
        with self.assertRaisesRegex(AssertionError, "^Timed out: dialog$"):
            probe.wait_for("dialog", predicate, timeout=1)
        predicate.assert_called_once()
        sleep.assert_called_once()
        diagnostic.assert_called_once()

    @patch.object(probe.time, "sleep")
    def test_dialog_focus_transition_retries_transient_command_error(self, sleep):
        predicate = Mock(side_effect=[subprocess.CalledProcessError(1, ["xdotool"]), True])
        self.assertTrue(probe.wait_for("dialog", predicate))
        sleep.assert_called_once()

    def setUp(self):
        self.process = Mock(pid=73)
        self.process.poll.return_value = None

    @unittest.skipUnless(sys.platform == "linux", "The X11 probe uses Linux process groups")
    def test_optional_screenshot_failure_preserves_the_original_error(self):
        for error in (FileNotFoundError(), subprocess.TimeoutExpired(["scrot"], 10)):
            with self.subTest(error=type(error)), \
                    patch.dict(probe.os.environ, U02_DIAGNOSTIC_IMAGE="fixture.png"), \
                    patch.object(probe.subprocess, "Popen", return_value=self.process), \
                    patch.object(probe, "owned_window", return_value="481"), \
                    patch.object(probe, "command", side_effect=AssertionError("activation failed")), \
                    patch.object(probe.subprocess, "run", side_effect=error) as screenshot, \
                    patch.object(probe.os, "killpg") as terminate:
                with self.assertRaisesRegex(AssertionError, "activation failed"):
                    with probe.app("fixture", {}):
                        self.fail("unexpected activation")
                screenshot.assert_called_once_with(
                    ["scrot", "--window", "481", "fixture.png"], check=False, timeout=10)
                terminate.assert_called_once_with(73, probe.signal.SIGTERM)

    @patch.object(probe.time, "sleep")
    @patch.object(probe, "command")
    def test_transient_readiness_failures_before_activation(self, command, sleep):
        command.side_effect = [
            subprocess.CalledProcessError(1, ["xprop"]),
            subprocess.TimeoutExpired(["xprop"], 2),
            "_NET_SUPPORTED(ATOM) = _NET_ACTIVE_WINDOW",
        ]
        self.assertTrue(probe.wait_for("activation", probe.window_activation_ready))
        self.assertEqual(sleep.call_count, 2)

    @patch.object(probe.time, "sleep")
    @patch.object(probe.subprocess, "run")
    def test_window_search_recovers_after_timeout(self, search, sleep):
        search.side_effect = [
            subprocess.TimeoutExpired(["xdotool"], 3, output=b"888", stderr=b"private"),
            subprocess.CompletedProcess([], 0, "481\n", ""),
        ]
        self.assertEqual(probe.owned_window(self.process), "481")
        self.assertEqual(self.process.poll.call_count, 2)

    @patch.object(probe.time, "monotonic", side_effect=[0, 34.5, 35, 35])
    @patch.object(probe.time, "sleep")
    @patch.object(probe.subprocess, "run")
    def test_hung_search_cannot_extend_deadline(self, search, sleep, clock):
        search.side_effect = subprocess.TimeoutExpired(["xdotool"], .5, stderr=b"private")
        with self.assertRaisesRegex(AssertionError, "timed out") as failure:
            probe.owned_window(self.process)
        self.assertNotIn("private", str(failure.exception))
        self.assertEqual(search.call_args.kwargs["timeout"], .5)
        search.assert_called_once()

    @patch.object(probe.time, "sleep")
    @patch.object(probe, "command")
    def test_waits_until_the_window_manager_advertises_activation(self, command, sleep):
        command.side_effect = [
            "_NET_SUPPORTED: no such atom on any window.",
            "_NET_SUPPORTED(ATOM) = _NET_ACTIVE_WINDOW_OTHER",
            "_NET_SUPPORTED(ATOM) = _NET_ACTIVE_WINDOW, _NET_CURRENT_DESKTOP",
        ]
        self.assertTrue(probe.wait_for("activation", probe.window_activation_ready))
        self.assertEqual(sleep.call_count, 2)

    @patch.object(probe.time, "sleep")
    @patch.object(probe.subprocess, "run")
    def test_waits_for_one_visible_owned_title(self, search, sleep):
        search.side_effect = [
            subprocess.CompletedProcess([], 1, "", "transient"),
            subprocess.CompletedProcess([], 0, "481\n", ""),
        ]
        self.assertEqual(probe.owned_window(self.process), "481")
        self.assertEqual(search.call_args.args[0], [
            "xdotool", "search", "--all", "--onlyvisible", "--pid", "73",
            "--name", "^Autoference Essential$",
        ])
        sleep.assert_called_once()

    @patch.object(probe.subprocess, "run")
    def test_exit_and_ambiguous_search_fail_before_activation(self, search):
        self.process.poll.return_value = 19
        with self.assertRaisesRegex(AssertionError, "exit 19"):
            probe.owned_window(self.process)
        search.assert_not_called()
        self.process.poll.return_value = None
        search.return_value = subprocess.CompletedProcess([], 0, "42\n43\n", "")
        with self.assertRaisesRegex(AssertionError, "single owned"):
            probe.owned_window(self.process)

    def test_search_and_sleep_share_deadline_without_exposing_diagnostics(self):
        for error, reason in [("", "without a visible"), ("private", "X11 reported errors")]:
            with (
                self.subTest(reason=reason),
                patch.object(probe.time, "monotonic", side_effect=[0, 34.93, 34.98, 35]),
                patch.object(probe.time, "sleep") as sleep,
                patch.object(probe.subprocess, "run", return_value=subprocess.CompletedProcess(
                    [], 1, "", error)) as search,
                self.assertRaisesRegex(AssertionError, reason) as failure,
            ):
                probe.owned_window(self.process)
            self.assertNotIn("private", str(failure.exception))
            self.assertAlmostEqual(search.call_args.kwargs["timeout"], 0.07)
            self.assertAlmostEqual(sleep.call_args.args[0], 0.02)
