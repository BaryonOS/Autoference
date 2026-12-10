import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { boundedJson, canonical, bytes, hash, LIMITS } from "../closed/contracts.mjs";
import { identity } from "./contract.mjs";
import { readOfflineScalarCpuFixture, readUnverifiedPreview } from "./request-preview.mjs";
import { projectScalarCpuFixture } from "./scalar-cpu-fixture.mjs";

const data = JSON.parse(await readFile(new URL("./vectors.json", import.meta.url), "utf8"));
const comparison = JSON.parse(await readFile(new URL("./comparison-plan-vector.json", import.meta.url), "utf8"));
const vector = data.vectors[0];
const raw = canonical(vector.record);
const wire = bytes(raw);
const headers = extra => new Headers({"content-type": "application/json", ...extra});
const request = (body, extra = {}) => new Request("https://example.invalid/offline", {
  method: "POST", headers: headers(extra), body, duplex: "half",
});
const rejects = (req, code) => assert.rejects(readUnverifiedPreview(req), {code});
const rowRequest = row => request(bytes(canonical(row)));

const scalarFixture = {
  schema: "collective-offline-scalar-cpu-fixture-v1",
  environment: "software-fixture",
  plan_sha256: "5dd022d1f89db40de8ee7e64e643f65dba67f783145f32f454f3e931110f38d0",
  protocol_sha256: "54cc9387e0c97278bef32cf9552a3424c2badc4ed888e16575bb105bfb837d78",
  attempt: {
    purpose: "exploration",
    ordinal: 0,
    scenario_sha256: "80e1c9f230decf88c7e436517079d1cfa202a3e17721bd50288aa718b19ae9f4",
  },
  parameters: {workers: 1},
};

test("offline scalar CPU reader accepts the exact approved projection across chunks", async () => {
  const wire = bytes(canonical(scalarFixture));
  const body = new ReadableStream({
    start(controller) {
      controller.enqueue(wire.slice(0, 31));
      controller.enqueue(wire.slice(31));
      controller.close();
    },
  });
  const parsed = await readOfflineScalarCpuFixture(
    request(body, {"content-length": String(wire.byteLength)}),
  );
  assert.deepEqual(parsed, scalarFixture);
  assert.equal(body.locked, false);
  await rejects(rowRequest(scalarFixture), "unknown_or_missing_field");
});

test("offline scalar CPU reader refuses substitutions and execution information", async () => {
  for (const changes of [
    {schema: "collective-empirical-preview-v1"},
    {environment: "bare-metal"}, {environment: "virtual-machine"},
    {plan_sha256: "a".repeat(64)}, {protocol_sha256: "b".repeat(64)},
    {attempt: {...scalarFixture.attempt, ordinal: 1}},
    {attempt: {...scalarFixture.attempt, purpose: "confirmatory"}},
    {attempt: {...scalarFixture.attempt, scenario_sha256: "c".repeat(64)}},
    {parameters: {}}, {parameters: {workers: 2}}, {parameters: {workers: 1, working_set_kib: 0}},
    {rate: 2_000_000}, {elapsed_ns: 1_000_000}, {host: "synthetic"}, {authorization: "synthetic"},
    {attempt: {...scalarFixture.attempt, disposition: "complete"}},
  ]) {
    await assert.rejects(readOfflineScalarCpuFixture(rowRequest({...scalarFixture, ...changes})),
      {code: "offline_scalar_cpu_fixture_mismatch"});
  }
  await assert.rejects(readOfflineScalarCpuFixture(rowRequest(vector.record)),
    {code: "offline_scalar_cpu_fixture_mismatch"});
});

test("offline scalar CPU reader shares the bounded canonical request boundary", async () => {
  const wire = bytes(canonical(scalarFixture));
  await assert.rejects(readOfflineScalarCpuFixture(request(wire, {"content-encoding": "gzip"})),
    {code: "unsupported_preview_encoding"});
  await assert.rejects(readOfflineScalarCpuFixture(request(wire, {"content-length": "1"})),
    {code: "preview_length_mismatch"});
  await assert.rejects(readOfflineScalarCpuFixture(request(new Uint8Array(LIMITS.requestBytes + 1))),
    {code: "body_too_large"});
  await assert.rejects(readOfflineScalarCpuFixture(request(bytes(" " + canonical(scalarFixture)))),
    {code: "offline_scalar_cpu_fixture_mismatch"});
});

test("the published definition resolver refuses altered source links and canonical objects", async () => {
  const plan = JSON.parse(await readFile(new URL(
    "../../../research/protocols/scalar-cpu-plan-candidate-v1.json", import.meta.url,
  ), "utf8"));
  const protocol = JSON.parse(await readFile(new URL(
    "../../../research/protocols/scalar-cpu-measurement-protocol-candidate-v1.json", import.meta.url,
  ), "utf8"));

  for (const edit of [
    ({plan}) => delete plan.fixture_measurement_protocol,
    ({plan}) => { plan.fixture_measurement_protocol.source_commit = "f".repeat(40); },
    ({plan}) => { plan.plan.metric.unit = "elapsed_seconds"; },
    ({plan}) => { plan.scenario.phases[0].max_units = 1; },
    ({protocol}) => { protocol.protocol.plan.member.ordinal = 1; },
    ({protocol}) => { protocol.protocol.rate.rounding = "ceil"; },
  ]) {
    const changedPlan = structuredClone(plan);
    const changedProtocol = structuredClone(protocol);
    edit({plan: changedPlan, protocol: changedProtocol});
    // A wrapper label is no substitute for the independent pins.
    changedPlan.review_state = "approved";
    changedProtocol.review_state = "approved";
    await assert.rejects(projectScalarCpuFixture(changedPlan, changedProtocol),
      {code: "offline_scalar_cpu_definition_mismatch"});
  }

  const changedScope = structuredClone(plan);
  changedScope.scenario.phases[0].workers = 2;
  await assert.rejects(projectScalarCpuFixture(changedScope, protocol),
    {code: "offline_scalar_cpu_scope_mismatch"});
});

function scheduledRecord(entry = comparison.plan.entries[0]) {
  const row = structuredClone(vector.record);
  row.context.workload.scenario_sha256 = comparison.plan_sha256;
  Object.assign(row.attempt, {
    purpose: entry.purpose, ordinal: entry.ordinal,
    public_scenario_content: {schema: "workload-scenario-content-v1", sha256: entry.scenario_sha256},
  });
  return row;
}

test("offline comparison plan binds scheduled attempts without changing cell identity", async () => {
  assert.equal(comparison.synthetic_contract_vector_only, true);
  assert.equal(await hash(comparison.plan), comparison.plan_sha256);
  const identities = [];
  for (const entry of comparison.plan.entries) {
    const row = scheduledRecord(entry);
    const parsed = await readUnverifiedPreview(rowRequest(row), comparison.plan);
    assert.deepEqual(parsed, row);
    identities.push(await identity(parsed));
  }
  assert.equal(new Set(identities.map(i => i.context)).size, 1);
  assert.equal(new Set(identities.map(i => i.cell)).size, 1);
  assert.equal(new Set(identities.map(i => i.record)).size, comparison.plan.entries.length);
});

test("offline ingress refuses unresolved plans and unscheduled attempts", async () => {
  const reference = scheduledRecord(comparison.plan.entries[1]);
  await rejects(rowRequest(reference), "preview_comparison_plan_required");
  await assert.rejects(readUnverifiedPreview(rowRequest(vector.record), comparison.plan),
    {code: "preview_scenario_reference_required"});
  const reordered = {...comparison.plan, entries: [...comparison.plan.entries].reverse()};
  await assert.rejects(readUnverifiedPreview(rowRequest(reference), reordered),
    {code: "preview_comparison_plan_digest_mismatch"});
  for (const changes of [{purpose: "confirmatory"}, {ordinal: 2}, {
    public_scenario_content: {...reference.attempt.public_scenario_content, sha256: "f".repeat(64)},
  }]) {
    const row = {...reference, attempt: {...reference.attempt, ...changes}};
    await assert.rejects(readUnverifiedPreview(rowRequest(row), comparison.plan),
      {code: "preview_attempt_not_in_comparison_plan"});
  }
  for (const changes of [
    {domain: "ai-inference"}, {objective: "inference-decode-max-v1"}, {protocol_sha256: "f".repeat(64)},
  ]) {
    const plan = {...comparison.plan, ...changes};
    const row = structuredClone(reference);
    row.context.workload.scenario_sha256 = await hash(plan);
    await assert.rejects(readUnverifiedPreview(rowRequest(row), plan),
      {code: "preview_comparison_plan_scope_mismatch"});
  }
});

test("offline ingress snapshots the local plan before reading the body", async () => {
  const row = scheduledRecord();
  const plan = structuredClone(comparison.plan);
  const pending = readUnverifiedPreview(rowRequest(row), plan);
  plan.entries[0].scenario_sha256 = "f".repeat(64);
  assert.deepEqual(await pending, row);
  await assert.rejects(readUnverifiedPreview(rowRequest(row), plan),
    {code: "preview_comparison_plan_digest_mismatch"});
});

test("offline comparison digest must bind the same coordinates used for membership", async () => {
  const plan = structuredClone(comparison.plan);
  Object.defineProperty(plan, "entries", {enumerable: false});
  const row = scheduledRecord();
  row.context.workload.scenario_sha256 = await hash(plan);
  await assert.rejects(readUnverifiedPreview(rowRequest(row), plan),
    {code: "preview_comparison_plan_digest_mismatch"});
});

test("offline ingress refuses malformed and ambiguous local comparison plans", async () => {
  const [exploration, reference] = comparison.plan.entries;
  const row = scheduledRecord();
  for (const entries of [
    [], [reference], [exploration, {...reference, ordinal: 257}],
    [exploration, {...reference, purpose: "unknown"}],
    [exploration, reference, {...reference, scenario_sha256: exploration.scenario_sha256}],
    Array.from({length: 258}, () => exploration),
  ]) {
    await assert.rejects(readUnverifiedPreview(rowRequest(row), {...comparison.plan, entries}),
      {code: "invalid_preview_comparison_plan"});
  }
  await assert.rejects(readUnverifiedPreview(rowRequest(row), {...comparison.plan, schema: "unknown"}),
    {code: "invalid_preview_comparison_plan"});
  await assert.rejects(readUnverifiedPreview(rowRequest(row), {
    ...comparison.plan, entries: [exploration, {...reference, seed: "1"}],
  }), {code: "unknown_or_missing_field"});
});

test("bounded ingress preserves canonical bytes and existing identity across chunks", async () => {
  for (const extra of [{}, {"content-length": String(wire.byteLength)},
    {"content-encoding": "identity"}]) {
    const body = new ReadableStream({
      start(c) {
        c.enqueue(wire.slice(0, 7)); c.enqueue(new Uint8Array());
        c.enqueue(wire.slice(7)); c.close();
      },
    });
    const parsed = await readUnverifiedPreview(request(body, extra));
    assert.deepEqual(parsed, vector.record);
    assert.deepEqual(await identity(parsed), vector.expected);
    assert.equal(body.locked, false);
  }
});

test("bounded ingress rejects invalid framing and media without granting authority", async () => {
  await rejects(request(wire, {"content-type": "text/plain"}), "json_required");
  await rejects(request(wire, {"content-encoding": "gzip"}), "unsupported_preview_encoding");
  await rejects(request(wire, {"content-length": "bad"}), "body_too_large");
  await rejects(request(wire, {"content-length": String(LIMITS.requestBytes + 1)}), "body_too_large");
  for (const length of [0, wire.byteLength - 1, wire.byteLength + 1]) {
    await rejects(request(wire, {"content-length": String(length)}), "preview_length_mismatch");
  }
  await rejects(request(null), "body_required");
  await rejects(request(new Uint8Array()), "invalid_preview_size");
});

test("byte boundary rejects ambiguous lexical forms and non-Autoference claims", async () => {
  for (const invalid of [
    " " + raw, raw + "\n",
    raw.replace('"workers":4', '"workers":4.0'),
    raw.replace('"workers":4', '"workers":4,"workers":4'),
  ]) {
    assert.notEqual(invalid, raw);
    await rejects(request(bytes(invalid)), "noncanonical_preview");
  }
  await rejects(request(bytes("\uFEFF" + raw)), "invalid_json");
  await rejects(request(new Uint8Array([0xff])), "invalid_json");
  await rejects(request(bytes("{")), "invalid_json");
  for (const source of ["predecessor", "generated_fixture", "external"]) {
    const row = structuredClone(vector.record);
    row.source = source;
    await assert.rejects(readUnverifiedPreview(request(bytes(canonical(row)))));
  }
});

test("oversized and failed streams release their readers without exposing data", async () => {
  let cancelled = false;
  const oversized = new ReadableStream({
    start(c) {
      c.enqueue(new Uint8Array(LIMITS.requestBytes));
      c.enqueue(new Uint8Array([1]));
    },
    cancel() { cancelled = true; },
  });
  // A direct fixture Request-like port makes reader ownership observable.
  await rejects({headers: headers(), body: oversized}, "body_too_large");
  assert.equal(cancelled, true);
  assert.equal(oversized.locked, false);
  const malformed = new ReadableStream({start(c) {c.enqueue("not bytes");}});
  await rejects({headers: headers(), body: malformed}, "invalid_body_chunk");
  assert.equal(malformed.locked, false);
  const broken = new ReadableStream({start(c) {c.error(new Error("synthetic private detail"));}});
  await assert.rejects(readUnverifiedPreview({headers: headers(), body: broken}), error => {
    assert.equal(error.code, "invalid_preview_body");
    assert.equal(error.message, "invalid_preview_body");
    return true;
  });
  assert.equal(broken.locked, false);
});

test("closed fixture JSON retains existing noncanonical decoding and byte limit", async () => {
  assert.deepEqual(await boundedJson(request(bytes('{"x": 1.0}'))), {x: 1});
  await assert.rejects(boundedJson(request(new Uint8Array(LIMITS.requestBytes + 1))),
    {code: "body_too_large"});
});
