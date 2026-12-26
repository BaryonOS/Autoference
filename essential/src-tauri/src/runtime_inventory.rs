//! Presentation of bounded local file observations, never execution authority.
use autoference_core::discovery::{compute, rocm, RuntimeInventory};
use serde_json::{json, Value};

pub(crate) fn project(result: RuntimeInventory) -> Value {
    if result.scope == "unsupported" {
        return with_files(
            result,
            rocm::RocmInventory::unavailable(),
            compute::ComputeFiles::unavailable(),
        );
    }
    with_files(result, rocm::inspect(), compute::inspect())
}

pub(crate) fn with_files(
    result: RuntimeInventory,
    rocm: rocm::RocmInventory,
    compute: compute::ComputeFiles,
) -> Value {
    json!({
        "schema": "essential-runtime-inventory-v1",
        "scope": result.scope,
        "truncated": result.truncated,
        "hints": result.hints.iter().map(|hint| json!({
            "runtime": hint.runtime,
            "binary_found": hint.presence == rocm::Presence::Found,
            "presence": hint.presence.as_str(),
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

#[test]
fn unknown_program_is_distinct_from_a_completed_negative_scan() {
    use autoference_core::discovery::{rocm::Presence, RuntimeHint};

    let result = RuntimeInventory {
        scope: "desktop_path_only",
        truncated: false,
        hints: vec![
            RuntimeHint { runtime: "jan", presence: Presence::Unknown },
            RuntimeHint { runtime: "ollama", presence: Presence::NotObserved },
            RuntimeHint { runtime: "llama_cpp", presence: Presence::Found },
        ],
    };
    let report = with_files(result, rocm::RocmInventory::unavailable(), compute::ComputeFiles::unavailable());
    assert_eq!(report["hints"], json!([
        {"runtime":"jan", "binary_found":false, "presence":"unknown"},
        {"runtime":"ollama", "binary_found":false, "presence":"not_observed"},
        {"runtime":"llama_cpp", "binary_found":true, "presence":"found"},
    ]));
}
