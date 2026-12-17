fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "application_status",
                "local_knowledge_summary",
                "local_runtime_inventory",
                "hardware_inventory",
                "model_cache_inventory",
                "load_requirements",
                "save_requirements",
                "inspect_local_models",
                "inspect_selected_gguf",
                "inspect_selected_location",
                "inspect_selected_service",
                "analyze_local_learning",
                "prepare_runtime_trust",
                "confirm_runtime_trust",
                "revoke_runtime_trust",
                "run_reference_measurement",
                "reference_measurement_progress",
                "cancel_reference_measurement",
                "reference_time_limits",
            ]),
        ),
    )
    .expect("Tauri build configuration failed");
}
