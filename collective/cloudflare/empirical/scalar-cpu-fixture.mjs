import publishedPlan from "../../../research/protocols/scalar-cpu-plan-candidate-v1.json" with {type: "json"};
import publishedProtocol from "../../../research/protocols/scalar-cpu-measurement-protocol-candidate-v1.json" with {type: "json"};
import { canonical, hash, need } from "../closed/contracts.mjs";

const SCHEMA = "collective-offline-scalar-cpu-fixture-v1";
const ENVIRONMENT = "software-fixture";

// W/F publication #290 pins these reviewed sources and canonical digests.
// Request data and artifact labels cannot set these pins.
const PINS = {
  plan: {
    path: "research/protocols/scalar-cpu-plan-candidate-v1.json",
    source_commit: "84853343385f8a4de20cf22810ae833d87edb275",
    schema: "w-scalar-cpu-plan-candidate-v1",
    sha256: "5dd022d1f89db40de8ee7e64e643f65dba67f783145f32f454f3e931110f38d0",
  },
  protocol: {
    path: "research/protocols/scalar-cpu-measurement-protocol-candidate-v1.json",
    source_commit: "92d4c7b13d72c4df2d8e950faf4ca74ced1fa492",
    schema: "w-scalar-cpu-measurement-protocol-candidate-v1",
    sha256: "54cc9387e0c97278bef32cf9552a3424c2badc4ed888e16575bb105bfb837d78",
  },
  attempt: {
    purpose: "exploration",
    ordinal: 0,
    scenario_sha256: "80e1c9f230decf88c7e436517079d1cfa202a3e17721bd50288aa718b19ae9f4",
  },
};

export async function projectScalarCpuFixture(planSource = publishedPlan, protocolSource = publishedProtocol) {
  const { plan, scenario, fixture_measurement_protocol: protocolReference } = planSource;
  const { protocol } = protocolSource;
  const { plan: planPin, protocol: protocolPin } = PINS;
  const { purpose, ordinal, scenario_sha256 } = PINS.attempt;
  const attempt = { purpose, ordinal, scenario_sha256 };
  const expectedPlanDigest = planPin.sha256;
  const expectedProtocolDigest = protocolPin.sha256;
  const planReference = { ...planPin, member: attempt };

  need(plan?.schema === planPin.schema && protocol?.schema === protocolPin.schema
    && scenario?.schema === "workload-scenario-content-v1"
    && planSource.plan_sha256 === expectedPlanDigest
    && protocolSource.protocol_sha256 === expectedProtocolDigest,
    "offline_scalar_cpu_definition_mismatch");
  const expectedProtocolReference = { ...protocolPin, scope: "software-fixture-only" };
  need(protocolReference && protocol.plan
    && canonical(protocolReference) === canonical(expectedProtocolReference)
    && canonical(protocol.plan) === canonical(planReference),
    "offline_scalar_cpu_definition_mismatch");

  const { environment_intent: environment, phases } = scenario;
  const { workers, working_set_bytes } = phases?.[0] ?? {};
  need(environment === ENVIRONMENT && plan.domain === "cpu-compute"
    && Array.isArray(phases) && phases.length === 1 && workers === 1 && working_set_bytes === "0"
    && plan.effective_parameter_domain
    && canonical(plan.effective_parameter_domain) === canonical({ workers: [1] })
    && plan.entries && canonical(plan.entries) === canonical([attempt]),
  "offline_scalar_cpu_scope_mismatch");

  const [planDigest, protocolDigest, scenarioDigest] = await Promise.all([
    hash(plan), hash(protocol), hash(scenario),
  ]);
  need(planDigest === expectedPlanDigest && protocolDigest === expectedProtocolDigest
    && scenarioDigest === scenario_sha256, "offline_scalar_cpu_definition_mismatch");

  return {
    schema: SCHEMA,
    environment,
    plan_sha256: planDigest,
    protocol_sha256: protocolDigest,
    attempt,
    parameters: { workers },
  };
}
