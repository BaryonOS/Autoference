import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { validate, identity, parseCanonical } from "./contract.mjs";
import { canonical } from "../closed/contracts.mjs";

const data = JSON.parse(await readFile(new URL("./vectors.json", import.meta.url), "utf8"));
const cpu = () => structuredClone(data.vectors[0].record);
const ai = () => structuredClone(data.vectors[1].record);
const rejects = (make, mutations) => {
  for (const change of mutations) {
    const row = make();
    change(row);
    assert.throws(() => validate(row));
  }
};

test("offline empirical-format canonical vectors; fabricated test records only", async () => {
  assert.equal(data.synthetic_contract_vectors_only, true);
  for (const vector of data.vectors) {
    assert.deepEqual(await identity(vector.record), vector.expected);
    assert.deepEqual(await identity(JSON.parse(JSON.stringify(vector.record))), vector.expected);
  }
  const reordered = Object.fromEntries(Object.entries(cpu()).reverse());
  assert.deepEqual(await identity(reordered), data.vectors[0].expected);
});

test("context and cell identity distinguish parameters and declared workloads, not attempts", async () => {
  const initial = await identity(cpu());
  const repeat = cpu();
  Object.assign(repeat.attempt, {purpose: "confirmatory", ordinal: 1});
  const repeated = await identity(repeat);
  assert.equal(repeated.context, initial.context);
  assert.equal(repeated.cell, initial.cell);
  assert.notEqual(repeated.record, initial.record);
  const changed = cpu();
  changed.parameters.workers = 8;
  const other = await identity(changed);
  assert.equal(other.context, initial.context);
  assert.notEqual(other.cell, initial.cell);
  changed.context.workload.scenario_sha256 = "9".repeat(64);
  assert.notEqual((await identity(changed)).context, initial.context);
});

test("negative, aborted and unknown outcomes never become zero performance", async () => {
  for (const [status, reason, safety, quality] of [
    ["failed", "execution_error", "unknown", "unknown"],
    ["aborted", "safety_stop", "failed", "unknown"],
    ["rejected", "resource_refusal", "unknown", "unknown"],
    ["unknown", "not_run", "unknown", "unknown"],
  ]) {
    const row = ai();
    Object.assign(row.attempt, {status, reason, safety, quality, metric: null, occupancy: null});
    if (status === "unknown") row.attempt.evidence_sha256 = null;
    assert.equal(validate(row).attempt.status, status);
    assert.equal((await identity(row)).cell, data.vectors[1].expected.cell);
    row.attempt.metric = {unit: "tokens_per_second_milli", value: 0, samples: 1, uncertainty: null};
    assert.throws(() => validate(row));
  }
  const negative = cpu();
  Object.assign(negative.attempt, {status: "unqualified", reason: "quality_failed", quality: "failed"});
  assert.equal(validate(negative).attempt.status, "unqualified");
  const screened = cpu();
  Object.assign(screened.attempt, {status: "screened", quality: "unknown"});
  assert.equal(validate(screened).attempt.status, "screened");
});

test("strict nested allowlist refuses fixture/predecessor, identifiers and unsupported shapes", () => {
  rejects(cpu, [
    r => {r.source = "generated_fixture";}, r => {r.source = "predecessor";},
    r => {r.schema = "collective-hosted-fixture-v1";},
    r => {r.context.hardware.serial = "test";}, r => {r.context.device_id = "test";},
    r => {r.context.workload.prompt = "test";}, r => {r.attempt.raw_log = "test";},
    r => {r.context.environment.hostname = "test";}, r => {r.parameters.command = "test";},
    r => {r.context.hardware.cores = 999999;}, r => {r.parameters.workers = true;},
    r => {r.context.inference = {};}, r => {r.context.domain = "arbitrary";},
    r => {r.attempt.purpose = "confirmatory";}, r => {r.attempt.ordinal = 1;},
    r => {r.attempt.quality = "unknown";}, r => {r.attempt.safety = "failed";},
    r => {r.attempt.status = "__proto__";}, r => {r.attempt.evidence_sha256 = null;},
    r => {r.attempt.metric.value = 0;}, r => {r.attempt.metric.value = 1.5;},
    r => {r.attempt.metric.value = Number.MAX_SAFE_INTEGER + 1;},
    r => {r.attempt.metric.unit = "tokens_per_second_milli";},
  ]);
  rejects(ai, [
    r => {r.context.inference.context_capacity = 4096;},
    r => {r.context.inference.prompt_tokens = 524288;},
    r => {r.context.inference.public_model_sha256 = "/private/model";},
    r => {r.attempt.occupancy.prompt_tokens = 1024;},
    r => {r.parameters.gpu_layers = 0;}, r => {r.parameters.ubatch = 1024;},
    r => {r.context.hardware.accelerator = "none"; r.context.hardware.vram_mib = 0;},
  ]);
});

test("generated policy transition references cannot become OS-wide controls", async () => {
  const transition = () => structuredClone(data.vectors[2].record);
  const initial = await identity(transition());
  const staticBaseline = transition();
  staticBaseline.context.policy.mode = "static";
  staticBaseline.context.policy.definition_sha256 = "9".repeat(64);
  staticBaseline.parameters = {};
  assert.equal(validate(staticBaseline).context.policy.mode, "static");
  assert.notEqual((await identity(staticBaseline)).cell, initial.cell);
  staticBaseline.parameters.sample_interval_ms = 100;
  assert.throws(() => validate(staticBaseline));
  const measuredZero = transition();
  measuredZero.attempt.metric.value = 0;
  assert.equal(validate(measuredZero).attempt.metric.value, 0);
  measuredZero.attempt.status = "aborted";
  measuredZero.attempt.reason = "deadline";
  assert.throws(() => validate(measuredZero));

  rejects(transition, [
    r => {delete r.context.policy;},
    r => {r.context.policy.scope = "persistent-host-policy";},
    r => {r.context.policy.command = "test";},
    r => {r.context.policy.mode = "oracle";},
    r => {r.context.policy.definition_sha256 = "private-path";},
    r => {r.context.workload.objective = "throughput-max-v1";},
    r => {r.attempt.metric.unit = "tokens_per_second_milli";},
    r => {r.parameters.min_residence_ms = 1;},
    r => {r.parameters.sample_interval_ms = 0;},
    r => {r.parameters.hysteresis_milli = 1001;},
    r => {r.context.inference = {};},
    r => {r.context.domain = "cpu-compute";},
    r => {r.parameters.scheduler = "test";},
    r => {r.context.policy.mode = "static";},
  ]);
  rejects(cpu, [r => {r.context.policy = null;}]);
  rejects(ai, [r => {r.context.policy = transition().context.policy;}]);
});

test("canonical byte parser rejects duplicates and ambiguous cross-language number spelling", async () => {
  const encode = text => new TextEncoder().encode(text);
  for (const vector of data.vectors) {
    const row = parseCanonical(encode(canonical(vector.record)));
    assert.deepEqual(row, vector.record);
    assert.deepEqual(await identity(row), vector.expected);
  }
  const raw = canonical(cpu());
  for (const altered of [
    raw.replace('"workers":4', '"workers":4.0'),
    raw.replace('"workers":4', '"workers":4e0'),
    raw.replace('"workers":4', '"workers":4,"workers":4'),
    raw.replace('"ordinal":0', '"ordinal":-0'),
    raw + " ",
    JSON.stringify(cpu()),
    "\uFEFF" + raw,
  ]) {
    assert.notEqual(altered, raw);
    assert.throws(() => parseCanonical(encode(altered)));
  }
  assert.throws(() => parseCanonical(new Uint8Array([0xff])));
  assert.throws(() => parseCanonical(new Uint8Array(4097)));
  assert.throws(() => parseCanonical(raw));
});
