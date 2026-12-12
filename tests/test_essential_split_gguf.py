"""Verify the synthetic desktop split against the independent Python reader."""
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest.mock import Mock, patch

from gguf import model_info

with patch.dict(sys.modules, pyatspi=Mock()):
    from tools.essential_native_onboarding_probe import split_fixture_part


class EssentialSplit(unittest.TestCase):
    def test_pinned_split_shape_matches_native_observation_vector(self):
        with tempfile.TemporaryDirectory() as directory:
            first, second = [Path(directory) / f"fixture-{n:05d}-of-00002.gguf" for n in (1, 2)]
            first.write_bytes(split_fixture_part(0))
            second.write_bytes(split_fixture_part(1))
            info = model_info(first, time.monotonic() + 10)
            self.assertEqual(info["sha256"], "c605bceeb5f29e75870b1d3754f62be6b36390f05ea210221ead296f344754c9")
            self.assertEqual((info["arch"], info["layers"], info["meta"]["fixture.context_length"]),
                             ("fixture", 1, 524288))
            self.assertEqual(first.stat().st_size + second.stat().st_size, 484)
            second.write_bytes(split_fixture_part(0))
            with self.assertRaises(ValueError):
                model_info(first, time.monotonic() + 10)
