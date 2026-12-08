fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "application_status",
                "local_knowledge_summary",
                "local_runtime_inventory",
            ]),
        ),
    )
    .expect("Tauri build configuration failed");
}
