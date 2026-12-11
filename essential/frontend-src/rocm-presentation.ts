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
