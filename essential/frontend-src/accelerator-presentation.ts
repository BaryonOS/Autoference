// Device observations are independent of runtime files and GPU inventory order.
const interfaces = {drm: "DRM", accel: "accel", drm_accel: "DRM + accel"} as const;
const drivers = ["amdgpu", "radeon", "nvidia", "nouveau", "i915", "xe", "intel_vpu",
  "ivpu", "amdxdna", "qaic", "panfrost", "panthor", "msm", "virtio_gpu", "asahi"];

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

type Link = [number, number]; // MT/s per lane and lane count
function validLink(value: unknown): value is Link | null {
  return value === null || (Array.isArray(value) && value.length === 2 &&
    Number.isInteger(value[0]) && value[0] > 0 && value[0] <= 256000 &&
    Number.isInteger(value[1]) && value[1] > 0 && value[1] <= 64);
}

type Counts = [number, number, number];
function counts(value: unknown): Counts | null {
  if (!Array.isArray(value) || value.length !== 3) return null;
  const [a,b,c] = value;
  return [a,b,c].every(n => Number.isInteger(n) && n >= 0) && a+b+c <= 4096 ? [a,b,c] : null;
}

function pairCounts(value: unknown, devices: number) {
  if (!record(value) || Object.keys(value).length !== 3 || devices < 2) return null;
  const expected = devices * (devices - 1) / 2;
  const numa = counts(value.numa), pci = counts(value.pci), iommu = counts(value.iommu);
  if (!numa || !pci || !iommu || ![numa, pci, iommu].every(([a,b,c]) => a+b+c === expected)) return null;
  return {numa, pci, iommu};
}

export function parseInterfaces(value: unknown) {
  if (!record(value) || value.source !== "linux_class_partial" ||
      !Array.isArray(value.rows) || value.rows.length > 64) return null;
  const rows: {label: string; driver: string | null; total: number | null; used: number | null;
    gc: string | null; max: Link | null; current: Link | null; sensors?: Counts}[] = [];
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
    const max = row.max_link ?? null, current = row.snapshot.current_link ?? null;
    if (!validLink(max) || !validLink(current) ||
        (max && current && (current[0] > max[0] || current[1] > max[1]))) return null;
    const ips = row.graphics_ip_versions;
    let gc = null;
    if (ips != null) {
      if (driver !== "amdgpu" || !Array.isArray(ips) || ips.length < 1 || ips.length > 8) return null;
      let previous = 0;
      for (const ip of ips) {
        if (!Array.isArray(ip) || ip.length !== 3 || ip[0] === 0 ||
            !ip.every(n => Number.isInteger(n) && n >= 0 && n <= 255)) return null;
        const key = (ip[0] * 256 + ip[1]) * 256 + ip[2];
        if (key <= previous) return null;
        previous = key;
      }
      gc = ips.map(ip => ip.join(".")).join(", ");
    }
    const sensors = counts(row.sensor_inputs);
    rows.push({label, driver: version ? driver + " " + version : driver, total, used, gc, max, current,
      ...(sensors ? {sensors} : {})});
  }
  return rows;
}

export function acceleratorReport(value: unknown) {
  const rows = parseInterfaces(value);
  const summary = record(value) ? value.node_permissions : null;
  const pairs = rows && record(value) ? pairCounts(value.pairs, rows.length) : null;
  const unavailable = {rows, pairs, permissions:null};
  if (!rows || !record(summary) || Object.keys(summary).length !== 3) return unavailable;
  const {kfd, render, accel} = summary;
  const valid = (v: unknown): v is string => typeof v === "string" &&
    ["read_write", "denied", "missing", "unknown", "not_observed", "mixed"].includes(v);
  if (!valid(kfd) || kfd === "mixed" || !valid(render) || !valid(accel)) return unavailable;
  if (render !== "not_observed" && !rows.some(row => row.label.includes("DRM"))) return unavailable;
  if ((accel !== "not_observed") !== rows.some(row => row.label.includes("accel"))) return unavailable;
  return {rows, pairs, permissions:{kfd, render, accel}};
}

/** Native counts are observations. Never round invalid values into plausible hardware. */
export function inventoryCount(value: unknown, format: Intl.NumberFormat, min: number,
                               max = Number.MAX_SAFE_INTEGER): string | null {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= min && value <= max
    ? format.format(value) : null;
}
