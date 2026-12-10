// Offline C02.2 request-boundary fixture. Never import into a live Worker,
// closed ingestion, storage, training, or recommendation path. The returned
// record is an unverified declaration, not an admission result.
import { boundedBytes, bytes, canonical, exact, isDigest, need, Refusal, sha } from "../closed/contracts.mjs";
import { parseCanonical } from "./contract.mjs";
import { projectScalarCpuFixture } from "./scalar-cpu-fixture.mjs";

const PLAN_SCHEMA = "collective-offline-comparison-plan-fixture-v1";
const MAX_PLAN_REPEATS = 256;
const PURPOSES = ["exploration", "reference", "confirmatory", "drift"];
const scopeLabel = /^[a-z0-9-]{1,64}$/;

function snapshotComparisonPlan(plan) {
  exact(plan, ["schema", "domain", "protocol_sha256", "objective", "entries"]);
  const { domain, protocol_sha256, objective, entries } = plan;
  need(plan.schema === PLAN_SCHEMA && typeof domain === "string" && scopeLabel.test(domain)
    && isDigest(protocol_sha256) && typeof objective === "string" && scopeLabel.test(objective)
    && Array.isArray(entries) && entries.length > 0 && entries.length <= 1 + MAX_PLAN_REPEATS,
  "invalid_preview_comparison_plan");

  const scenarios = new Map();
  for (const entry of entries) {
    exact(entry, ["purpose", "ordinal", "scenario_sha256"]);
    const { purpose, ordinal, scenario_sha256 } = entry;
    need(PURPOSES.includes(purpose) && Number.isSafeInteger(ordinal)
      && (purpose === "exploration" ? ordinal === 0 : ordinal >= 1 && ordinal <= MAX_PLAN_REPEATS)
      && isDigest(scenario_sha256), "invalid_preview_comparison_plan");
    const key = `${purpose}:${ordinal}`;
    need(!scenarios.has(key), "invalid_preview_comparison_plan");
    scenarios.set(key, { purpose, ordinal, scenario_sha256 });
  }
  need(scenarios.has("exploration:0"), "invalid_preview_comparison_plan");
  const canonicalPlan = canonical({
    schema: PLAN_SCHEMA, domain, protocol_sha256, objective, entries: [...scenarios.values()],
  });
  return { domain, protocol_sha256, objective, scenarios, canonicalPlan };
}

function previewLength(request) {
  const encoding = request.headers.get("content-encoding");
  need(encoding === null || encoding.trim().toLowerCase() === "identity",
    "unsupported_preview_encoding", 415);
  return request.headers.get("content-length");
}

async function readPreviewBytes(request, length) {
  let body;
  try {
    body = await boundedBytes(request);
  } catch (error) {
    if (error instanceof Refusal) throw error;
    // Do not surface arbitrary stream exceptions or request content.
    throw new Refusal("invalid_preview_body");
  }
  need(length === null || Number(length) === body.byteLength, "preview_length_mismatch");
  return body;
}

export async function readUnverifiedPreview(request, localFixturePlan) {
  const length = previewLength(request);
  // Snapshot the out-of-band definition before awaiting the request stream.
  const comparison = localFixturePlan === undefined ? null : snapshotComparisonPlan(localFixturePlan);
  const record = parseCanonical(await readPreviewBytes(request, length));
  const { purpose, ordinal, public_scenario_content: reference } = record.attempt;
  if (!comparison && !reference) return record;
  need(comparison, "preview_comparison_plan_required");
  need(reference, "preview_scenario_reference_required");

  const { domain, workload } = record.context;
  need(comparison.domain === domain && comparison.protocol_sha256 === workload.protocol_sha256
    && comparison.objective === workload.objective, "preview_comparison_plan_scope_mismatch");
  need(await sha(comparison.canonicalPlan) === workload.scenario_sha256,
    "preview_comparison_plan_digest_mismatch");
  need(comparison.scenarios.get(`${purpose}:${ordinal}`)?.scenario_sha256 === reference.sha256,
    "preview_attempt_not_in_comparison_plan");
  return record;
}

// The projection is definition-derived. No request field confers approval or
// supplies any value returned to the caller.
export async function readOfflineScalarCpuFixture(request) {
  const received = await readPreviewBytes(request, previewLength(request));
  const projection = await projectScalarCpuFixture();
  const expected = bytes(canonical(projection));
  need(received.length === expected.length
    && received.every((octet, index) => octet === expected[index]),
  "offline_scalar_cpu_fixture_mismatch");
  return projection;
}
