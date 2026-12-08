"""Offline S04.1 fixture: the checked-in development declaration stays inert.

This is not a deployment validator or a readback of live Cloudflare settings.
An authorized future configuration change requires independent review of this
fixture; do not make an active declaration pass by adding permissive defaults.
"""
import copy
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
CONTRACT = ROOT / "collective/cloudflare/deployment-contract.json"
NAME = "autoference-collective-dev"

# bool as a type denotes an observation/evidence flag, not authorization.
# Its value may change after separately verified readback, not because CI passed.
INERT = {
    "schema": "autoference-cloudflare-staging-v1",
    "environment": "development",
    "worker": {
        "name": NAME, "entrypoint": "worker.mjs", "compatibility_date": str,
        "workers_dev": False, "previews_enabled": False, "routes": [],
        "custom_domains": [], "schedules": [], "logpush": False,
        "observability_enabled": False, "research_collection_enabled": False,
    },
    "bindings": {
        "RESEARCH_DB": {
            "type": "d1", "name": NAME, "jurisdiction": "eu",
            "read_replication": "disabled",
        },
        "RESEARCH_QUEUE": {
            "type": "queue", "name": NAME, "jurisdiction": "eu",
            "message_retention_seconds": 3600, "consumer_enabled": False,
        },
        "RESEARCH_ARCHIVE": {
            "type": "r2_bucket", "bucket_name": NAME, "jurisdiction": "eu",
        },
    },
    "archive": {
        "type": "r2", "name": NAME, "jurisdiction": "eu", "public_access": False,
        "provisioned": bool, "binding_verified": bool,
        "bucket_settings_verified": bool, "storage_class": "Standard",
    },
    "spending": {
        "paid_upgrade_authorized": False, "public_requests_authorized": False,
        "scheduled_processing_authorized": False, "account_billing_verified": bool,
    },
    "empirical_ingestion_enabled": False,
}


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("Duplicate declaration key")
        result[key] = value
    return result


def require_inert(value, expected=INERT):
    """Refuse unknown/missing keys, non-exact types and non-inert settings."""
    if expected is bool or expected is str:
        if type(value) is not expected:
            raise ValueError("Invalid declaration evidence/type")
    elif isinstance(expected, dict):
        if type(value) is not dict or set(value) != set(expected):
            raise ValueError("Unknown or missing declaration field")
        for key, child in expected.items():
            require_inert(value[key], child)
    elif type(value) is not type(expected) or value != expected:
        raise ValueError("Non-inert declaration")


class InertStagingContractTests(unittest.TestCase):
    def setUp(self):
        self.declaration = json.loads(CONTRACT.read_text(encoding="utf-8"),
                                      object_pairs_hook=unique_object)

    def test_checked_in_development_declaration(self):
        require_inert(self.declaration)

    def test_activation_flags_cannot_be_enabled_or_retyped(self):
        paths = [
            ("worker", key) for key in ("workers_dev", "previews_enabled",
                "logpush", "observability_enabled", "research_collection_enabled")
        ] + [
            ("spending", key) for key in ("paid_upgrade_authorized",
                "public_requests_authorized", "scheduled_processing_authorized")
        ] + [("bindings", "RESEARCH_QUEUE", "consumer_enabled"),
             ("archive", "public_access"), ("empirical_ingestion_enabled",)]
        for path in paths:
            for replacement in (True, 0, "false", None):
                with self.subTest(path=path, replacement=replacement):
                    row = copy.deepcopy(self.declaration)
                    parent = row
                    for part in path[:-1]:
                        parent = parent[part]
                    parent[path[-1]] = replacement
                    with self.assertRaises(ValueError):
                        require_inert(row)

    def test_routes_unknown_fields_and_cross_resource_refs_refuse(self):
        cases = [
            (("worker", "routes"), ["synthetic-route"]),
            (("worker", "schedules"), ["synthetic-schedule"]),
            (("worker", "custom_domains"), ["synthetic.invalid"]),
            (("worker", "entrypoint"), "closed/staging-worker.mjs"),
            (("worker", "secret"), "fabricated-placeholder"),
            (("bindings", "RESEARCH_DB", "jurisdiction"), "unknown"),
            (("bindings", "RESEARCH_DB", "read_replication"), "enabled"),
            (("bindings", "RESEARCH_QUEUE", "message_retention_seconds"), 7200),
            (("bindings", "RESEARCH_ARCHIVE", "bucket_name"), "another-fixture"),
        ]
        for path, replacement in cases:
            with self.subTest(path=path):
                row = copy.deepcopy(self.declaration)
                parent = row
                for part in path[:-1]:
                    parent = parent[part]
                parent[path[-1]] = replacement
                with self.assertRaises(ValueError):
                    require_inert(row)

    def test_missing_and_duplicate_keys_refuse(self):
        row = copy.deepcopy(self.declaration)
        del row["spending"]["public_requests_authorized"]
        with self.assertRaises(ValueError):
            require_inert(row)
        with self.assertRaises(ValueError):
            json.loads('{"worker":{"workers_dev":true,"workers_dev":false}}',
                       object_pairs_hook=unique_object)

    def test_readback_flags_never_grant_activation(self):
        row = copy.deepcopy(self.declaration)
        for key in ("provisioned", "binding_verified", "bucket_settings_verified"):
            row["archive"][key] = True
        row["spending"]["account_billing_verified"] = True
        require_inert(row)
        row["empirical_ingestion_enabled"] = True
        with self.assertRaises(ValueError):
            require_inert(row)


if __name__ == "__main__":
    unittest.main()
