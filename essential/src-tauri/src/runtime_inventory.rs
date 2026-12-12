//! Presentation of bounded local file observations, never execution authority.
use autoference_core::discovery::RuntimeInventory;
use serde_json::{json, Value};

pub(crate) fn project(result: RuntimeInventory) -> Value {
    let rocm = result.rocm;
    let compute = result.compute;
    json!({
        "schema": "essential-runtime-inventory-v1",
        "scope": result.scope,
        "truncated": result.truncated,
        "hints": result.hints.iter().map(|hint| json!({
            "runtime": hint.runtime,
            "binary_found": hint.binary_found,
        })).collect::<Vec<_>>(),
        "compute": {
            "schema": "essential-compute-files-v1",
            "platform": compute.platform,
            "truncated": compute.truncated,
            "compatibility_verified": false,
            "execution_verified": false,
            "execution_enabled": false,
            "rows": compute.rows.iter().map(|row| json!({
                "backend": row.backend,
                "runtime": row.runtime.as_str(),
                "ggml": row.ggml.map(|file| file.as_str()),
            })).collect::<Vec<_>>(),
        },
        "rocm": {
            "backend": "rocm_hip",
            "platform": rocm.platform,
            "scope": rocm.scope,
            "truncated": rocm.truncated,
            "hip_runtime": rocm.hip_runtime.as_str(),
            "llama_hip_backend": rocm.llama_hip_backend.as_str(),
            "tools": rocm.tools.iter().map(|hint| json!({
                "tool": hint.tool,
                "presence": hint.presence.as_str(),
            })).collect::<Vec<_>>(),
            "compatibility_verified": false,
            "execution_enabled": false,
        },
    })
}
