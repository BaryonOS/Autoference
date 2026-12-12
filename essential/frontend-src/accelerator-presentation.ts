// Device observations are independent of runtime files and GPU inventory order.
const interfaces = {drm: "DRM", accel: "accel", drm_accel: "DRM + accel"} as const;
const drivers = ["amdgpu", "radeon", "nvidia", "nouveau", "i915", "xe", "intel_vpu",
  "ivpu", "amdxdna", "qaic", "panfrost", "panthor", "msm", "virtio_gpu", "asahi"];

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function parseInterfaces(value: unknown) {
  if (!record(value) || value.source !== "linux_class_partial" ||
      !Array.isArray(value.rows) || value.rows.length > 64) return null;
  const rows: {label: string; driver: string | null; total: number | null; used: number | null}[] = [];
  for (const row of value.rows) {
    if (!record(row) || !record(row.snapshot) || typeof row.interface !== "string" ||
        !Object.prototype.hasOwnProperty.call(interfaces, row.interface)) return null;
    const label = interfaces[row.interface as keyof typeof interfaces];
    const {driver, module_version: version, reported_vram_bytes: total} = row;
    const used = row.snapshot.used_vram_bytes;
    if (driver !== null && (typeof driver !== "string" || !drivers.includes(driver))) return null;
    if (version !== null && (!driver || typeof version !== "string" ||
        !/^[0-9]{1,5}(\.[0-9]{1,5}){0,2}$/.test(version) ||
        version.split(".").some(part => Number(part) > 65535))) return null;
    if (total !== null && (typeof total !== "number" || !Number.isSafeInteger(total) || total <= 0)) return null;
    if (used !== null && (typeof used !== "number" || !Number.isSafeInteger(used) ||
        total === null || used < 0 || used > total)) return null;
    rows.push({label, driver: version ? driver + " " + version : driver, total, used});
  }
  return rows;
}
