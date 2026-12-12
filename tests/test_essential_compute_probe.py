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

    def test_status_requires_the_definition_of_the_matching_term(self):
        term, value = "description term", "description value"
        label = "Google TPU / XLA"
        for entries, expected in [
            ([(term, label + " File found")], True),
            ([(term, label), (value, "File found")], True),
            ([(term, label), (value, "Unknown"), (term, "CUDA ABI File found")], False),
            ([(term, "Other " + label + " File found")], False),
            ([(term, label), (term, "CUDA ABI File found")], False),
            ([(term, label), (term, "CUDA ABI"), (value, "File found")], False),
            ([(term, label), (term, "File found")], False),
            ([(term, label), ("paragraph", "File found")], False),
            ([(term, label), (value, ""), (term, "CUDA ABI"), (value, "File found")], False),
        ]:
            parent = Mock(childCount=len(entries))
            parent.getRoleName.return_value = "description list"
            nodes = []
            for role, text in entries:
                node = Mock()
                node.getRoleName.return_value = role
                node.name = text
                nodes.append(node)
            parent.getChildAtIndex.side_effect = nodes.__getitem__
            with self.subTest(entries=entries), patch.object(probe, "root", return_value=True), \
                    patch.object(probe, "nodes", return_value=[parent, *nodes]), \
                    patch.object(probe, "content", side_effect=lambda n: (n.name,) if n.name else ()), \
                    patch.object(probe, "wait_for", side_effect=lambda _, observe: self.assertEqual(observe(), expected)):
                probe.file_status(label, "File found")
