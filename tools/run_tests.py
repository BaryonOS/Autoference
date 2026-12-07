#!/usr/bin/env python3
"""Run the preserved suite, recording an explicit skip on unsuitable CPU topology."""
import pathlib
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / 'tests')]

from hardware import topology
from test_autotuner import UnitTests


def main():
    try:
        topology()
    except RuntimeError as exc:
        if str(exc) != 'Minder dan 3 toegankelijke fysieke cores; veilige CPU-reserve ontbreekt.':
            raise
        # Preserve the original positive-path test and runtime safety policy.
        # The separate one-CPU rejection test still runs on every runner.
        UnitTests.test_plan_only_end_to_end = unittest.skip(
            'Positive plan-only path requires at least three accessible physical cores'
        )(UnitTests.test_plan_only_end_to_end)
    suite = unittest.defaultTestLoader.discover(str(ROOT / 'tests'))
    return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1


if __name__ == '__main__':
    sys.exit(main())
