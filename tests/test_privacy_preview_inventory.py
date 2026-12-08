"""Review-only field inventory coverage of existing fabricated C02.1 examples.

No actual participant data, native projection, admission, transport or privacy
guarantee. The contract owner tests structural validity independently.
"""
import copy
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
INVENTORY = ROOT / "docs/architecture/security-empirical-preview-inventory.json"
VECTORS = ROOT / "collective/cloudflare/empirical/vectors.json"
CASES = ROOT / "collective/cloudflare/empirical/validation-cases.json"


def object_paths(value, prefix=""):
    """Exact object paths; arrays remain a field, never an arbitrary wildcard."""
    if isinstance(value, dict):
        for key, child in value.items():
            path = f"{prefix}.{key}" if prefix else key
            yield path
            yield from object_paths(child, path)


def accepted_examples(vectors, cases):
    # 'accepted' means expected structurally valid synthetic wire shape only.
    for vector in vectors:
        yield vector["record"]
    for case in cases:
        if not case["accepted"]:
            continue
        row = copy.deepcopy(vectors[case["base"]]["record"])
        for path, value in case["set"].items():
            parts = path.split(".")
            parent = row
            for part in parts[:-1]:
                parent = parent[part]
            parent[parts[-1]] = value
        for path in case["remove"]:
            parts = path.split(".")
            parent = row
            for part in parts[:-1]:
                parent = parent[part]
            del parent[parts[-1]]
        yield row


class PreviewPrivacyInventoryTests(unittest.TestCase):
    def setUp(self):
        self.inventory = json.loads(INVENTORY.read_text(encoding="utf-8"))
        self.vectors = json.loads(VECTORS.read_text(encoding="utf-8"))
        self.cases = json.loads(CASES.read_text(encoding="utf-8"))

    def test_inventory_remains_unapproved_and_exact(self):
        self.assertEqual(self.inventory["schema"], "privacy-review-inventory-v1")
        self.assertEqual(self.inventory["preview_schema"], "collective-empirical-preview-v1")
        self.assertEqual(self.inventory["status"], "unapproved_review_only")
        self.assertIs(self.inventory["transmission_authorized"], False)
        groups = self.inventory["groups"]
        self.assertEqual(len({g["id"] for g in groups}), len(groups))
        paths = [path for group in groups for path in group["paths"]]
        self.assertEqual(len(paths), len(set(paths)))
        self.assertTrue(all(g["purpose"] and g["paths"] for g in groups))
        for path in paths:
            self.assertRegex(path, r"^[a-z_]+(?:\.[a-z_][a-z0-9_]*)*$")

    def test_all_structurally_valid_synthetic_fields_are_classified(self):
        self.assertIs(self.vectors["synthetic_contract_vectors_only"], True)
        self.assertEqual(self.cases["kind"], "synthetic-empirical-preview-validation-cases-v1")
        declared = {p for g in self.inventory["groups"] for p in g["paths"]}
        observed = set()
        for row in accepted_examples(self.vectors["vectors"], self.cases["cases"]):
            self.assertEqual(row["schema"], self.inventory["preview_schema"])
            observed.update(object_paths(row))
        self.assertEqual(declared, observed,
                         "Review changed/removed fields and add contract coverage; do not auto-approve.")

    def test_prohibited_example_fields_are_not_inventoried(self):
        declared = {p for g in self.inventory["groups"] for p in g["paths"]}
        for path in ("context.hardware.device_id", "context.hardware.serial",
                     "context.inference.prompt", "attempt.raw_log", "attempt.ip",
                     "attempt.private_path", "context.user_activity"):
            self.assertNotIn(path, declared)
        # A known field name or syntactically valid digest is NOT privacy
        # approval: the reviewed projection must independently resolve origin.


if __name__ == "__main__":
    unittest.main()
