"""Synthetic accessibility nodes on the owned onboarding fixture only."""
import sys
import unittest
from unittest.mock import Mock, patch

with patch.dict(sys.modules, pyatspi=Mock()):
    from tools import essential_native_onboarding_probe as probe


class ComputeProbe(unittest.TestCase):
    def test_summary_focus_ignores_earlier_paragraph(self):
        label = "NPU libraries and frameworks"
        with patch.object(probe, "root", return_value=True), \
                patch.object(probe, "nodes", return_value=[("About " + label,), (label,)]), \
                patch.object(probe, "content", side_effect=lambda n: n), \
                patch.object(probe, "has_state", side_effect=lambda n, _: n == (label,)):
            self.assertTrue(probe.focused(label))
            self.assertFalse(probe.focused("libraries"))

    def test_status_accepts_combined_and_adjacent_values_only(self):
        for nodes, expected in [
            ([("Google TPU / XLA File found",)], True),
            ([("Google TPU / XLA",), ("File found",)], True),
            ([("Google TPU / XLA",), ("Unknown",), ("CUDA ABI File found",)], False),
            ([("Other Google TPU / XLA File found",)], False),
            ([("Google TPU / XLA",), ("CUDA ABI File found",)], False),
        ]:
            with self.subTest(nodes=nodes), patch.object(probe, "root", return_value=True), \
                    patch.object(probe, "nodes", return_value=nodes), \
                    patch.object(probe, "content", side_effect=lambda n: n), \
                    patch.object(probe, "wait_for", side_effect=lambda _, observe: self.assertEqual(observe(), expected)):
                probe.file_status("Google TPU / XLA", "File found")
