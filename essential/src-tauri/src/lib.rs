use autoference_core::{DiscoveryState, KnowledgeState, NativeStatus, ResourceAdmission};
use serde_json::{json, Value};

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![application_status])
        .run(tauri::generate_context!())
        .expect("Autoference Essential startup failed");
}
