"""Synthetic conflicts must block research without disclosing unrelated activity."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import autotune
import hardware


class ConflictPrivacyTests(unittest.TestCase):
    def test_only_membership_handles_survive_detection(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for pid, cmd in enumerate((
                b"llama-server\0--prompt\0fixture-only\0",
                b"python\0llama-bench\0\xff",
                b"curl\0-o\0fixture.gguf\0",
                b"python\0huggingface\0download\0",
                b"unrelated\0fixture-only\0",
                b"",
            ), 1):
                proc = root / str(pid)
                proc.mkdir()
                (proc / "cmdline").write_bytes(cmd)
            (root / "7").mkdir()
            (root / "7" / "comm").write_text("ollama\n")
            with patch.object(hardware, "P", side_effect=lambda p: root if p == "/proc" else Path(p)):
                self.assertCountEqual(hardware.active_processes(), [{"pid": i} for i in (1, 2, 3, 4, 7)])

    def test_preflight_refuses_without_serializing_or_rescanning(self):
        with patch.object(hardware, "snapshot"), patch.object(hardware, "safety", return_value=None), \
                patch.object(hardware, "active_processes", return_value=[{"pid": 73011}]) as check:
            with self.assertRaisesRegex(RuntimeError, "^Bestaande inference/benchmark/download actief[.]$"):
                hardware.preflight(None, {})
            check.assert_called_once()

    def test_blocked_run_and_plan_persist_only_a_flag(self):
        for mode, conflict in (("quick", True), ("plan-only", True), ("plan-only", False)):
            with self.subTest(mode=mode, conflict=conflict), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                output = root / "runs"
                matches = [{"pid": 73011, "command": ["fixture-only"]}] if conflict else []
                args = ["autotune", mode, "--output", str(output), "--no-dashboard"]
                with patch("sys.argv", args), patch.object(Path, "home", return_value=root), \
                        patch.object(autotune.os, "geteuid", return_value=1, create=True), \
                        patch.object(autotune, "model_roots", return_value=[]), \
                        patch.object(autotune, "discover", return_value=([], [])), \
                        patch.object(autotune, "path_server", return_value=Path("fixture")), \
                        patch.object(autotune, "topology", return_value={}), \
                        patch.object(autotune, "snapshot", return_value={}), \
                        patch.object(autotune, "platform_inventory", return_value={}), \
                        patch.object(autotune, "active_processes", return_value=matches), \
                        patch.object(autotune, "safety", return_value=None), \
                        patch.object(autotune, "probe", side_effect=RuntimeError("fixture stop")) as probe, \
                        patch.object(autotune, "note") as note:
                    self.assertEqual(autotune.main(), 2)
                self.assertEqual(probe.call_count, int(mode == "plan-only"))
                run, = output.iterdir()
                manifest = json.loads((run / "manifest.json").read_text())
                self.assertIs(manifest["active_processes"], conflict)
                if mode == "quick":
                    self.assertIn("actief", manifest["reason"])
                    self.assertNotIn("73011", manifest["reason"])
                self.assertNotIn("fixture-only", str(note.call_args_list))
                for artifact in run.iterdir():
                    self.assertNotIn(b"fixture-only", artifact.read_bytes())
