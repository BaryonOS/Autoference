"""Synthetic privacy counterexamples; no participant data or privacy guarantee."""
from collections import Counter
import hashlib
import json
import unittest


# Fabricated technical feature tuples, not actual machines or independent users.
PROFILES = (
    ("isa-a", 8, 32, "integrated", "runtime-a"),
    ("isa-a", 8, 32, "integrated", "runtime-a"),
    ("isa-a", 8, 32, "discrete", "runtime-b"),
    ("isa-a", 16, 64, "discrete", "runtime-a"),
    ("isa-b", 8, 32, "integrated", "runtime-a"),
    ("isa-b", 16, 64, "discrete", "runtime-b"),
    ("isa-b", 16, 64, "discrete", "runtime-b"),
    ("isa-b", 16, 64, "integrated", "runtime-b"),
)


class SyntheticLinkabilityCounterexamples(unittest.TestCase):
    def test_common_marginals_do_not_prevent_unique_joint_profile(self):
        for column in zip(*PROFILES):
            self.assertGreaterEqual(min(Counter(column).values()), 3)
        classes = Counter(PROFILES)
        self.assertEqual(len(classes), 6)
        self.assertEqual(sum(count == 1 for count in classes.values()), 4)
        self.assertEqual(classes[PROFILES[2]], 1)

    def test_content_digest_is_a_linkable_reference_not_anonymization(self):
        def digest(profile):
            return hashlib.sha256(
                json.dumps(profile, separators=(",", ":")).encode("ascii")
            ).hexdigest()

        digests = Counter(map(digest, PROFILES))
        self.assertEqual(sorted(digests.values()), sorted(Counter(PROFILES).values()))
        self.assertEqual(digest(PROFILES[0]), digest(PROFILES[1]))
        self.assertEqual(digests[digest(PROFILES[2])], 1)
        # Repeated identical descriptors need not mean independent devices.

    def test_overlapping_aggregates_can_reveal_single_measurement(self):
        values = (10, 20, 30, 40)
        broad = (len(values), sum(values))
        narrower = (len(values[:-1]), sum(values[:-1]))
        # Three is illustrative only, not a proposed privacy threshold.
        self.assertGreaterEqual(min(broad[0], narrower[0]), 3)
        self.assertEqual(broad[0] - narrower[0], 1)
        self.assertEqual(broad[1] - narrower[1], 40)

    def test_coarsening_must_not_silently_pool_incompatible_science(self):
        # Fabricated rows share a broad CPU class but not a comparable metric.
        rows = (
            ("cpu-class-a", "protocol-a", "prefill", "tokens/s"),
            ("cpu-class-a", "protocol-a", "decode", "tokens/s"),
            ("cpu-class-a", "protocol-b", "latency", "ns"),
        )
        self.assertEqual(len({row[0] for row in rows}), 1)
        self.assertEqual(len({row[1:] for row in rows}), 3)
        # Withholding an export is preferable to treating these as one stratum.
        # This is a counterexample, not a privacy projector or scientific validator.


if __name__ == "__main__":
    unittest.main()
