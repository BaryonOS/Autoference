import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { validate, identity, parseCanonical } from "./contract.mjs";
import { canonical, hash } from "../closed/contracts.mjs";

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
  staticBaseline.parameters = {policy: {
    ...staticBaseline.parameters.policy, mode: "static", definition_sha256: "9".repeat(64),
  }};
  assert.equal(validate(staticBaseline).parameters.policy.mode, "static");
  const staticKey = await identity(staticBaseline);
  assert.equal(staticKey.context, initial.context);
  assert.notEqual(staticKey.cell, initial.cell);
  staticBaseline.parameters.sample_interval_ms = 100;
  assert.throws(() => validate(staticBaseline));
  const measuredZero = transition();
  measuredZero.attempt.metric.value = 0;
  assert.equal(validate(measuredZero).attempt.metric.value, 0);
  measuredZero.attempt.status = "aborted";
  measuredZero.attempt.reason = "deadline";
  assert.throws(() => validate(measuredZero));

  rejects(transition, [
    r => {delete r.parameters.policy;},
    r => {r.parameters.policy.scope = "persistent-host-policy";},
    r => {r.parameters.policy.command = "test";},
    r => {r.parameters.policy.mode = "oracle";},
    r => {r.parameters.policy.definition_sha256 = "private-path";},
    r => {r.context.workload.objective = "throughput-max-v1";},
    r => {r.attempt.metric.unit = "tokens_per_second_milli";},
    r => {r.parameters.min_residence_ms = 1;},
    r => {r.parameters.sample_interval_ms = 0;},
    r => {r.parameters.hysteresis_milli = 1001;},
    r => {r.context.inference = {};},
    r => {r.context.domain = "cpu-compute";},
    r => {r.parameters.scheduler = "test";},
    r => {r.parameters.policy.mode = "static";},
  ]);
  rejects(cpu, [r => {r.parameters.policy = null;}]);
  rejects(ai, [r => {r.parameters.policy = transition().parameters.policy;}]);
  rejects(transition, [r => {r.context.policy = r.parameters.policy;}]);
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

test("comparison identity separates VM from bare metal and prefill from decode", async () => {
  const virtual = cpu();
  virtual.context.environment.execution_class = "virtual-machine";
  assert.notEqual((await identity(virtual)).context, data.vectors[0].expected.context);
  const prefill = ai();
  prefill.context.workload.objective = "inference-prefill-max-v1";
  prefill.attempt.metric.unit = "prompt_tokens_per_second_milli";
  assert.notEqual((await identity(prefill)).context, data.vectors[1].expected.context);
  prefill.attempt.metric.unit = "generated_tokens_per_second_milli";
  assert.throws(() => validate(prefill));
  rejects(cpu, [
    r => {r.context.environment.execution_class = "software-fixture";},
    r => {delete r.context.environment.execution_class;},
    r => {r.context.environment.measurement_signature = "a".repeat(64);},
    r => {r.context.workload.objective = "inference-decode-max-v1";},
    r => {Object.assign(r.attempt, {status:"rejected", reason:"resource_refusal",
      metric:null, occupancy:null, safety:"passed", quality:"unknown"});},
    r => {Object.assign(r.attempt, {status:"aborted", reason:"safety_stop",
      metric:null, occupancy:null, safety:"passed", quality:"unknown"});},
    r => {Object.assign(r.attempt, {status:"failed", reason:"execution_error",
      metric:null, occupancy:null, quality:"passed"});},
  ]);
  rejects(ai, [
    r => {r.context.inference.schema = "local-exploration-v1";},
    r => {r.context.workload.objective = "throughput-max-v1";},
    r => {r.context.workload.objective = "inference-combined-max-v1";},
    r => {r.context.inference.local_exploration_key = "private";},
    r => {r.attempt.metric.unit = "prompt_tokens_per_second_milli";},
  ]);
});

test("v6 cold-screen extension preserves declared complete effective field coverage without local identities", async () => {
  const v6 = () => structuredClone(data.vectors[3].record);
  const initial = await identity(v6());
  assert.equal(validate(v6()).attempt.status, "screened");

  const cpuOnly = v6();
  Object.assign(cpuOnly.context.inference.execution, {
    kind:"cpu", accelerator_class_sha256:null, link_class_sha256:null,
  });
  Object.assign(cpuOnly.parameters, {affinity:{scope:"physical",cache_class_sha256:null},
    gpu_layers:0,kv_offload:false});
  for (const k of ["cpu_moe","n_cpu_moe","moe_cache","host_buffer"]) delete cpuOnly.parameters[k];
  cpuOnly.context.inference.parameter_fields = Object.keys(cpuOnly.parameters).sort();
  cpuOnly.context.inference.parameter_set_sha256 = "6".repeat(64);
  assert.notEqual((await identity(cpuOnly)).context, initial.context);
  cpuOnly.parameters.host_buffer = true;
  cpuOnly.context.inference.parameter_fields = Object.keys(cpuOnly.parameters).sort();
  assert.throws(() => validate(cpuOnly)); // Must project CPU-neutral fields out locally.

  rejects(v6, [
    r => {delete r.parameters.threads_batch;},
    r => {delete r.parameters.poll;},
    r => {r.context.inference.parameter_fields.reverse();},
    r => {r.context.inference.parameter_fields.push("threads");},
    r => {r.parameters.draft_device = "cpu";},
    r => {r.parameters.affinity = "l3_0";},
    r => {r.parameters.affinity.cache_class_sha256 = "/sys/devices";},
    r => {r.context.inference.execution.pci = "0000:01:00.0";},
    r => {r.context.inference.execution.accelerator_class_sha256 = null;},
    r => {r.parameters.flash = "off";},
    r => {r.parameters.poll = 7;},
    r => {r.parameters.n_cpu_moe = 2;},
    r => {r.parameters.cpu_moe = false;},
    r => {r.parameters.load_mode = "dio"; r.parameters.lazy_mode = "on";},
    r => {r.parameters.speculative = "none";},
    r => {r.parameters.draft_threads = 0;},
    r => {r.context.inference.prompt_tokens = 1024;},
    r => {r.attempt.occupancy.cached_tokens = 1;},
    r => {r.attempt.occupancy.stream_token_count = 63;},
    r => {r.attempt.status = "qualified"; r.attempt.quality = "passed";},
    r => {r.attempt.status = "unqualified"; r.attempt.quality = "failed";
      r.attempt.reason = "quality_failed";},
  ]);
});

test("shared native and hosted structural preview validation cases", async () => {
  const tests = JSON.parse(await readFile(new URL("./validation-cases.json", import.meta.url), "utf8"));
  assert.equal(tests.kind, "synthetic-empirical-preview-validation-cases-v1");
  function target(row, path) {
    const keys = path.split(".");
    const key = keys.pop();
    for (const part of keys) {
      assert.ok(Object.hasOwn(row, part));
      row = row[part];
    }
    return [row, key];
  }
  for (const fixture of tests.cases) {
    const row = structuredClone(data.vectors[fixture.base].record);
    for (const [path, value] of Object.entries(fixture.set)) {
      const [parent, key] = target(row, path);
      parent[key] = value;
    }
    for (const path of fixture.remove) {
      const [parent, key] = target(row, path);
      assert.ok(Object.hasOwn(parent, key));
      delete parent[key];
    }
    const bytes = new TextEncoder().encode(canonical(row));
    if (fixture.accepted) {
      const parsed = parseCanonical(bytes);
      assert.deepEqual(parsed, row, fixture.name);
      const ids = await identity(parsed);
      const base = data.vectors[fixture.base].expected;
      assert.equal(ids.context === base.context, fixture.same_context, fixture.name + " context");
      assert.equal(ids.cell === base.cell, fixture.same_cell, fixture.name + " cell");
      assert.notEqual(ids.record, base.record, fixture.name + " record");
    } else {
      assert.throws(() => parseCanonical(bytes), undefined, fixture.name);
    }
  }
});

test("W04.1 declared scenario fixture reference belongs to a record, not a comparison cell", async () => {
  const vector = JSON.parse(await readFile(new URL(
    "../../../native/core/tests/fixtures/w04_1_validated_scenario_content.json",
    import.meta.url), "utf8"));
  assert.equal(vector.kind, "software-fixture");
  assert.equal(vector.content.seed, "18446744073709551615");
  assert.equal(await hash(vector.content), vector.sha256);
  const initial = await identity(cpu());
  const first = cpu();
  first.attempt.public_scenario_content = {schema: vector.content.schema, sha256: vector.sha256};
  const firstIds = await identity(first);
  const repeatContent = structuredClone(vector.content);
  repeatContent.replicate = 1;
  const repeat = structuredClone(first);
  repeat.attempt.public_scenario_content.sha256 = await hash(repeatContent);
  assert.notEqual(repeat.attempt.public_scenario_content.sha256, vector.sha256);
  // Isolate the declaration itself before changing purpose or ordinal.
  const referenceOnlyIds = await identity(repeat);
  assert.equal(referenceOnlyIds.context, firstIds.context);
  assert.equal(referenceOnlyIds.cell, firstIds.cell);
  assert.notEqual(referenceOnlyIds.record, firstIds.record);
  repeat.attempt.purpose = "confirmatory";
  repeat.attempt.ordinal = 1;
  const repeatIds = await identity(repeat);
  assert.equal(firstIds.context, initial.context);
  assert.equal(firstIds.cell, initial.cell);
  assert.equal(repeatIds.context, firstIds.context);
  assert.equal(repeatIds.cell, firstIds.cell);
  assert.notEqual(firstIds.record, initial.record);
  assert.notEqual(repeatIds.record, firstIds.record);
  // Changing the fixed comparison definition remains a different cell.
  repeat.context.workload.scenario_sha256 = repeat.attempt.public_scenario_content.sha256;
  assert.notEqual((await identity(repeat)).cell, repeatIds.cell);
});
