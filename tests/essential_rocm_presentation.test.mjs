import assert from "node:assert/strict";
import test from "node:test";
import {parseInterfaces} from "../essential/frontend/accelerator-presentation.js";
import {computeInspection, parseComputeFiles, parseRocmInventory, rocmInspectionState} from "../essential/frontend/rocm-presentation.js";

function fixture(presence = "found") {
  return {
    backend: "rocm_hip", platform: "linux", scope: "bounded_desktop_locations", truncated: false,
    hip_runtime: presence, llama_hip_backend: presence,
    tools: ["rocminfo", "hipconfig", "amd_smi"].map(tool => ({tool, presence})),
    compatibility_verified: false, execution_enabled: false,
  };
}

test("detected files stay unqualified and cannot enable execution", () => {
  for (const platform of ["linux", "windows"]) {
    const data = {...fixture(), platform, private_path: "/not-for-display"};
    const view = parseRocmInventory(data);
    assert.equal(view.hip_runtime, "found");
    assert.equal(view.compatibility_verified, false);
    assert.equal(view.execution_enabled, false);
    assert.equal("private_path" in view, false);
    assert.equal(parseRocmInventory({...data, execution_enabled: true}), null);
    assert.equal(parseRocmInventory({...data, compatibility_verified: true}), null);
  }
});
test("unknown, absent and unsupported remain distinct", () => {
  assert.equal(parseRocmInventory(fixture("not_observed")).hip_runtime, "not_observed");
  assert.equal(parseRocmInventory({...fixture("unknown"), truncated: true}).hip_runtime, "unknown");
  assert.equal(parseRocmInventory({...fixture("unsupported"), platform: "unsupported", scope: "unsupported"}).hip_runtime, "unsupported");
  assert.equal(parseRocmInventory({...fixture("unknown"), platform: "unknown", scope: "unavailable"}).hip_runtime, "unknown");
});
test("permission or metadata uncertainty cannot appear as a complete inspection", () => {
  const partial = {...fixture("not_observed"), hip_runtime: "unknown", truncated: false};
  assert.equal(rocmInspectionState(parseRocmInventory(partial)), "limited");
  assert.equal(rocmInspectionState(parseRocmInventory({...fixture(), truncated: true})), "limited");
  assert.equal(rocmInspectionState(parseRocmInventory(fixture("not_observed"))), "scanned");
  assert.equal(rocmInspectionState(parseRocmInventory({...fixture("unsupported"), platform: "unsupported", scope: "unsupported"})), "unsupported");
  assert.equal(rocmInspectionState(null), "unknown");
});
test("reject incoherent, duplicate, malformed and future authority data", () => {
  for (const bad of [null, [], {}, {...fixture(), backend: "cuda"}, {...fixture(), platform: "macos"},
    {...fixture(), hip_runtime: "ready"}, {...fixture(), truncated: "false"},
    {...fixture(), platform: "unsupported", scope: "unsupported"},
    {...fixture(), tools: fixture().tools.slice(0, 2)},
    {...fixture(), tools: [fixture().tools[0], fixture().tools[0], fixture().tools[2]]},
    {...fixture(), tools: [...fixture().tools.slice(0, 2), {tool: "private_path", presence: "found"}]}]) {
    assert.equal(parseRocmInventory(bad), null);
  }
});

function compute(platform = "linux") {
  const modules = ["vulkan", "cuda", "opencl", "metal", "sycl", "webgpu", "ggml", "openvino"];
  const absent = {
    linux: ["directml", "metal", "coreml"],
    macos: ["cuda", "sycl", "tpu_xla", "directml", "tensorrt", "zluda", "qnn", "qnn_htp", "openvino_npu"],
    windows: ["metal", "coreml", "mlx", "tpu_xla"],
  }[platform];
  return {
    schema: "essential-compute-files-v1", platform, truncated: false, execution_verified: false,
    compatibility_verified: false, execution_enabled: false,
    rows: [...modules, "directml", "tpu_xla", "llama_cpp", "onnxruntime", "mlx", "tensorrt", "executorch",
      "litert", "zluda", "qnn", "qnn_htp", "openvino_npu", "coreml"].map(backend => ({
      backend, runtime: absent.includes(backend) ? "unsupported" : "found",
      ggml: modules.includes(backend) ? (absent.includes(backend) ? "unsupported" : "not_observed") : null,
      private_path: "private",
    })),
  };
}

test("compute projection separates module, platform and partial observations", () => {
  for (const os of ["linux", "windows", "macos"]) {
    const data = compute(os);
    const parsed = parseComputeFiles(data);
    assert.equal(parsed.limited, false);
    assert.deepEqual(parsed.rows.get("vulkan"), {runtime:"found", ggml:"not_observed"});
    assert.equal(parsed.rows.get("directml").runtime, os === "windows" ? "found" : "unsupported");
    assert.equal(parsed.rows.get("tpu_xla").ggml, null);
    assert.equal(parseComputeFiles({...data, truncated: true}).limited, true);
    data.rows[0].ggml = "unknown";
    assert.equal(parseComputeFiles(data).limited, true);
  }
});

test("incomplete or inconsistent compute IPC cannot add backends or authority", () => {
  const data = compute();
  const [first, ...others] = data.rows;
  for (const bad of [null, {}, {...data, platform:"windows"}, {...data, schema:"future"},
    {...data, execution_enabled:true}, {...data, compatibility_verified:true}, {...data, execution_verified:true},
    {...data, rows:others}, ...[others[0], null, {...first, backend:"__proto__"},
      {...first, ggml:null}, {...first, ggml:"verified"}, {...first, runtime:"unsupported"},
      {...first, runtime:"ready"}].map(row => ({...data, rows:[row,...others]}))]) {
    assert.equal(parseComputeFiles(bad), null);
  }
});

test("PATH truncation affects GGML modules independently of system framework inspection", () => {
  const data = compute("macos");
  data.truncated = true;
  for (const row of data.rows) {
    if (row.runtime === "found") row.runtime = "not_observed";
  }
  const rows = parseComputeFiles(data).rows;
  assert.deepEqual(rows.get("metal"), {runtime:"not_observed", ggml:"unknown"});
  assert.deepEqual(rows.get("opencl"), {runtime:"not_observed", ggml:"unknown"});
  assert.deepEqual(rows.get("coreml"), {runtime:"not_observed", ggml:null});
  assert.deepEqual(rows.get("vulkan"), {runtime:"unknown", ggml:"unknown"});
});

test("independent evidence survives a missing report, conflicting OS data fails closed", () => {
  for (const hip of [undefined, {...fixture(), execution_enabled:true}]) {
    const partial = computeInspection(hip, compute());
    assert.equal(partial.state, "limited");
    assert.equal(partial.files.rows.get("qnn").runtime, "found");
    assert.equal(partial.rocm, null);
  }
  assert.equal(computeInspection(fixture(), undefined).rocm.hip_runtime, "found");
  assert.deepEqual(computeInspection(fixture(), compute("windows")), {files:null, rocm:null, state:"unknown"});
  const mac = {...fixture("unsupported"), scope:"unsupported", platform:"unsupported"};
  assert.equal(computeInspection(mac, compute("macos")).state, "scanned");
  const limited = computeInspection(fixture(), {...compute(), truncated:true});
  assert.deepEqual(limited.files.rows.get("vulkan"), {runtime:"found", ggml:"unknown"});
});

test("kernel interface presentation has no device join or inferred free memory", () => {
  const a = {interface:"drm_accel", driver:"amdgpu", module_version:"6.2.1",
    reported_vram_bytes:1024, snapshot:{used_vram_bytes:0}, device_id:"private"};
  const b = {interface:"accel", driver:"amdxdna", module_version:null,
    reported_vram_bytes:null, snapshot:{used_vram_bytes:null}};
  const inspect = (...rows) => parseInterfaces({source:"linux_class_partial", rows});
  assert.deepEqual(inspect(a, b), [
    {label:"DRM + accel", driver:"amdgpu 6.2.1", total:1024, used:0},
    {label:"accel", driver:"amdxdna", total:null, used:null},
  ]);
  assert.deepEqual(inspect(), []);
  // The Rust projection discards private driver names and unpaired usage
  // before the renderer receives a row (accelerator_inventory_projection.rs).
  const sanitized = {...b, driver:null};
  assert.deepEqual(inspect(a, sanitized).map(row => [row.driver, row.used]), [
    ["amdgpu 6.2.1", 0], [null, null],
  ]);
  assert.equal(parseInterfaces(undefined), null);
  assert.equal(inspect(...Array(65).fill(a)), null);
  for (const change of [{driver:"private"}, {driver:null}, {module_version:"6.2.local"},
    {interface:"__proto__"}, {reported_vram_bytes:2**53}, {reported_vram_bytes:null},
    {snapshot:{used_vram_bytes:1025}}, {snapshot:{used_vram_bytes:-1}}]) {
    assert.equal(inspect({...a, ...change}), null);
  }
});
