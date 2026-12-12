// Closed presentation contract. File observations cannot authorize GPU work.
export type RocmPresence = "found" | "not_observed" | "unknown" | "unsupported";
export const rocmToolNames = {rocminfo: "rocminfo", hipconfig: "hipconfig", amd_smi: "AMD SMI"} as const;
export type RocmTool = keyof typeof rocmToolNames;
export interface RocmInventory {
  backend: "rocm_hip";
  platform: "linux" | "windows" | "unsupported" | "unknown";
  scope: "bounded_desktop_locations" | "unsupported" | "unavailable";
  truncated: boolean;
  hip_runtime: RocmPresence;
  llama_hip_backend: RocmPresence;
  tools: {tool: RocmTool; presence: RocmPresence}[];
  compatibility_verified: false;
  execution_enabled: false;
}

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}
function presence(value: unknown): value is RocmPresence {
  return value === "found" || value === "not_observed" || value === "unknown" || value === "unsupported";
}

export function parseRocmInventory(value: unknown): RocmInventory | null {
  if (!record(value) || value.backend !== "rocm_hip" ||
      typeof value.platform !== "string" || !["linux", "windows", "unsupported", "unknown"].includes(value.platform) ||
      typeof value.scope !== "string" || !["bounded_desktop_locations", "unsupported", "unavailable"].includes(value.scope) ||
      typeof value.truncated !== "boolean" || !presence(value.hip_runtime) ||
      !presence(value.llama_hip_backend) || value.compatibility_verified !== false ||
      value.execution_enabled !== false || !Array.isArray(value.tools) || value.tools.length !== 3) return null;
  const tools: RocmInventory["tools"] = [];
  for (const tool of value.tools) {
    if (!record(tool) || typeof tool.tool !== "string" ||
        !Object.prototype.hasOwnProperty.call(rocmToolNames, tool.tool) || !presence(tool.presence) ||
        tools.some(existing => existing.tool === tool.tool)) return null;
    tools.push({tool: tool.tool as RocmTool, presence: tool.presence});
  }
  const observations = [value.hip_runtime, value.llama_hip_backend, ...tools.map(tool => tool.presence)];
  if (value.scope === "unsupported" &&
      (value.platform !== "unsupported" || observations.some(item => item !== "unsupported"))) return null;
  if (value.scope === "unavailable" &&
      (value.platform !== "unknown" || observations.some(item => item !== "unknown"))) return null;
  if (value.scope === "bounded_desktop_locations" &&
      ((value.platform !== "linux" && value.platform !== "windows") || observations.includes("unsupported"))) return null;
  return {
    backend: "rocm_hip", platform: value.platform as RocmInventory["platform"],
    scope: value.scope as RocmInventory["scope"], truncated: value.truncated,
    hip_runtime: value.hip_runtime, llama_hip_backend: value.llama_hip_backend,
    tools, compatibility_verified: false, execution_enabled: false,
  };
}

export function rocmInspectionState(value: RocmInventory | null): "unknown" | "unsupported" | "limited" | "scanned" {
  if (!value || value.scope === "unavailable") return "unknown";
  if (value.scope === "unsupported") return "unsupported";
  const observations = [value.hip_runtime, value.llama_hip_backend, ...value.tools.map(tool => tool.presence)];
  return value.truncated || observations.includes("unknown") ? "limited" : "scanned";
}

const desktop = ["linux", "windows", "macos"];
const pc = ["linux", "windows"];
// Names and grouping stay in the renderer. IPC supplies only file observations.
export const computeFiles = [
  ["vulkan", "Vulkan Compute", desktop, "GGML", "rocm-list"],
  ["cuda", "CUDA ABI (NVIDIA / ZLUDA)", pc, "GGML", "rocm-list"],
  ["opencl", "OpenCL", desktop, "GGML", "rocm-list"],
  ["metal", "Apple Metal", ["macos"], "GGML", "rocm-list"],
  ["sycl", "Intel oneAPI / SYCL", pc, "GGML", "rocm-list"],
  ["tpu_xla", "Google TPU / XLA (libtpu)", ["linux"], null, "rocm-list"],
  ["directml", "DirectML", ["windows"], null, "rocm-list"],
  ["webgpu", "WebGPU (wgpu-native / Dawn)", desktop, "GGML", "rocm-list"],
  ["llama_cpp", "llama.cpp", desktop, null, "library-list"],
  ["ggml", "GGML", desktop, "GGML CPU", "library-list"],
  ["openvino", "OpenVINO", desktop, "GGML", "library-list"],
  ["onnxruntime", "ONNX Runtime", desktop, null, "library-list"],
  ["mlx", "MLX", ["linux", "macos"], null, "library-list"],
  ["tensorrt", "TensorRT", pc, null, "library-list"],
  ["executorch", "ExecuTorch", desktop, null, "library-list"],
  ["litert", "LiteRT / TensorFlow Lite C", desktop, null, "library-list"],
  ["zluda", "ZLUDA", pc, null, "library-list"],
  ["qnn", "Qualcomm QNN System", pc, null, "npu-list"],
  ["qnn_htp", "Qualcomm QNN HTP", pc, null, "npu-list"],
  ["openvino_npu", "OpenVINO Intel NPU", pc, null, "npu-list"],
  ["coreml", "Apple Core ML", ["macos"], null, "npu-list"],
] as const;

export function parseComputeFiles(value: unknown) {
  if (!record(value) || value.schema !== "essential-compute-files-v1" ||
      typeof value.platform !== "string" || !desktop.includes(value.platform) ||
      typeof value.truncated !== "boolean" || value.compatibility_verified !== false ||
      value.execution_verified !== false || value.execution_enabled !== false ||
      !Array.isArray(value.rows) || value.rows.length !== computeFiles.length) return null;
  const rows = new Map<string, {runtime: RocmPresence; ggml: RocmPresence | null}>();
  let limited = value.truncated;
  for (const row of value.rows) {
    if (!record(row) || typeof row.backend !== "string" || rows.has(row.backend)) return null;
    const entry = computeFiles.find(([key]) => key === row.backend);
    if (!entry || !presence(row.runtime) || !(row.ggml === null || presence(row.ggml)) ||
        (entry[3] === null) !== (row.ggml === null)) return null;
    const platforms: readonly string[] = entry[2];
    const inspected = platforms.includes(value.platform);
    for (const status of [row.runtime, row.ggml]) {
      if (status === null) continue;
      if ((status === "unsupported") === inspected) return null;
      if (status === "unknown") limited = true;
    }
    const framework = value.platform === "macos" && ["metal", "opencl", "coreml"].includes(row.backend);
    rows.set(row.backend, {
      runtime: value.truncated && !framework && row.runtime === "not_observed" ? "unknown" : row.runtime,
      ggml: value.truncated && row.ggml === "not_observed" ? "unknown" : row.ggml,
    });
  }
  return {platform: value.platform, rows, limited};
}

export function computeInspection(hip: unknown, compute: unknown) {
  const rocm = parseRocmInventory(hip);
  const files = parseComputeFiles(compute);
  if (!files && !rocm) return {rocm, files, state: "unknown"};
  if (files && rocm && rocm.platform !== "unknown" &&
      rocm.platform !== (files.platform === "macos" ? "unsupported" : files.platform)) {
    return {rocm: null, files: null, state: "unknown"};
  }
  const state = rocmInspectionState(rocm);
  const limited = !files || files.limited || state === "limited" || state === "unknown";
  return {rocm, files, state: limited ? "limited" : "scanned"};
}
