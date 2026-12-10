"""Independent integer oracle and source-pin readback for the scalar CPU fixture."""

import json
from pathlib import Path
import unittest

from research_campaign import digest


ROOT = Path(__file__).resolve().parents[1]
PLAN = "research/protocols/scalar-cpu-plan-candidate-v1.json"
PROTOCOL = "research/protocols/scalar-cpu-measurement-protocol-candidate-v1.json"
VECTOR = "native/core/tests/fixtures/w04_1_scalar_cpu_execution.json"
MODULUS = 2 ** 64


def load(relative_path):
    return json.loads((ROOT / relative_path).read_text(encoding="utf-8"))


def integer_transform(value):
    value = ((value ^ (value >> 30)) * 0xBF58476D1CE4E5B9) % MODULUS
    value = ((value ^ (value >> 27)) * 0x94D049BB133111EB) % MODULUS
    return value ^ (value >> 31)


class ScalarCpuExecutionTests(unittest.TestCase):
    def test_exact_published_plan_protocol_and_scenario(self):
        vector, plan_document, protocol_document = (load(path) for path in (VECTOR, PLAN, PROTOCOL))
        plan = plan_document["plan"]
        protocol = protocol_document["protocol"]
        scenario = plan_document["scenario"]
        self.assertEqual(vector["schema"], "w-scalar-cpu-execution-conformance-v1")
        self.assertEqual(vector["kind"], "software-fixture")
        self.assertEqual(scenario["environment_intent"], vector["kind"])
        self.assertEqual(vector["plan_sha256"], digest(plan))
        self.assertEqual(vector["protocol_sha256"], digest(protocol))
        self.assertEqual(plan_document["fixture_measurement_protocol"]["sha256"], digest(protocol))
        self.assertEqual(plan["entries"], [vector["member"]])
        self.assertEqual(protocol["plan"]["member"], vector["member"])
        self.assertEqual(protocol["plan"]["sha256"], digest(plan))
        self.assertEqual(vector["member"], {
            "purpose": "exploration", "ordinal": 0, "scenario_sha256": digest(scenario),
        })

    def test_all_generated_units_match_independent_integer_transform(self):
        vector = load(VECTOR)
        scenario = load(PLAN)["scenario"]
        protocol = load(PROTOCOL)["protocol"]
        phase_index = 0
        phase = scenario["phases"][phase_index]
        self.assertEqual((phase["workload"], phase["generator_version"]), ("cpu-integer", 1))
        tag = (scenario["replicate"] << 32) | phase_index
        phase_seed = integer_transform(((int(scenario["seed"]) + 0x9E3779B97F4A7C15) % MODULUS) ^ tag)
        ordinals = range(phase["max_units"])
        self.assertEqual(protocol["verified_work"]["required_ordinals_in_order"], list(ordinals))
        expected = []
        for ordinal in ordinals:
            operand = integer_transform((phase_seed + ordinal) % MODULUS)
            expected.append({"ordinal": ordinal, "operand": str(operand),
                             "output": str(integer_transform(operand))})
        self.assertEqual(vector["work"], expected)
