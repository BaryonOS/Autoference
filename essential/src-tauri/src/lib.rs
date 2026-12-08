use autoference_core::{DiscoveryState, KnowledgeState, NativeStatus, ResourceAdmission};
use serde_json::{json, Value};
use autoference_storage::Inventory;
use tauri::Manager;

fn discovery(value: DiscoveryState) -> &'static str {
    match value {
        DiscoveryState::NotInspected => "not_inspected",
        DiscoveryState::Partial => "partial",
        DiscoveryState::Complete => "complete",
        DiscoveryState::Unavailable => "unavailable",
    }
}

#[tauri::command]
fn application_status() -> Value {
    let status = NativeStatus::current();
    json!({
        "schema": "essential-status-v1",
        "os": status.os,
        "architecture": status.architecture,
        "available_parallelism": status.available_parallelism,
        "hardware_discovery": discovery(status.hardware_discovery),
        "local_ai_discovery": discovery(status.local_ai_discovery),
        "admission": match status.admission {
            ResourceAdmission::Unknown => "unknown",
            ResourceAdmission::Rejected => "rejected",
            ResourceAdmission::Admitted => "admitted",
        },
        "knowledge": match status.knowledge {
            KnowledgeState::Unavailable => "unavailable",
            KnowledgeState::NoEligibleProfile => "no_eligible_profile",
            KnowledgeState::CandidateForLocalValidation => "candidate_for_local_validation",
        },
        "development_mode": status.development_mode,
        "research_transmission_enabled": status.research_transmission_enabled,
        "inference_enabled": status.inference_enabled,
    })
}

fn knowledge_json(inventory: Inventory) -> Value {
    let counts = match inventory {
        Inventory::Stored { generation, prefill, combined } =>
            json!({"gen": generation, "prefill": prefill, "combined": combined}),
        _ => Value::Null,
    };
    json!({
        "schema": "essential-local-knowledge-inventory-v1",
        "state": inventory.state(),
        "counts": counts,
        "compatibility_verified": false,
        "activation_enabled": false,
    })
}

#[tauri::command]
async fn local_knowledge_summary(app: tauri::AppHandle) -> Value {
    // The renderer supplies neither paths nor SQL. Only the existing default
    // engine location is inspected on desktop; other scopes need a reviewed
    // native selection mechanism. Mobile storage remains sandboxed.
    let path = if cfg!(any(target_os = "linux", target_os = "macos", target_os = "windows")) {
        app.path().home_dir().ok().map(|p| p.join("ai").join("autotuner-results").join("experiments.sqlite3"))
    } else { None };
    let inventory = match path {
        Some(path) => tauri::async_runtime::spawn_blocking(move || autoference_storage::inspect(&path))
            .await.unwrap_or(Inventory::Unavailable),
        None => Inventory::Unavailable,
    };
    // This diagnostic is available only in debug startup tests and carries
    // neither paths nor record contents.
    #[cfg(debug_assertions)]
    if std::env::var_os("AUTOFERENCE_STARTUP_PROBE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        eprintln!("essential-knowledge-ipc:{}", inventory.state());
    }
    knowledge_json(inventory)
}

#[tauri::command]
async fn local_runtime_inventory() -> Value {
    match tauri::async_runtime::spawn_blocking(autoference_core::discovery::runtime_inventory).await {
        Ok(result) => {
            #[cfg(debug_assertions)]
            if std::env::var_os("AUTOFERENCE_STARTUP_PROBE").as_deref() == Some(std::ffi::OsStr::new("1")) {
                eprintln!("essential-runtime-ipc:{}", result.scope);
            }
            json!({
            "schema": "essential-runtime-inventory-v1",
            "scope": result.scope,
            "truncated": result.truncated,
            "hints": result.hints.iter().map(|hint| json!({
                "runtime": hint.runtime,
                "binary_found": hint.binary_found,
            })).collect::<Vec<_>>(),
        })
        },
        Err(_) => json!({"schema":"essential-runtime-inventory-v1","scope":"unavailable","truncated":false,"hints":[]}),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![application_status, local_knowledge_summary, local_runtime_inventory])
        .run(tauri::generate_context!())
        .expect("Autoference Essential startup failed");
}
