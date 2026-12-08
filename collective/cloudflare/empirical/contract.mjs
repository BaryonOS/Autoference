// Offline C02.1 wire preview. Structural validation is not empirical admission.
// Never import this into the deployed deny-all Worker or fixture ingestion path.
import { exact, need, isDigest, canonical, sha, Refusal } from "../closed/contracts.mjs";

export const SCHEMA = "collective-empirical-preview-v1";
const one = (value, choices) => choices.includes(value);
const integer = (value, low, high) =>
  Number.isSafeInteger(value) && value >= low && value <= high;
const digestFields = (object, fields) => fields.every(k => isDigest(object[k]));
const MAX_METRIC = Number.MAX_SAFE_INTEGER;
const REASONS = Object.freeze({
  unknown: ["not_run"],
  failed: ["execution_error", "measurement_invalid", "cleanup_unverified"],
  aborted: ["deadline", "safety_stop", "user_stop", "contaminated"],
  rejected: ["unsupported", "resource_refusal", "protocol_mismatch"],
  screened: [null],
  unqualified: ["quality_failed"],
  qualified: [null],
});

// Accept only parsed JSON values, not a request, raw log, or local manifest.
// All strings are enums or declared public/minimized content references.
// Admission must separately verify those references and privacy/lineage.
export function validate(record) {
  exact(record, ["schema", "source", "context", "parameters", "attempt"]);
  need(record.schema === SCHEMA && record.source === "autoference",
    "unsupported_source_or_schema");
  const { context: c, parameters: p, attempt: a } = record;
  exact(c, ["domain", "hardware", "environment", "workload", "inference"]);
  need(one(c.domain, ["cpu-compute", "ai-inference", "policy-transition"]), "unsupported_domain");
  const transition = c.domain === "policy-transition";
  const ai = c.domain === "ai-inference";
  const h = c.hardware, e = c.environment, w = c.workload;
  exact(h, ["cpu_isa", "cores", "threads", "memory_mib", "accelerator", "vram_mib"]);
  need(one(h.cpu_isa, ["x86_64", "aarch64", "riscv64"])
    && integer(h.cores, 1, 65536) && integer(h.threads, h.cores, 65536)
    && integer(h.memory_mib, 1, 1073741824)
    && one(h.accelerator, ["none", "integrated-gpu", "discrete-gpu"])
    && integer(h.vram_mib, 0, 1073741824)
    && (h.accelerator !== "none" || h.vram_mib === 0)
    && (h.accelerator !== "discrete-gpu" || h.vram_mib > 0),
    "invalid_capability");
  exact(e, ["platform", "runtime", "execution_class", "build_sha256", "compatibility_sha256"]);
  need(one(e.platform, ["linux", "windows", "macos", "baryonos"])
    && one(e.execution_class, ["bare-metal", "virtual-machine"])
    && digestFields(e, ["build_sha256", "compatibility_sha256"]), "invalid_environment");
  exact(w, ["scenario_sha256", "protocol_sha256", "objective"]);
  need(digestFields(w, ["scenario_sha256", "protocol_sha256"])
    && (ai ? one(w.objective, ["inference-decode-max-v1", "inference-prefill-max-v1"])
      : w.objective === (transition ? "transition-settling-min-v1" : "throughput-max-v1")),
    "invalid_workload");
  if (ai) {
    const i = c.inference;
    exact(i, ["schema", "public_model_sha256", "context_capacity", "prompt_tokens",
      "generated_tokens", "kv_precision"]);
    need(i.schema === "inference-preview-v1" && e.runtime === "llama-cpp"
      && isDigest(i.public_model_sha256)
      && integer(i.context_capacity, 524288, 16777216)
      && integer(i.prompt_tokens, 1, i.context_capacity)
      && integer(i.generated_tokens, 1, i.context_capacity - i.prompt_tokens)
      && one(i.kv_precision, ["q8_0", "f16"]), "invalid_inference_context");
    exact(p, ["threads", "batch", "ubatch", "gpu_layers", "kv_offload"]);
    need(integer(p.threads, 1, h.threads) && integer(p.batch, 1, i.context_capacity)
      && integer(p.ubatch, 1, p.batch) && integer(p.gpu_layers, 0, 65536)
      && typeof p.kv_offload === "boolean"
      && (p.gpu_layers !== 0 || !p.kv_offload)
      && (h.accelerator !== "none" || p.gpu_layers === 0),
      "invalid_effective_parameters");
  } else {
    need(c.inference === null && e.runtime === "owned-generated", "inference_fields_forbidden");
    if (transition) {
      // Only a reference to a registered, declarative owned-workload policy.
      // No OS-wide controls, actuation commands or privileged settings.
      exact(p, ["policy"], ["sample_interval_ms", "min_residence_ms", "hysteresis_milli"]);
      const policy = p.policy;
      exact(policy, ["scope", "mode", "definition_sha256"]);
      need(policy.scope === "owned-generated-workload"
        && one(policy.mode, ["static", "threshold", "predictive"])
        && isDigest(policy.definition_sha256), "invalid_policy_scope");
      if (policy.mode === "static") {
        exact(p, ["policy"]); // No inactive controller fields in a static baseline.
      } else {
        exact(p, ["policy", "sample_interval_ms", "min_residence_ms", "hysteresis_milli"]);
        need(integer(p.sample_interval_ms, 1, 3600000)
          && integer(p.min_residence_ms, p.sample_interval_ms, 3600000)
          && integer(p.hysteresis_milli, 0, 1000), "invalid_policy_parameters");
      }
    } else {
      exact(p, ["workers", "working_set_kib"]);
      need(integer(p.workers, 1, h.threads)
        && integer(p.working_set_kib, 1, h.memory_mib * 1024),
        "invalid_effective_parameters");
    }
  }

  exact(a, ["purpose", "ordinal", "status", "reason", "safety", "quality",
    "metric", "occupancy", "release_commit", "evidence_sha256"]);
  need(one(a.purpose, ["exploration", "reference", "confirmatory", "drift"])
    && integer(a.ordinal, a.purpose === "exploration" ? 0 : 1,
      a.purpose === "exploration" ? 0 : 65535), "invalid_replication");
  need(typeof a.release_commit === "string" && /^[a-f0-9]{40}$/.test(a.release_commit),
    "invalid_release");
  need(typeof a.status === "string" && Object.hasOwn(REASONS, a.status)
    && one(a.reason, REASONS[a.status]), "invalid_outcome");
  need(one(a.safety, ["passed", "failed", "unknown"])
    && one(a.quality, ["passed", "failed", "unknown"]), "invalid_check_state");
  if (a.status === "unknown") {
    need(a.safety === "unknown" && a.quality === "unknown"
      && a.evidence_sha256 === null, "unobserved_attempt");
  } else {
    need(isDigest(a.evidence_sha256), "missing_evidence_reference");
  }

  const measured = one(a.status, ["screened", "unqualified", "qualified"]);
  if (measured) {
    const expectedQuality = a.status === "qualified" ? "passed"
      : a.status === "unqualified" ? "failed" : "unknown";
    need(a.safety === "passed" && a.quality === expectedQuality, "inconsistent_qualification");
    exact(a.metric, ["unit", "value", "samples", "uncertainty"]);
    const unit = ai
      ? (w.objective === "inference-decode-max-v1"
        ? "generated_tokens_per_second_milli" : "prompt_tokens_per_second_milli")
      : transition ? "settling_time_ms" : "operations_per_second_milli";
    need(a.metric.unit === unit
      && integer(a.metric.value, transition ? 0 : 1, MAX_METRIC)
      && integer(a.metric.samples, 1, 65535)
      && (a.metric.uncertainty === null || integer(a.metric.uncertainty, 0, MAX_METRIC)),
      "invalid_measurement");
    if (ai) {
      exact(a.occupancy, ["prompt_tokens", "generated_tokens"]);
      need(a.occupancy.prompt_tokens === c.inference.prompt_tokens
        && a.occupancy.generated_tokens === c.inference.generated_tokens,
        "workload_occupancy_mismatch");
    } else {
      need(a.occupancy === null, "inference_fields_forbidden");
    }
  } else {
    need(a.metric === null && a.occupancy === null && a.quality === "unknown",
      "unmeasured_is_not_qualified");
    if (a.status === "rejected") need(a.safety === "unknown", "unexecuted_safety_claim");
    if (a.reason === "safety_stop") need(a.safety === "failed", "inconsistent_safety_stop");
    if (a.reason === "cleanup_unverified") need(a.safety !== "passed", "cleanup_unverified");
  }
  return record;
}

// Offline canonical bytes, not a transport/ingestion handler. Re-encoding
// rejects duplicate keys, noncanonical number spellings, alternate escaping,
// BOMs and whitespace before a typed preview can be handed to identity().
export function parseCanonical(bytes) {
  need(bytes instanceof Uint8Array && bytes.byteLength > 0
    && bytes.byteLength <= 4096, "invalid_preview_size");
  let raw, record;
  try {
    raw = new TextDecoder("utf-8", {fatal: true, ignoreBOM: true}).decode(bytes);
    record = JSON.parse(raw);
  } catch {
    throw new Refusal("invalid_json");
  }
  validate(record);
  need(raw === canonical(record), "noncanonical_preview");
  return record;
}

// Domain-separated content identities, not participant IDs or admission receipts.
// Serialize all three inputs before awaiting to avoid mutable-input drift.
export async function identity(record) {
  validate(record);
  const { context, parameters } = record;
  const inputs = [
    { schema: SCHEMA, kind: "context", context },
    { schema: SCHEMA, kind: "cell", context, parameters },
    { schema: SCHEMA, kind: "record", record },
  ].map(canonical);
  const [contextKey, cell, recordKey] = await Promise.all(inputs.map(sha));
  return { context: contextKey, cell, record: recordKey };
}
