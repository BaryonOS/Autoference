// Offline C02.1 wire preview. Structural validation is not empirical admission.
// Never import this into the deployed deny-all Worker or fixture ingestion path.
import { exact, need, isDigest, canonical, sha, Refusal } from "../closed/contracts.mjs";

export const SCHEMA = "collective-empirical-preview-v1";
const one = (value, choices) => choices.includes(value);
const integer = (value, low, high) =>
  Number.isSafeInteger(value) && value >= low && value <= high;
const digestFields = (object, fields) => fields.every(k => isDigest(object[k]));
const MAX_METRIC = Number.MAX_SAFE_INTEGER;
const COMBINED_SCREEN = "inference-combined-screen-max-v1";
function rateComponent(metric, unit) {
  exact(metric, ["unit", "value", "uncertainty"]);
  need(metric.unit === unit && integer(metric.value, 1, MAX_METRIC)
    && (metric.uncertainty === null || integer(metric.uncertainty, 0, MAX_METRIC)),
    "invalid_rate_component");
}
const REASONS = Object.freeze({
  unknown: ["not_run"],
  failed: ["execution_error", "measurement_invalid", "cleanup_unverified"],
  aborted: ["deadline", "safety_stop", "user_stop", "contaminated"],
  rejected: ["unsupported", "resource_refusal", "protocol_mismatch"],
  screened: [null],
  unqualified: ["quality_failed"],
  qualified: [null],
});

// Source-bound v6 screening wire field coverage, not a second local projector.
// Local catalog.py / native projection still own actual capability and admission.
// A declared field set/digest is a claim; C02.2 must verify the public definition.
const V6_REQUIRED = ["affinity", "threads", "threads_batch", "batch", "ubatch",
  "flash", "repack", "gpu_layers", "kv_offload", "load_mode"];
const V6_OPTIONAL = ["poll", "poll_batch", "cpu_moe", "n_cpu_moe", "moe_cache",
  "host_buffer", "op_offload", "lazy_mode", "speculative", "draft_max",
  "draft_ubatch", "draft_threads"];
const CPU_NEUTRAL = ["cpu_moe", "n_cpu_moe", "moe_cache", "host_buffer"];

function validateV6Screen(c, p) {
  const i = c.inference, h = c.hardware, fields = i.parameter_fields;
  need(i.prompt_tokens === 512 && i.generated_tokens === 64
    && isDigest(i.parameter_set_sha256), "invalid_v6_screen_definition");
  need(Array.isArray(fields) && fields.length <= V6_REQUIRED.length + V6_OPTIONAL.length
    && V6_REQUIRED.every(k => fields.includes(k))
    && fields.every((k, n) => one(k, V6_REQUIRED) || one(k, V6_OPTIONAL))
    && fields.every((k, n) => n === 0 || fields[n - 1] < k), "invalid_v6_field_set");
  exact(p, fields);
  const has = k => Object.hasOwn(p, k);
  const x = i.execution;
  exact(x, ["kind", "accelerator_class_sha256", "link_class_sha256"]);
  if (x.kind === "cpu") {
    need(x.accelerator_class_sha256 === null && x.link_class_sha256 === null
      && p.gpu_layers === 0 && p.kv_offload === false
      && CPU_NEUTRAL.every(k => !has(k)), "noncanonical_cpu_execution");
  } else {
    need(x.kind === "gpu" && h.accelerator === "discrete-gpu"
      && isDigest(x.accelerator_class_sha256) && isDigest(x.link_class_sha256)
      && p.gpu_layers > 0, "invalid_v6_gpu_execution");
  }
  exact(p.affinity, ["scope", "cache_class_sha256"]);
  const affinity = p.affinity;
  need(one(affinity.scope, ["all", "physical", "l3-all", "l3-physical"])
    && (one(affinity.scope, ["all", "physical"])
      ? affinity.cache_class_sha256 === null : isDigest(affinity.cache_class_sha256)),
    "invalid_public_affinity_class");
  need(integer(p.threads_batch, 1, h.threads)
    && one(p.flash, ["on", "off", "auto"]) && (i.kv_precision !== "q8_0" || p.flash === "on")
    && typeof p.repack === "boolean" && one(p.load_mode, ["mmap", "none", "dio"]),
    "invalid_v6_core_parameters");
  need(["poll", "poll_batch"].every(k => !has(k) || one(p[k], [0, 25, 50]))
    && ["cpu_moe", "host_buffer", "op_offload"].every(k => !has(k) || typeof p[k] === "boolean")
    && (!has("n_cpu_moe") || (integer(p.n_cpu_moe, 0, 65536)
      && (!p.cpu_moe || p.n_cpu_moe === 0)))
    && (!has("moe_cache") || (has("cpu_moe") && integer(p.moe_cache, 0, h.vram_mib)
      && (p.cpu_moe || p.moe_cache === 0)))
    && (!has("lazy_mode") || (one(p.lazy_mode, ["off", "auto", "on"])
      && (p.load_mode === "mmap" || p.lazy_mode === "off"))), "invalid_v6_conditional_parameters");
  if (has("speculative")) {
    need(one(p.speculative, ["none", "draft-mtp"]) && integer(p.draft_max, 1, 32),
      "invalid_v6_speculative_parameters");
    const draft = p.speculative === "draft-mtp";
    need((draft || p.draft_max === 1)
      && (!has("draft_ubatch") || (draft ? integer(p.draft_ubatch, 32, p.ubatch) : p.draft_ubatch === 32))
      && (!has("draft_threads") || (draft ? integer(p.draft_threads, 1, h.threads) : p.draft_threads === 0)),
      "noncanonical_v6_draft_parameters");
  } else {
    need(["draft_max", "draft_ubatch", "draft_threads"].every(k => !has(k)),
      "draft_without_declared_capability");
  }
}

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
  const v6 = ai && c.inference?.schema === "inference-v6-screen-v1";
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
  const combined = v6 && w.objective === COMBINED_SCREEN;
  need(digestFields(w, ["scenario_sha256", "protocol_sha256"])
    && (ai ? combined || one(w.objective, ["inference-decode-max-v1", "inference-prefill-max-v1"])
      : w.objective === (transition ? "transition-settling-min-v1" : "throughput-max-v1")),
    "invalid_workload");
  if (ai) {
    const i = c.inference;
    exact(i, ["schema", "public_model_sha256", "context_capacity", "prompt_tokens",
      "generated_tokens", "kv_precision",
      ...(v6 ? ["execution", "parameter_set_sha256", "parameter_fields"] : [])]);
    need((i.schema === "inference-preview-v1" || v6) && e.runtime === "llama-cpp"
      && isDigest(i.public_model_sha256)
      && integer(i.context_capacity, 524288, 16777216)
      && integer(i.prompt_tokens, 1, i.context_capacity)
      && integer(i.generated_tokens, 1, i.context_capacity - i.prompt_tokens)
      && one(i.kv_precision, ["q8_0", "f16"]), "invalid_inference_context");
    if (v6) validateV6Screen(c, p);
    else exact(p, ["threads", "batch", "ubatch", "gpu_layers", "kv_offload"]);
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
    "metric", "occupancy", "release_commit", "evidence_sha256"], ["public_scenario_content"]);
  if (Object.hasOwn(a, "public_scenario_content")) {
    // Declared public reference only. Never export a local manifest or assume
    // this digest resolves to an approved plan or actual execution.
    const reference = a.public_scenario_content;
    exact(reference, ["schema", "sha256"]);
    need(reference.schema === "workload-scenario-content-v1" && isDigest(reference.sha256),
      "invalid_public_scenario_content_reference");
  }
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
  if (v6) need(!measured || a.status === "screened", "v6_screen_is_not_final");
  if (measured) {
    const expectedQuality = a.status === "qualified" ? "passed"
      : a.status === "unqualified" ? "failed" : "unknown";
    need(a.safety === "passed" && a.quality === expectedQuality, "inconsistent_qualification");
    if (combined) {
      // Preserve the two same-screen rate components. Never derive a combined
      // rank, invent paired uncertainty or claim final qualification here.
      exact(a.metric, ["kind", "samples", "decode", "prefill"]);
      need(a.metric.kind === "v6-cold-screen-rate-pair-v1"
        && integer(a.metric.samples, 1, 65535), "invalid_rate_pair");
      rateComponent(a.metric.decode, "generated_tokens_per_second_milli");
      rateComponent(a.metric.prefill, "prompt_tokens_per_second_milli");
    } else {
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
    }
    if (ai) {
      exact(a.occupancy, ["prompt_tokens", "generated_tokens",
        ...(v6 ? ["total_prompt_tokens", "cached_tokens", "stream_token_count"] : [])]);
      need(a.occupancy.prompt_tokens === c.inference.prompt_tokens
        && a.occupancy.generated_tokens === c.inference.generated_tokens,
        "workload_occupancy_mismatch");
      if (v6) need(a.occupancy.total_prompt_tokens === 512
        && a.occupancy.cached_tokens === 0 && a.occupancy.stream_token_count === 64,
        "invalid_v6_cold_occupancy");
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
