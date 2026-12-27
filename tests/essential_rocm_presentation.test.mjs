import assert from "node:assert/strict";
import test from "node:test";
import {parseInterfaces, acceleratorReport, inventoryCount} from "../essential/frontend/accelerator-presentation.js";
import {offeredLanguages} from "../essential/frontend/messages.js";
import {computeInspection, parseComputeFiles, parseRocmInventory, rocmInspectionState, wasFound} from "../essential/frontend/rocm-presentation.js";

test("inventory counts follow the selected language and respect profile and CPU limits", () => {
  for (const language of offeredLanguages) {
    const format = new Intl.NumberFormat(language);
    for (const count of [0, 12345, Number.MAX_SAFE_INTEGER]) {
      assert.equal(inventoryCount(count, format, 0), format.format(count), language);
    }
    assert.equal(inventoryCount(0, format, 1), null);
    assert.equal(inventoryCount(1, format, 1), format.format(1));
    assert.equal(inventoryCount(64, format, 1, 64), format.format(64));
    assert.equal(inventoryCount(65, format, 1, 64), null);
  }
  const format = new Intl.NumberFormat("en");
  for (const invalid of [null, undefined, "3", true, [3], {}, -1, 1.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1]) {
    assert.equal(inventoryCount(invalid, format, 0), null);
  }
});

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

test("permission hints stay separate from devices and reject extra authority", () => {
  const permissions = {kfd:"read_write", render:"mixed", accel:"not_observed"};
  const parseNodePermissions = v => acceleratorReport(v).permissions;
  const row = {interface:"drm", driver:"amdgpu", module_version:null,
    reported_vram_bytes:null, snapshot:{used_vram_bytes:null}};
  const data = {source:"linux_class_partial", rows:[row,row], node_permissions:permissions};
  assert.deepEqual(parseNodePermissions(data), permissions);
  for (const change of [{kfd:"mixed"}, {kfd:"admitted"}, {render:"ready"},
      {accel:true}, {device_id:"private"}, {execution_enabled:true}]) {
    assert.equal(parseNodePermissions({...data, node_permissions:{...permissions,...change}}), null);
  }
  assert.equal(parseNodePermissions({...data,source:"unsupported"}), null);
  assert.equal(parseNodePermissions({...data,rows:[{}]}), null);
  assert.equal(parseNodePermissions({...data,rows:[]}), null);
  assert.equal(parseNodePermissions({...data,rows:[{...row,interface:"drm_accel"}]}), null);
  assert.equal(parseNodePermissions({...data,node_permissions:null}), null);
});

test("topology counts use the current row count and never imply sensor readings", () => {
  const row = {interface:"drm", driver:"amdgpu", module_version:null,
    reported_vram_bytes:null, snapshot:{used_vram_bytes:null}, sensor_inputs:[0,1,2]};
  const pairs = {numa:[1,0,0], pci:[0,0,1], iommu:[0,1,0]};
  const data = {source:"linux_class_partial", rows:[row,row], pairs};
  const good = acceleratorReport(data);
  assert.deepEqual(good.pairs, pairs);
  assert.deepEqual(good.rows[0].sensors,[0,1,2]);
  assert.equal(good.permissions,null);
  for (const change of [{numa:[1,1,0]}, {pci:[-1,2,0]}, {iommu:[0.5,0.5,0]},
    {numa:["1",0,0]}, {pci:null}, {iommu:[0,1]}, {device_id:"private"}]) {
    const result = acceleratorReport({...data, pairs:{...pairs,...change}});
    assert.equal(result.pairs,null);
    assert.deepEqual(result.rows,good.rows);
  }
  for (const count of [0,1,3,64,65]) {
    assert.equal(acceleratorReport({...data,rows:Array(count).fill(row)}).pairs,null);
  }
  for (const bad of [[4096,1,0], [1,2], [-1,0,1], ["1",0,0], [0,0,0.5], {temp:1}]) {
    const result = acceleratorReport({...data,rows:[{...row,sensor_inputs:bad},row]});
    assert.equal(result.rows[0].sensors,undefined);
    assert.deepEqual(result.rows[1].sensors,[0,1,2]);
    assert.deepEqual(result.pairs,pairs);
  }
});

test("kernel interface presentation has no device join or inferred free memory", () => {
  const a = {interface:"drm_accel", driver:"amdgpu", module_version:"6.2.1",
    reported_vram_bytes:1024, snapshot:{used_vram_bytes:0}, device_id:"private"};
  const b = {interface:"accel", driver:"amdxdna", module_version:null,
    reported_vram_bytes:null, snapshot:{used_vram_bytes:null}};
  const inspect = (...rows) => parseInterfaces({source:"linux_class_partial", rows});
  assert.deepEqual(inspect(a, b), [
    {label:"DRM + accel", driver:"amdgpu 6.2.1", total:1024, used:0, gc:null, max:null, current:null},
    {label:"accel", driver:"amdxdna", total:null, used:null, gc:null, max:null, current:null},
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

test("AMD GC and PCIe reports remain bounded, ordered and local to one interface", () => {
  const row = {interface:"drm", driver:"amdgpu", module_version:null,
    graphics_ip_versions:[[9, 0, 1], [10, 3, 6]], max_link:[32000,16],
    reported_vram_bytes:null, snapshot:{used_vram_bytes:null, current_link:[2500,8]}};
  const inspect = change => parseInterfaces({source:"linux_class_partial", rows:[{...row, ...change}]});
  assert.deepEqual(inspect({})[0], {label:"DRM", driver:"amdgpu", total:null, used:null,
    gc:"9.0.1, 10.3.6", max:[32000,16], current:[2500,8]});
  assert.deepEqual(inspect({max_link:null})[0].current, [2500,8]);
  for (const change of [{driver:"xe"}, {driver:null}, {graphics_ip_versions:[]},
    ...[[[1,2]], [[1,2,256]], [[0,0,1]], [[2,0,1],[1,0,1]], [[1,0,1],[1,0,1]],
      [["private",0,1]], Array.from({length:9}, (_,i) => [1,i,0])]
      .map(graphics_ip_versions => ({graphics_ip_versions})),
    ...[[0,8], [32000], [256001,8], [2500,0], [2500,65], [2500,8.5], ["2500",8], [2500,8,2]]
      .map(max_link => ({max_link})),
    ...[[32001,8], [2500,17], [2500,null], false]
      .map(current_link => ({snapshot:{used_vram_bytes:null, current_link}}))]) {
    assert.equal(inspect(change), null);
  }
});

test("only a sighting counts as found, also when it is only the GGML part", () => {
  for (const seen of [[true], ["found"], ["directory_hint"], ["unknown", "found"]]) assert.equal(wasFound(...seen), true);
  for (const rest of [[], [false], [undefined, null], ["not_observed", "unknown"], ["unsupported"], ["not_found"], ["unavailable"]])
    assert.equal(wasFound(...rest), false);
});
