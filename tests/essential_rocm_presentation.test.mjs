import assert from "node:assert/strict";
import test from "node:test";
import {parseRocmInventory, rocmInspectionState} from "../essential/frontend/rocm-presentation.js";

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
