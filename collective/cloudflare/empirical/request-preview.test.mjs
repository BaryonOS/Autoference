import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { boundedJson, canonical, bytes, hash, LIMITS } from "../closed/contracts.mjs";
import { identity } from "./contract.mjs";
import { readUnverifiedPreview } from "./request-preview.mjs";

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
