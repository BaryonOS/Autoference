import { acceleratorReport } from "./accelerator-presentation.js";
import { LocalChatPresentation } from "./chat-presentation.js";
import { computeFiles, computeInspection, rocmToolNames } from "./rocm-presentation.js";
// Presentation only. All inspection and storage operations are native commands.
type Language = "en" | "nl";
type View = "overview" | "device" | "needs" | "knowledge" | "runtimes" | "settings";
type Messages = Record<string, string>;
const messages: Record<Language, Messages> = {
  en: {
    skip: "Skip to content", subtitle: "Learn collectively. Optimize individually.",
    overview: "Overview", knowledge: "Local knowledge", runtimes: "Local AI", settings: "Settings",
    development: "Development build · offline research boundary",
    start: "GETTING STARTED", welcome: "Your local AI starts here",
    intro: "Check what this device already has before choosing or downloading a model.",
    boundary: "This development build cannot start inference, optimize a configuration or transmit research data.",
    platform: "Process platform", parallelism: "Available parallelism",
    knowledge_intro: "Inspect the existing research profile index.",
    learning_title: "Learn from local research",
    learning_intro: "Analyze the latest completed local Autoference session. No model is loaded, experiment started or data transmitted.",
    learning_scope: "Historical execution scope", learning_cpu: "CPU only", learning_hybrid: "GPU / hybrid",
    learning_run: "Train and evaluate local predictor",
    learning_model_note: "Choose a GGUF to train only if it matches the latest completed session. Files are hashed locally.",
    learning_model: "Check GGUF and train predictor",
    learning_matched: "The selected model matches the session.",
    learning_model_mismatch: "The selected model differs from the latest completed session. No training started.",
    learning_no_session: "No completed local research session.",
    learning_insufficient: "Too few distinct eligible configurations for separate training, calibration and evaluation.",
    learning_incompatible: "The latest session has incompatible or unverified scientific evidence.",
    learning_limit: "The session exceeds bounded analysis limits. No partial dataset was used.",
    learning_deadline: "Analysis reached its time limit; no prediction retained.",
    learning_validated: "Historical predictor passed its provisional held-out comparison.",
    learning_abstained: "The predictor did not pass its held-out comparison; no hypothesis recommended.",
    learning_cells: "Unique eligible configurations", learning_rows: "Eligible recorded measurements",
    learning_split: "Train / calibrate / evaluate", learning_mae: "Predictor / median baseline error",
    learning_coverage: "Predicted evaluation configurations", learning_interval: "Observed interval coverage",
    learning_hypothesis: "Untested historical configuration hypothesis",
    learning_no_hypothesis: "No supported untested hypothesis within the bounded historical search.",
    learning_caution: "Historical cold-screen predictions do not establish current compatibility, model quality or permission to execute. The stored incumbent is unchanged.",
    runtime_intro: "Check known executables without starting them.",
    rocm_title: "Compute platforms and AI libraries",
    libraries: "AI runtimes and translation layers", npu_files: "NPU libraries and frameworks",
    rocm_intro: "Each result describes a local file or Apple framework record. GGML modules are checked separately. A CUDA file can also come from a translation layer.",
    rocm_tools: "ROCm tools", rocm_hip_runtime: "ROCm / HIP (AMD) · HIP runtime library",
    rocm_llama_backend: "llama.cpp HIP backend library",
    rocm_scanned: "Local file inspection completed",
    rocm_limited: "Some locations or files could not be checked.",
    rocm_found: "File found", rocm_not_observed: "Not found within this inspection",
    rocm_unknown: "Unknown — inspection incomplete or unavailable",
    rocm_unsupported: "Not inspected on this operating system",
    rocm_caution: "Driver compatibility and inference have not been tested. GPU execution is not enabled. These results cannot start a workload on any device.",
    knowledge_scope: "The app reads profile counts from the default desktop index without changing it.",
    offline_cache_label: "Offline test cache",
    offline_cache_unconfigured: "Not configured",
    offline_cache_fixture_match: "Matching synthetic test data",
    offline_cache_local_fallback: "No usable test data",
    generation: "Generation", prefill: "Prompt processing", combined: "Combined objective",
    qualification: "Stored incumbents are not verified for this environment. Native scientific qualification, guarded activation and rollback are not available yet.",
    runtime_scope: "Autoference checks absolute folders in PATH and known library locations. It skips relative paths and empty entries and does not contact running services.",
    runtime_caution: "A found executable does not prove installation health, compatibility, manageability or optimization support. Nothing is executed or modified.",
    language: "App language",
    language_local: "Choose the app language. This setting stays on this device.",
    language_saved: "App language saved on this device.",
    language_session_only: "Language changed for this session; it could not be saved.",
    research_purpose_title: "Why Autoference exists",
    research_purpose: "Helping you choose and safely optimize local AI is the first intended benefit. The broader research studies hardware and software using controlled generated tests, not your personal activity.",
    research_exchange: "The future official app is intended to be free through informed reciprocal research participation. Only eligible research results within approved terms would be contributed. This build does not activate participation restrictions or research transmission.",
    research_boundary: "Validated research may eventually inform BaryonOS's native system-wide adaptation. On other operating systems Autoference is limited to local AI optimization and authorized, bounded, reversible experiments, not continuous system-wide tuning. These future benefits have not been established.",
    guide_title: "Set up local AI in three steps",
    guide_intro: "Tell us what you want to do, review what this device reports, and optionally look for existing local AI.",
    guide_goal: "Choose your goal",
    guide_device: "Review this device",
    guide_ai: "Check existing local AI (optional)",
    guide_goal_action: "Choose or update your preferences",
    guide_device_action: "Review device information",
    guide_ai_action: "View local AI options",
    guide_device_partial: "Partial device information available; not a safety check.",
    guide_reviewed: "Reviewed this session.",
    guide_device_unknown: "Device information is unavailable or unknown. You can still review it.",
    guide_ai_not_checked: "Local services have not been checked.",
    guide_ai_checking: "Checking local service metadata…",
    guide_ai_checked: "Metadata scan completed; compatibility is not verified.",
    guide_ai_unavailable: "Local service metadata is unavailable or unsupported.",
    guide_continue_device: "Next: review device",
    guide_continue_ai: "Next: view local AI options",
    guide_device_review: "Review the available information. Unknown values do not mean the hardware is absent. Continuing does not approve any workload.",
    needs_loading: "Loading local preferences…",
    needs_dirty: "Preferences changed but not saved.",
    needs_save_failed: "Preferences could not be saved. Your choices remain here; try saving again.",
    participation: "Research participation",
    policy: "Free through contribution is the intended future official product policy. Reviewed terms, participation enforcement and contribution transmission are not activated in this build. Existing MIT rights and local assets are unchanged.",
    refresh: "Check device", pending: "Checking the native application…",
    connected: "Native inspection completed.", failed: "Some native inspection results are unavailable. No absence or compatibility conclusion can be drawn.",
    unknown: "Unknown", missing: "Default database not found", not_initialized: "Profile index not initialized",
    unsupported_schema: "Unsupported schema — no profile access", unavailable: "Unavailable",
    empty: "No stored incumbent pointers", stored_unverified: "Stored incumbents found — not verified for use",
    desktop_path_only: "Limited desktop PATH scan", truncated: "Scan limited to the first 64 PATH entries",
    unsupported: "Inspection not supported on this platform",
    found: "Executable found", not_found: "Not detected in this scan",
    device: "Device",
    needs: "Your needs",
    device_intro: "Inspect CPU, memory and graphics.",
    needs_intro: "Tell us what you want to use AI for.",
    capabilities: "Hardware capabilities",
    cpu_model: "CPU model",
    cpu_features: "Detected CPU instructions",
    cpu_features_hint: "These checks describe this app process. A runtime may use different instructions.",
    cpu_packages: "Processor packages", numa_nodes: "NUMA nodes", cpu_l3: "Unified L3 caches",
    cpu_groups_hint: "Linux reports these groups for the system. The app may have access to fewer CPUs.",
    physical_cores: "Physical cores",
    logical_cpus: "Logical CPUs",
    ram_total: "Total RAM",
    graphics: "Graphics",
    accelerator_title: "Linux accelerator interfaces",
    node_intro: "This app checks read and write permissions without using the devices. The results apply to each group of interfaces and cannot confirm runtime support.",
    node_read_write: "Read and write permissions reported", node_denied: "Permission denied",
    node_mixed: "Results differ across nodes", node_unknown: "Unknown",
    node_missing: "Device node missing", node_not_observed: "No interface observed",
    accelerator_intro: "These kernel reports can overlap the graphics list. They do not confirm runtime compatibility or usable memory.",
    accelerator_empty: "No interfaces reported in this snapshot",
    accelerator_driver: "Kernel driver", accelerator_pool: "Reported VRAM pool", accelerator_used: "Used at inspection",
    accelerator_gc: "AMD graphics IP", accelerator_max: "PCIe maximum", accelerator_link: "PCIe at inspection",
    sensor_inputs: "Sensor input counts", sensor_temp: "Temperature", sensor_power: "Power", sensor_energy: "Energy",
    pair_intro: "Each pair of interfaces is counted once per group. Sharing a group does not guarantee access to another device’s memory.",
    pair_numa: "NUMA node", pair_pci: "PCI root", pair_iommu: "IOMMU group",
    pair_same: "Same", pair_different: "Different",
    resources: "Current resources",
    ram_available: "Available RAM",
    hardware_caution: "Hardware discovery is not a safety check. Available memory is a snapshot, not an authorized budget. Missing GPU memory may mean shared memory or unavailable information.",
    desktop_native_partial: "Partial native desktop inventory",
    partial: "Partial inventory",
    dedicated_memory: "Dedicated memory",
    used_memory: "Used dedicated memory (snapshot)",
    needs_privacy: "Choose your preferences. These stay on your device and are never research observations.",
    needs_caution: "Saving preferences does not install a model, authorize research or start inference. Model recommendations are not available in this build.",
    choose: "Choose…",
    save_needs: "Save preferences",
    needs_missing: "No saved preferences yet.",
    needs_loaded: "Saved preferences loaded.",
    needs_saved: "Preferences saved on this device.",
    needs_unavailable: "Local preferences are unavailable or invalid.",
    needs_saving: "Saving local preferences…",
    cache_title: "Known model locations",
    default_desktop_cache_hints: "Default desktop model-cache hints",
    directory_hint: "Directory found",
    cache_not_found: "Not detected at this location",
    cache_entries: "matching entries",
    cache_truncated: "Scan incomplete",
    gguf_title: "Local GGUF model",
    location_title: "Other local installations",
    location_intro: "Count GGUF files in a folder or check a runtime filename and its execute bits. Enter an expected SHA-256 to compare the file locally. Compatibility remains unknown.",
    location_matched: "SHA-256 matches the value you entered. The source remains unverified.",
    location_mismatch: "SHA-256 mismatch. Check the runtime file and the expected value.",
    location_large: "The runtime file exceeds the 1 GiB limit for checksum comparison.",
    location_folder: "Check model folder", location_runtime: "Check runtime file",
    trust_title: "Runtime trust",
    trust_intro: "Autoference copies a runtime and the libraries beside it into its private folder. A copy can only start after you trust it here. Nothing runs while copying.",
    runtime_folder_choose: "Choose a folder…", runtime_folder_temporary: "Use temporary storage for this session",
    runtime_folder_default: "Runtimes and trust decisions are kept in Autoference's standard folder.",
    runtime_folder_chosen: "Runtimes and trust decisions are kept in the folder you chose.",
    runtime_folder_temporary_used: "Temporary storage for this session: copies and trust decisions are lost when you sign out or restart.",
    runtime_folder_refused: "This folder cannot be used:",
    runtime_folder_unavailable: "The runtime folder could not be checked.",
    runtime_folder_cancelled: "No folder was chosen.",
    "runtime-folder-unreadable": "Autoference cannot read which folder you chose. Choose a folder again.",
    trust_choose: "Copy and review a runtime", trust_dialog_title: "Trust this runtime copy?",
    trust_digest: "Closure digest (SHA-256)", trust_backend: "Backend", trust_revision: "Declared revision",
    trust_decision: "This is your own decision, not a signature. Autoference has not verified who built this runtime. Trust only a runtime you obtained yourself from a source you rely on.",
    trust_cancel: "Cancel", trust_confirm: "Trust this copy", trust_revoke: "Revoke trust in this copy",
    trust_granted: "You trust this copy. It may start.", trust_revoked: "Trust revoked. This copy can no longer start.",
    trust_declined: "Not trusted. The copy stays unverified and cannot start.",
    trust_unknown: "This copy is no longer waiting for a decision. Copy the runtime again.",
    trust_revoked_before: "This copy was revoked earlier. Revocation is permanent.",
    reference_title: "CPU reference measurement",
    reference_intro: "Measures the model you checked with the runtime copy you trusted, on the CPU, inside a limited and temporary system scope. Nothing is shared.",
    reference_limit: "Maximum time", reference_minutes: "Minutes", reference_minutes_unit: "minutes", reference_up_to: "up to",
    reference_limit_quick: "Quick", reference_limit_standard: "Standard", reference_limit_extended: "Extended", reference_limit_manual: "Advanced: set the minutes yourself",
    reference_recommended: "recommended; not yet calibrated on measurements",
    reference_limit_note: "The measurement stops as soon as it is complete; this time is only an upper limit. A run that does not finish in time is not kept.",
    reference_limit_invalid: "Choose one of the time limits, or a whole number of minutes within the allowed range.",
    reference_inference_disabled: "Measurements are switched off in this build. Nothing starts.",
    reference_limits_unavailable: "The time limits could not be read, so no measurement can start.",
    reference_run: "Run reference measurement", reference_cancel: "Stop measuring",
    reference_running: "Measuring on the CPU. Completed steps:", reference_cancelling: "Stopping and cleaning up…",
    reference_done: "Measurement finished. The runtime has stopped and its limits were removed.",
    reference_weaker: "CPU sets were not available, so the run was limited by CPU quota and affinity. That isolation is weaker.",
    reference_estimate_unavailable: "Autoference cannot estimate the memory this model needs on the CPU, so it does not start a measurement.",
    reference_memory_insufficient: "There is not enough free memory for this model above the reserve kept for the rest of the system, so no measurement starts. Close other programs or choose a smaller model.",
    reference_cpu_reserve_unavailable: "This measurement needs at least three CPU cores, one of which stays free for your system. Fewer are available here.",
    reference_prompt_unavailable: "The runtime did not return a usable tokenization of the test prompt. Nothing was measured.",
    reference_model_not_selected: "Check a single GGUF file under Models first.",
    reference_runtime_not_selected: "Copy and trust a runtime above first.",
    reference_busy: "A measurement is already running.",
    reference_systemd_run_missing: "This system has no service manager to limit the run. Nothing ran.",
    reference_scope_unavailable: "Your session's service manager could not start a limited scope. Nothing ran.",
    reference_scope_not_delegated: "Your session's service manager does not hand over CPU, memory and process limits. Nothing ran without limits.",
    reference_runtime_untrusted: "This runtime copy is not trusted. Trust it above first.",
    reference_runtime_revoked: "Trust in this runtime copy was revoked. It cannot start.",
    reference_trust_unavailable: "The trust decisions could not be read. Nothing ran.",
    reference_recovery_required: "An earlier run was interrupted. Recovery is needed before a new measurement.",
    reference_cancelled: "Measurement stopped. The runtime has stopped and nothing was kept.",
    reference_teardown_failed: "The measurement ended, but cleanup could not be confirmed. Restart the computer before measuring again.",
    reference_failed: "The measurement stopped. Nothing was kept.",
    "runtime-symlink": "The runtime folder contains a link that cannot be copied safely.",
    "runtime-link-escapes": "A library link points outside the runtime folder.",
    "runtime-not-elf": "A runtime file is not a 64-bit Linux program or library.",
    "runtime-not-private": "Autoference's folder can be opened by other users. Autoference does not change it; allow only yourself to open it.",
    "runtime-unsupported": "Autoference cannot check its folder on this system yet, so it does not import or run a runtime here.",
    "runtime-ancestor-group-writable": "A parent directory of Autoference's folder is group-writable.",
    "runtime-ancestor-world-writable": "A parent directory of Autoference's folder is world-writable.",
    "runtime-ancestor-owner": "A parent directory of Autoference's folder is owned by another user.",
    "runtime-executable-not-member": "Choose the runtime program itself, such as llama-server.",
    location_count: "GGUF entries at inspection", location_skipped: "Some entries were skipped.",
    location_limit: "The inspection limit was reached.", location_match: "Filename match",
    location_mode: "An execute bit was set.", location_no_mode: "No execute bit was set.",
    location_folder_error: "Choose an accessible local folder without links.",
    location_runtime_error: "Choose a regular local runtime file without links and with a recognized name, such as llama-server.",
    location_expired: "The result expired. Check the location again to refresh it.",
    inspection_busy: "Another local task is active. Try again when it finishes.",
    gguf_intro: "Enter a full path in the native window. For a split model, add each part in order. Autoference reads and hashes the files locally after confirmation. No upload or inference.",
    gguf_choose: "Choose GGUF file",
    gguf_pending: "Model inspection in progress. You can cancel in the native window.",
    gguf_checked: "File structure checked and SHA-256 computed.",
    gguf_matched: "File structure checked. Each SHA-256 matches the value you entered.",
    gguf_checksum: "Enter exactly 64 hexadecimal characters for each file or leave all SHA-256 fields blank.",
    gguf_mismatch: "SHA-256 mismatch. Check the files, their order and the expected values before using this model.",
    gguf_done: "The declared context meets the reference minimum. Runtime capacity and quality remain unverified.",
    gguf_short: "The declared context is too short for the reference run. Choose a model with a longer context.",
    gguf_missing: "The file reports no usable context length. The reference run requires a declared minimum.",
    gguf_minimum: "Reference minimum in tokens",
    gguf_kv: "Estimated Q8_0 KV cache at the reference minimum (bytes)",
    gguf_kv_limit: "The cache estimate excludes model weights and working memory.",
    gguf_ram: "RAM for CPU inference at inspection",
    gguf_ram_short: "Too little RAM after the safety reserve. The cache alone would use all remaining memory or more.",
    gguf_ram_open: "The cache alone left room after the safety reserve. Total memory needs are unknown.",
    gguf_ram_unknown: "Could not check available RAM.",
    gguf_peak: "Estimated peak RAM for CPU inference (bytes)",
    gguf_peak_note: "The peak includes model files, cache and working memory for Q8_0 with Flash Attention, batch 256 and microbatch 64.",
    gguf_peak_short: "The estimated peak exceeds the CPU budget of 91% of RAM left after the safety reserve.",
    gguf_peak_open: "The estimate was within 91% of RAM left after the safety reserve. Process limits remain unverified.",
    gguf_pressure: "Memory and I/O pressure at inspection",
    gguf_pressure_high: "Pressure exceeded the CPU limits. Check again when the system is less busy.",
    gguf_pressure_low: "Both readings were within the CPU limits.",
    gguf_pressure_unknown: "Could not verify both pressure readings.",
    gguf_cancelled: "Inspection cancelled.",
    gguf_location: "Choose an accessible local GGUF file without links on ext, XFS, Btrfs or tmpfs. If the file moved, select it again.",
    gguf_timeout: "Inspection timed out. Try again when storage is less busy.",
    gguf_split: "Check the GGUF parts. Select every part of the same model once, in order.",
    gguf_invalid: "Could not verify the file structure. Check for an incomplete, changed or unsupported file.",
    gguf_version: "GGUF version",
    gguf_files: "Files checked",
    gguf_bytes: "Total size in bytes",
    gguf_tensors: "Tensors",
    gguf_context: "Reported context in tokens",
    cache_caution: "Counts are directory-entry hints, not verified or unique installed models. Custom paths and linked directories may be missed.",
    need_task: "Main use",
    option_task_general: "Everyday questions",
    option_task_writing: "Writing and translation",
    option_task_coding: "Programming",
    option_task_study: "Learning and studying",
    option_task_analysis: "Analysis and reasoning",
    need_language: "Preferred AI language",
    option_language_en: "English",
    option_language_nl: "Dutch",
    option_language_multilingual: "Multiple languages",
    need_priority: "Speed or quality",
    option_priority_speed: "Speed",
    option_priority_balanced: "Balanced",
    option_priority_quality: "Quality",
    need_modality: "Required input",
    option_modality_text: "Text",
    option_modality_vision: "Images and text",
    option_modality_voice: "Voice",
    need_storage: "Model storage budget",
    need_responsiveness: "Device responsiveness",
    option_responsiveness_high: "Keep device responsive",
    option_responsiveness_balanced: "Balanced",
    option_responsiveness_dedicated: "More resources for AI",
    services_title: "Running local services and models",
    services_intro: "Check the documented default loopback endpoints. Only metadata requests are sent; no models are started or loaded.",
    inspect_models: "Check local services",
    fixed_loopback_metadata: "Default loopback endpoints inspected",
    custom_service_intro: "For a different port, choose one service and confirm its address in the native window. A service can forward requests elsewhere.",
    inspect_service: "Check one local service",
    selected_loopback_metadata: "Selected service inspected. Where models run is unknown.",
    service_cancelled: "Service check cancelled.",
    shortlist_expired: "Check the service again to update the expired model list.",
    service_endpoint_error: "Enter 127.0.0.1 or [::1] followed by a colon and a port from 1 to 65535.",
    service_expired: "Service metadata expired. Check the service again to refresh it.",
    local_service_no_metadata: "No local service returned usable model metadata. Check that your local service is running and accessible, then try again.",
    metadata_responded: "Metadata response received — service identity not independently verified",
    authentication_required: "Authentication required — not inspected",
    invalid_response: "Unrecognized metadata response",
    model_loaded: "Reported loaded",
    model_not_loaded: "Reported not loaded",
    model_loaded_unknown: "Loaded state unknown",
    model_bytes: "Reported model size",
    model_kind: "Reported model type",
    model_kind_llm: "Language model", model_kind_embedding: "Embedding model",
    model_kind_decision: "Decision model",
    model_parameters: "Reported parameters", model_context: "Reported maximum context",
    model_bits: "Reported bits per weight", model_vision: "Reported image input",
    model_tools: "Reported tool use", model_yes: "Yes", model_no: "No",
    model_characteristics_caution: "Provider metadata, not verified compatibility or quality evidence.",
    model_compatibility: "Compatibility not verified",
    openai_compatible: "OpenAI-compatible endpoint (unidentified)",
    chat_title: "Local chat",
    chat_privacy: "Private AI conversation content is not research data. Chat requires a verified local model and guarded runtime; this build cannot accept or send prompts.",
    no_verified_recommendation: "No model recommendation yet: runtime compatibility, model suitability and memory admission have not been verified.",
    shortlist_title: "Model metadata hypotheses",
    shortlist_caution: "These are local service reports, not verified compatibility, quality, ownership or installation evidence. No model is selected. Reported local size is not a download or memory estimate.",
    shortlist_check: "Check local services after saving preferences to see unverified hypotheses.",
    shortlist_stale: "Preferences changed. Save them and check local services again to refresh hypotheses.",
    shortlist_preferences_missing: "Save your preferences and check local services again.",
    shortlist_preferences_unavailable: "Saved preferences are unavailable; no hypotheses can be shown.",
    shortlist_metadata_unavailable: "No usable local service metadata was received. This does not establish that no model exists.",
    shortlist_unavailable: "The metadata hypotheses are unavailable or invalid; no recommendation.",
    shortlist_insufficient_metadata: "Insufficient reported metadata; no recommendation.",
    shortlist_no_matching_hints: "No matching hints in the inspected entries. Other models or services may exist.",
    shortlist_unqualified_hypothesis: "One plausible metadata hypothesis. Not selected or verified.",
    shortlist_ambiguous_hypotheses: "Several plausible metadata hypotheses. No ranking or selection.",
    shortlist_plausible: "Plausible from reported metadata",
    shortlist_needs_evidence: "Needs more evidence",
    shortlist_reported_incompatible: "Reported mismatch — not a verified incompatibility finding",
    shortlist_reported_match: "Reported match",
    shortlist_unknown: "Unknown",
    shortlist_reported_mismatch: "Reported mismatch",
    service_empty: "No model entries reported",
    service_truncated: "Inventory incomplete",
  },
  nl: {
    skip: "Naar inhoud", subtitle: "Samen leren. Individueel optimaliseren.",
    overview: "Overzicht", knowledge: "Lokale kennis", runtimes: "Lokale AI", settings: "Instellingen",
    development: "Ontwikkelversie · offline onderzoeksgrens",
    start: "AAN DE SLAG", welcome: "Hier begint jouw lokale AI",
    intro: "Controleer eerst wat dit apparaat al heeft voordat je een model kiest of downloadt.",
    boundary: "Deze ontwikkelversie kan geen inferentie starten, configuratie optimaliseren of onderzoeksgegevens verzenden.",
    platform: "Procesplatform", parallelism: "Beschikbare paralleliteit",
    knowledge_intro: "Bekijk de bestaande onderzoeksprofielindex.",
    learning_title: "Leren van lokaal onderzoek",
    learning_intro: "Analyseer de laatst afgeronde lokale Autoference-sessie. Er wordt geen model geladen, experiment gestart of data verzonden.",
    learning_scope: "Historische uitvoeringsvorm", learning_cpu: "Alleen CPU", learning_hybrid: "GPU / hybride",
    learning_run: "Lokale voorspeller trainen en evalueren",
    learning_model_note: "Train alleen als het gekozen GGUF-model overeenkomt met de laatste afgeronde sessie. De bestanden worden lokaal gehasht.",
    learning_model: "GGUF controleren en voorspeller trainen",
    learning_matched: "Het gekozen model komt overeen met de sessie.",
    learning_model_mismatch: "Het gekozen model wijkt af van de laatste afgeronde sessie. De training is niet gestart.",
    learning_no_session: "Geen afgeronde lokale onderzoekssessie.",
    learning_insufficient: "Te weinig unieke geschikte configuraties voor gescheiden training, kalibratie en evaluatie.",
    learning_incompatible: "De laatste sessie heeft incompatibel of niet-geverifieerd wetenschappelijk bewijs.",
    learning_limit: "De sessie overschrijdt de analyselimieten. Geen gedeeltelijke dataset gebruikt.",
    learning_deadline: "De analyse heeft de tijdslimiet bereikt; geen voorspelling behouden.",
    learning_validated: "Historische voorspeller voldoet aan de voorlopige vergelijking op achtergehouden gegevens.",
    learning_abstained: "De voorspeller voldoet niet aan de vergelijking op achtergehouden gegevens; geen hypothese aanbevolen.",
    learning_cells: "Unieke geschikte configuraties", learning_rows: "Geschikte vastgelegde metingen",
    learning_split: "Training / kalibratie / evaluatie", learning_mae: "Voorspelfout model / mediaanreferentie",
    learning_coverage: "Voorspelde evaluatieconfiguraties", learning_interval: "Waargenomen intervaldekking",
    learning_hypothesis: "Nog niet geteste historische configuratiehypothese",
    learning_no_hypothesis: "Geen onderbouwde ongeteste hypothese binnen de begrensde historische zoekruimte.",
    learning_caution: "Historische cold-screenvoorspellingen bewijzen geen actuele compatibiliteit, modelkwaliteit of toestemming voor uitvoering. Het opgeslagen beste profiel blijft ongewijzigd.",
    runtime_intro: "Controleer bekende uitvoerbare bestanden zonder ze te starten.",
    rocm_title: "Rekenplatforms en AI-bibliotheken",
    libraries: "AI-runtimes en vertaallagen", npu_files: "NPU-bibliotheken en frameworks",
    rocm_intro: "Elk resultaat gaat over een lokaal bestand of de gegevens van een Apple-framework. GGML-modules worden apart gecontroleerd. Een CUDA-bestand kan ook van een vertaallaag zijn.",
    rocm_tools: "ROCm-hulpmiddelen", rocm_hip_runtime: "ROCm / HIP (AMD) · HIP-runtimebibliotheek",
    rocm_llama_backend: "HIP-backendbibliotheek van llama.cpp",
    rocm_scanned: "Lokale bestandscontrole voltooid",
    rocm_limited: "Sommige locaties of bestanden konden niet worden gecontroleerd.",
    rocm_found: "Bestand gevonden", rocm_not_observed: "Niet gevonden binnen deze controle",
    rocm_unknown: "Onbekend — controle onvolledig of niet beschikbaar",
    rocm_unsupported: "Niet gecontroleerd op dit besturingssysteem",
    rocm_caution: "Compatibiliteit van stuurprogramma’s en inferentie zijn niet getest. GPU-uitvoering is uitgeschakeld. Deze resultaten kunnen op geen enkel apparaat een taak starten.",
    knowledge_scope: "De app leest profielaantallen uit de standaardindex op dit apparaat zonder die index te wijzigen.",
    offline_cache_label: "Offline testcache",
    offline_cache_unconfigured: "Niet ingesteld",
    offline_cache_fixture_match: "Passende synthetische testgegevens",
    offline_cache_local_fallback: "Geen bruikbare testgegevens",
    generation: "Generatie", prefill: "Promptverwerking", combined: "Gecombineerd doel",
    qualification: "Opgeslagen voorkeursprofielen zijn niet voor deze omgeving geverifieerd. Native wetenschappelijke kwalificatie, beveiligde activatie en rollback zijn nog niet beschikbaar.",
    runtime_scope: "Autoference controleert absolute mappaden in PATH en bekende bibliotheeklocaties. Relatieve paden en lege vermeldingen worden overgeslagen. De app maakt hierbij geen verbinding met actieve diensten.",
    runtime_caution: "Een gevonden uitvoerbaar bestand bewijst geen werkende installatie, compatibiliteit, beheerbaarheid of optimalisatieondersteuning. Er wordt niets gestart of gewijzigd.",
    language: "App-taal",
    language_local: "Kies de app-taal. Deze instelling blijft op dit apparaat.",
    language_saved: "App-taal op dit apparaat opgeslagen.",
    language_session_only: "Taal gewijzigd voor deze sessie; opslaan is niet gelukt.",
    research_purpose_title: "Waarom Autoference bestaat",
    research_purpose: "Je helpen lokale AI te kiezen en veilig te optimaliseren is het eerste beoogde voordeel. Het bredere onderzoek bestudeert hardware en software met gecontroleerde, gegenereerde tests, niet je persoonlijke activiteiten.",
    research_exchange: "De toekomstige officiële app is bedoeld als gratis applicatie door geïnformeerde, wederkerige onderzoeksdeelname. Alleen geschikte onderzoeksresultaten binnen goedgekeurde voorwaarden zouden worden bijgedragen. Deze versie activeert geen deelnamebeperkingen of onderzoeksverzending.",
    research_boundary: "Gevalideerd onderzoek kan uiteindelijk bijdragen aan de eigen systeemwijde aanpassing van BaryonOS. Op andere besturingssystemen beperkt Autoference zich tot lokale AI-optimalisatie en toegestane, begrensde, omkeerbare experimenten, niet continue systeemwijde optimalisatie. Deze toekomstige voordelen zijn nog niet aangetoond.",
    guide_title: "Lokale AI voorbereiden in drie stappen",
    guide_intro: "Geef aan wat je wilt doen, bekijk wat dit apparaat meldt en zoek eventueel naar bestaande lokale AI.",
    guide_goal: "Kies je doel",
    guide_device: "Bekijk dit apparaat",
    guide_ai: "Controleer bestaande lokale AI (optioneel)",
    guide_goal_action: "Kies of wijzig je voorkeuren",
    guide_device_action: "Bekijk apparaatinformatie",
    guide_ai_action: "Bekijk lokale AI-opties",
    guide_device_partial: "Gedeeltelijke apparaatinformatie beschikbaar; geen veiligheidscontrole.",
    guide_reviewed: "Deze sessie bekeken.",
    guide_device_unknown: "Apparaatinformatie ontbreekt of is onbekend. Je kunt deze wel bekijken.",
    guide_ai_not_checked: "Lokale diensten zijn nog niet gecontroleerd.",
    guide_ai_checking: "Metadata van lokale diensten controleren…",
    guide_ai_checked: "Metadatascan afgerond; compatibiliteit is niet geverifieerd.",
    guide_ai_unavailable: "Metadata van lokale diensten is niet beschikbaar of wordt niet ondersteund.",
    guide_continue_device: "Volgende: bekijk het apparaat",
    guide_continue_ai: "Volgende: bekijk lokale AI-opties",
    guide_device_review: "Bekijk de beschikbare informatie. Onbekende waarden betekenen niet dat hardware ontbreekt. Doorgaan geeft geen toestemming voor uitvoering.",
    needs_loading: "Lokale voorkeuren laden…",
    needs_dirty: "Voorkeuren gewijzigd maar niet opgeslagen.",
    needs_save_failed: "Voorkeuren konden niet worden opgeslagen. Je keuzes blijven hier staan; probeer het opnieuw.",
    participation: "Onderzoeksdeelname",
    policy: "Gratis door bij te dragen is het beoogde beleid van de toekomstige officiële applicatie. Goedgekeurde voorwaarden, verplichte deelname en gegevensverzending zijn in deze versie niet geactiveerd. Bestaande MIT-rechten en lokale bestanden blijven ongewijzigd.",
    refresh: "Apparaat controleren", pending: "Native applicatie controleren…",
    connected: "Native inspectie afgerond.", failed: "Een deel van de native inspectie is niet beschikbaar. Er kan geen afwezigheid of compatibiliteit worden vastgesteld.",
    unknown: "Onbekend", missing: "Standaarddatabase niet gevonden", not_initialized: "Profielindex niet geïnitialiseerd",
    unsupported_schema: "Schema niet ondersteund — geen profieltoegang", unavailable: "Niet beschikbaar",
    empty: "Geen opgeslagen verwijzingen naar voorkeursprofielen", stored_unverified: "Voorkeursprofielen gevonden — niet geverifieerd voor gebruik",
    desktop_path_only: "Beperkte desktop-PATH-scan", truncated: "Scan beperkt tot de eerste 64 PATH-vermeldingen",
    unsupported: "Inspectie niet ondersteund op dit platform",
    found: "Uitvoerbaar bestand gevonden", not_found: "Niet gedetecteerd tijdens deze scan",
    device: "Apparaat",
    needs: "Jouw wensen",
    device_intro: "Bekijk processor, geheugen en grafische hardware.",
    needs_intro: "Geef aan waarvoor je AI wilt gebruiken.",
    capabilities: "Hardwarecapaciteiten",
    cpu_model: "Processormodel",
    cpu_features: "Gedetecteerde CPU-instructies",
    cpu_features_hint: "Deze controle geldt voor het proces van deze app. Een runtime kan andere instructies gebruiken.",
    cpu_packages: "Processorpakketten", numa_nodes: "NUMA-knooppunten", cpu_l3: "Gecombineerde L3-caches",
    cpu_groups_hint: "Linux meldt deze groepen voor het systeem. De app heeft mogelijk toegang tot minder CPU’s.",
    physical_cores: "Fysieke cores",
    logical_cpus: "Logische CPU's",
    ram_total: "Totaal RAM",
    graphics: "Grafische hardware",
    accelerator_title: "Linux-interfaces voor versnellers",
    node_intro: "De app controleert lees- en schrijfrechten zonder de apparaten te gebruiken. De uitkomst geldt per groep interfaces en zegt niet of een runtime werkt.",
    node_read_write: "Lees- en schrijfrechten gemeld", node_denied: "Toegang geweigerd",
    node_mixed: "Verschillende uitkomsten per apparaatbestand", node_unknown: "Onbekend",
    node_missing: "Apparaatbestand ontbreekt", node_not_observed: "Geen interface waargenomen",
    accelerator_intro: "Deze kernelgegevens kunnen dezelfde apparaten beschrijven als de grafische lijst. Compatibiliteit en bruikbaar geheugen zijn nog onbekend.",
    accelerator_empty: "Geen interfaces gemeld in deze momentopname",
    accelerator_driver: "Kernelstuurprogramma", accelerator_pool: "Gemeld VRAM", accelerator_used: "In gebruik bij controle",
    accelerator_gc: "Grafische IP-versie van AMD", accelerator_max: "PCIe-maximum", accelerator_link: "PCIe bij controle",
    sensor_inputs: "Aantal sensoringangen", sensor_temp: "Temperatuur", sensor_power: "Vermogen", sensor_energy: "Energie",
    pair_intro: "Elk paar interfaces telt één keer per groep. Een gedeelde groep garandeert geen toegang tot het geheugen van een ander apparaat.",
    pair_numa: "NUMA-knooppunt", pair_pci: "PCI-hoofdbus", pair_iommu: "IOMMU-groep",
    pair_same: "Gelijk", pair_different: "Verschillend",
    resources: "Actuele resources",
    ram_available: "Beschikbaar RAM",
    hardware_caution: "Hardwaredetectie is geen veiligheidscontrole. Beschikbaar geheugen is een momentopname, geen toegestaan budget. Onbekend GPU-geheugen kan gedeeld geheugen of ontbrekende informatie betekenen.",
    desktop_native_partial: "Gedeeltelijke native desktopinventarisatie",
    partial: "Gedeeltelijke inventarisatie",
    dedicated_memory: "Eigen videogeheugen",
    used_memory: "Gebruikt eigen videogeheugen (momentopname)",
    needs_privacy: "Kies je voorkeuren. Deze blijven op je apparaat en worden nooit als onderzoekswaarnemingen gebruikt.",
    needs_caution: "Voorkeuren opslaan installeert geen model, geeft geen onderzoekstoestemming en start geen inferentie. Modelaanbevelingen zijn nog niet beschikbaar.",
    choose: "Kies…",
    save_needs: "Voorkeuren opslaan",
    needs_missing: "Nog geen opgeslagen voorkeuren.",
    needs_loaded: "Opgeslagen voorkeuren geladen.",
    needs_saved: "Voorkeuren op dit apparaat opgeslagen.",
    needs_unavailable: "Lokale voorkeuren zijn niet beschikbaar of ongeldig.",
    needs_saving: "Lokale voorkeuren opslaan…",
    cache_title: "Bekende modellocaties",
    default_desktop_cache_hints: "Aanwijzingen uit standaard desktopmodelcaches",
    directory_hint: "Map gevonden",
    cache_not_found: "Niet gedetecteerd op deze locatie",
    cache_entries: "passende vermeldingen",
    cache_truncated: "Scan onvolledig",
    gguf_title: "Lokaal GGUF-model",
    location_title: "Andere lokale installaties",
    location_intro: "Tel GGUF-bestanden in een map of controleer de bestandsnaam en uitvoerbits van een runtime. Vul de verwachte SHA-256 in om het bestand lokaal te vergelijken. Compatibiliteit blijft onbekend.",
    location_matched: "SHA-256 komt overeen met de ingevoerde waarde. De bron is nog niet geverifieerd.",
    location_mismatch: "SHA-256 komt niet overeen. Controleer het runtimebestand en de verwachte waarde.",
    location_large: "Het runtimebestand is groter dan de limiet van 1 GiB voor de controlesom.",
    location_folder: "Modelmap controleren", location_runtime: "Runtimebestand controleren",
    trust_title: "Vertrouwen in runtimes",
    trust_intro: "Autoference kopieert een runtime en de bibliotheken ernaast naar zijn privémap. Een kopie kan pas starten nadat u die hier vertrouwt. Tijdens het kopiëren wordt niets uitgevoerd.",
    runtime_folder_choose: "Map kiezen…", runtime_folder_temporary: "Tijdelijke opslag gebruiken voor deze sessie",
    runtime_folder_default: "Runtimes en vertrouwensbeslissingen staan in de standaardmap van Autoference.",
    runtime_folder_chosen: "Runtimes en vertrouwensbeslissingen staan in de map die je koos.",
    runtime_folder_temporary_used: "Tijdelijke opslag voor deze sessie: kopieën en vertrouwensbeslissingen verdwijnen bij afmelden of herstarten.",
    runtime_folder_refused: "Deze map kan niet worden gebruikt:",
    runtime_folder_unavailable: "De runtimemap kon niet worden gecontroleerd.",
    runtime_folder_cancelled: "Er is geen map gekozen.",
    "runtime-folder-unreadable": "Autoference kan niet lezen welke map je koos. Kies opnieuw een map.",
    trust_choose: "Runtime kopiëren en beoordelen", trust_dialog_title: "Deze runtimekopie vertrouwen?",
    trust_digest: "Samenvatting van de bestanden (SHA-256)", trust_backend: "Backend", trust_revision: "Opgegeven revisie",
    trust_decision: "Dit is uw eigen beslissing, geen handtekening. Autoference heeft niet gecontroleerd wie deze runtime heeft gebouwd. Vertrouw alleen een runtime die u zelf hebt verkregen uit een bron waarop u vertrouwt.",
    trust_cancel: "Annuleren", trust_confirm: "Deze kopie vertrouwen", trust_revoke: "Vertrouwen in deze kopie intrekken",
    trust_granted: "U vertrouwt deze kopie. Die mag starten.", trust_revoked: "Vertrouwen ingetrokken. Deze kopie kan niet meer starten.",
    trust_declined: "Niet vertrouwd. De kopie blijft ongecontroleerd en kan niet starten.",
    trust_unknown: "Deze kopie wacht niet meer op een beslissing. Kopieer de runtime opnieuw.",
    trust_revoked_before: "Het vertrouwen in deze kopie is eerder ingetrokken. Intrekken is definitief.",
    reference_title: "CPU-referentiemeting",
    reference_intro: "Meet het gecontroleerde model met de vertrouwde runtimekopie, op de CPU, binnen een begrensde en tijdelijke systeemomgeving. Er wordt niets gedeeld.",
    reference_limit: "Maximale tijd", reference_minutes: "Minuten", reference_minutes_unit: "minuten", reference_up_to: "maximaal",
    reference_limit_quick: "Snel", reference_limit_standard: "Standaard", reference_limit_extended: "Uitgebreid", reference_limit_manual: "Geavanceerd: zelf minuten instellen",
    reference_recommended: "aanbevolen; nog niet gekalibreerd op metingen",
    reference_limit_note: "De meting stopt zodra ze klaar is; deze tijd is alleen een bovengrens. Een meting die niet op tijd klaar is, wordt niet bewaard.",
    reference_limit_invalid: "Kies een van de tijdslimieten, of een heel aantal minuten binnen het toegestane bereik.",
    reference_inference_disabled: "Metingen staan in deze versie uit. Er start niets.",
    reference_limits_unavailable: "De tijdslimieten konden niet worden gelezen, dus er kan geen meting starten.",
    reference_run: "Referentiemeting uitvoeren", reference_cancel: "Meting stoppen",
    reference_running: "Meting op de CPU bezig. Voltooide stappen:", reference_cancelling: "Stoppen en opruimen…",
    reference_done: "Meting voltooid. De runtime is gestopt en de grenzen zijn verwijderd.",
    reference_weaker: "CPU-sets waren niet beschikbaar, dus de meting werd begrensd met een CPU-quotum en affiniteit. Die isolatie is zwakker.",
    reference_estimate_unavailable: "Autoference kan het geheugen dat dit model op de CPU nodig heeft niet schatten en start daarom geen meting.",
    reference_memory_insufficient: "Er is niet genoeg vrij geheugen voor dit model boven de reserve voor de rest van het systeem, dus er start geen meting. Sluit andere programma's of kies een kleiner model.",
    reference_cpu_reserve_unavailable: "Deze meting heeft minstens drie CPU-kernen nodig, waarvan er één vrij blijft voor je systeem. Hier zijn er minder beschikbaar.",
    reference_prompt_unavailable: "De runtime gaf geen bruikbare tokenisatie van de testprompt terug. Er is niets gemeten.",
    reference_model_not_selected: "Controleer eerst één GGUF-bestand onder Modellen.",
    reference_runtime_not_selected: "Kopieer en vertrouw eerst hierboven een runtime.",
    reference_busy: "Er loopt al een meting.",
    reference_systemd_run_missing: "Dit systeem heeft geen servicebeheer om de meting te begrenzen. Er is niets uitgevoerd.",
    reference_scope_unavailable: "Het servicebeheer van uw sessie kon geen begrensde omgeving starten. Er is niets uitgevoerd.",
    reference_scope_not_delegated: "Het servicebeheer van uw sessie geeft geen CPU-, geheugen- en procesgrenzen door. Er is niets zonder grenzen uitgevoerd.",
    reference_runtime_untrusted: "Deze runtimekopie wordt niet vertrouwd. Vertrouw haar eerst hierboven.",
    reference_runtime_revoked: "Het vertrouwen in deze runtimekopie is ingetrokken. Ze kan niet starten.",
    reference_trust_unavailable: "De vertrouwensbeslissingen konden niet worden gelezen. Er is niets uitgevoerd.",
    reference_recovery_required: "Een eerdere meting is onderbroken. Eerst is herstel nodig.",
    reference_cancelled: "Meting gestopt. De runtime is gestopt en er is niets bewaard.",
    reference_teardown_failed: "De meting is beëindigd, maar het opruimen kon niet worden bevestigd. Start de computer opnieuw voordat u opnieuw meet.",
    reference_failed: "De meting is gestopt. Er is niets bewaard.",
    "runtime-symlink": "De runtimemap bevat een koppeling die niet veilig kan worden gekopieerd.",
    "runtime-link-escapes": "Een bibliotheekkoppeling wijst naar buiten de runtimemap.",
    "runtime-not-elf": "Een runtimebestand is geen 64-bits Linux-programma of -bibliotheek.",
    "runtime-not-private": "De map van Autoference kan door andere gebruikers worden geopend. Autoference wijzigt dat niet; geef alleen jezelf toegang.",
    "runtime-unsupported": "Autoference kan zijn map op dit systeem nog niet controleren en importeert of start hier dus geen runtime.",
    "runtime-ancestor-group-writable": "Een bovenliggende map van de map van Autoference is schrijfbaar voor de groep.",
    "runtime-ancestor-world-writable": "Een bovenliggende map van de map van Autoference is schrijfbaar voor iedereen.",
    "runtime-ancestor-owner": "Een bovenliggende map van de map van Autoference is van een andere gebruiker.",
    "runtime-executable-not-member": "Kies het runtimeprogramma zelf, zoals llama-server.",
    location_count: "GGUF-vermeldingen bij controle", location_skipped: "Sommige vermeldingen zijn overgeslagen.",
    location_limit: "De controlelimiet is bereikt.", location_match: "Bestandsnaam komt overeen met",
    location_mode: "Er was een uitvoerbit ingesteld.", location_no_mode: "Er was geen uitvoerbit ingesteld.",
    location_folder_error: "Kies een toegankelijke lokale map zonder koppelingen.",
    location_runtime_error: "Kies een lokaal runtimebestand zonder koppelingen en met een bekende naam, zoals llama-server.",
    location_expired: "Het resultaat is verlopen. Controleer de locatie opnieuw voor een actueel resultaat.",
    inspection_busy: "Er loopt al een lokale taak. Probeer het opnieuw zodra die klaar is.",
    gguf_intro: "Voer het volledige pad in het systeemvenster in. Voeg bij een gesplitst model alle delen op volgorde toe. Na bevestiging leest en hasht Autoference de bestanden lokaal. Geen upload of inferentie.",
    gguf_choose: "GGUF-bestand kiezen",
    gguf_pending: "Modelcontrole bezig. Je kunt annuleren in het systeemvenster.",
    gguf_checked: "Bestandsstructuur gecontroleerd en SHA-256 berekend.",
    gguf_matched: "Bestandsstructuur gecontroleerd. Elke SHA-256 komt overeen met de ingevoerde waarde.",
    gguf_checksum: "Vul per bestand precies 64 hexadecimale tekens in of laat alle SHA-256-velden leeg.",
    gguf_mismatch: "SHA-256 komt niet overeen. Controleer de bestanden, de volgorde en de verwachte waarden voordat je dit model gebruikt.",
    gguf_done: "De gemelde context voldoet aan het referentieminimum. Runtimecapaciteit en kwaliteit zijn nog onbekend.",
    gguf_short: "De gemelde context is te klein voor de referentietest. Kies een model met een langere context.",
    gguf_missing: "Het bestand vermeldt geen bruikbare contextlengte. De referentietest vereist een opgegeven minimum.",
    gguf_minimum: "Referentieminimum in tokens",
    gguf_kv: "Geschatte Q8_0 KV-cache bij het referentieminimum (bytes)",
    gguf_kv_limit: "De schatting voor de cache is exclusief modelgewichten en werkgeheugen.",
    gguf_ram: "RAM voor CPU-inferentie bij controle",
    gguf_ram_short: "Te weinig RAM na aftrek van de veiligheidsreserve. Alleen de cache vraagt al het resterende geheugen of meer.",
    gguf_ram_open: "Na aftrek van de veiligheidsreserve en de cache bleef er RAM over. Het totale geheugengebruik is onbekend.",
    gguf_ram_unknown: "Het beschikbare RAM kon niet worden gecontroleerd.",
    gguf_peak: "Geschat piekverbruik van RAM voor CPU-inferentie (bytes)",
    gguf_peak_note: "De piekschatting omvat modelbestanden, cache en werkgeheugen voor Q8_0 met Flash Attention, batch 256 en microbatch 64.",
    gguf_peak_short: "Het geschatte piekverbruik is hoger dan 91% van het RAM dat na de veiligheidsreserve overblijft.",
    gguf_peak_open: "De schatting bleef binnen 91% van het RAM dat na de veiligheidsreserve overblijft. Proceslimieten zijn nog onbekend.",
    gguf_pressure: "Geheugen- en I/O-druk bij controle",
    gguf_pressure_high: "De druk was te hoog voor de CPU-test. Controleer opnieuw als het systeem minder belast is.",
    gguf_pressure_low: "Beide metingen bleven binnen de grenzen voor de CPU-test.",
    gguf_pressure_unknown: "De druk kon niet voor beide bronnen worden vastgesteld.",
    gguf_cancelled: "Controle geannuleerd.",
    gguf_location: "Kies een toegankelijk lokaal GGUF-bestand zonder koppelingen op ext, XFS, Btrfs of tmpfs. Kies het opnieuw als het verplaatst is.",
    gguf_timeout: "De controle duurde te lang. Probeer het opnieuw als de opslag minder druk is.",
    gguf_split: "Controleer de GGUF-delen. Kies alle delen van hetzelfde model één keer, in de juiste volgorde.",
    gguf_invalid: "Bestandsstructuur niet bevestigd. Controleer of het bestand compleet, ongewijzigd en van een ondersteund type is.",
    gguf_version: "GGUF-versie",
    gguf_files: "Gecontroleerde bestanden",
    gguf_bytes: "Totale grootte in bytes",
    gguf_tensors: "Tensoren",
    gguf_context: "Gemelde context in tokens",
    cache_caution: "Aantallen zijn aanwijzingen uit mapvermeldingen, geen geverifieerde of unieke geïnstalleerde modellen. Aangepaste paden en gekoppelde mappen kunnen ontbreken.",
    need_task: "Belangrijkste toepassing",
    option_task_general: "Dagelijkse vragen",
    option_task_writing: "Schrijven en vertalen",
    option_task_coding: "Programmeren",
    option_task_study: "Leren en studeren",
    option_task_analysis: "Analyse en redeneren",
    need_language: "Gewenste AI-taal",
    option_language_en: "Engels",
    option_language_nl: "Nederlands",
    option_language_multilingual: "Meerdere talen",
    need_priority: "Snelheid of kwaliteit",
    option_priority_speed: "Snelheid",
    option_priority_balanced: "Gebalanceerd",
    option_priority_quality: "Kwaliteit",
    need_modality: "Benodigde invoer",
    option_modality_text: "Tekst",
    option_modality_vision: "Afbeeldingen en tekst",
    option_modality_voice: "Spraak",
    need_storage: "Opslagbudget voor modellen",
    need_responsiveness: "Reactievermogen apparaat",
    option_responsiveness_high: "Apparaat soepel houden",
    option_responsiveness_balanced: "Gebalanceerd",
    option_responsiveness_dedicated: "Meer ruimte voor AI",
    services_title: "Draaiende lokale diensten en modellen",
    services_intro: "Controleer de gedocumenteerde standaard-loopbackendpoints. Er worden alleen metadata opgevraagd; geen modellen gestart of geladen.",
    inspect_models: "Lokale diensten controleren",
    fixed_loopback_metadata: "Standaard-loopbackendpoints gecontroleerd",
    custom_service_intro: "Kies voor een afwijkende poort één dienst en bevestig het adres in het systeemvenster. Een dienst kan verzoeken doorsturen.",
    inspect_service: "Eén lokale dienst controleren",
    selected_loopback_metadata: "Gekozen dienst gecontroleerd. Waar de modellen draaien is onbekend.",
    service_cancelled: "Dienstcontrole geannuleerd.",
    shortlist_expired: "Controleer de dienst opnieuw om de verlopen modellenlijst te verversen.",
    service_endpoint_error: "Vul 127.0.0.1 of [::1] in, gevolgd door een dubbele punt en een poort van 1 tot en met 65535.",
    service_expired: "De metadata zijn verlopen. Controleer de dienst opnieuw voor actuele gegevens.",
    local_service_no_metadata: "Geen lokale dienst heeft bruikbare modelmetadata teruggegeven. Controleer of je lokale dienst draait en bereikbaar is. Probeer het daarna opnieuw.",
    metadata_responded: "Metadata ontvangen — dienstidentiteit niet onafhankelijk geverifieerd",
    authentication_required: "Authenticatie vereist — niet geïnspecteerd",
    invalid_response: "Onbekende metadatarespons",
    model_loaded: "Volgens dienst geladen",
    model_not_loaded: "Volgens dienst niet geladen",
    model_loaded_unknown: "Laadstatus onbekend",
    model_bytes: "Gerapporteerde modelgrootte",
    model_kind: "Gerapporteerd modeltype",
    model_kind_llm: "Taalmodel", model_kind_embedding: "Embeddingmodel",
    model_kind_decision: "Beslismodel",
    model_parameters: "Gerapporteerde parameters", model_context: "Gerapporteerde maximale context",
    model_bits: "Gerapporteerde bits per gewicht", model_vision: "Gerapporteerde beeldinvoer",
    model_tools: "Gerapporteerd toolgebruik", model_yes: "Ja", model_no: "Nee",
    model_characteristics_caution: "Metadata van de dienst, geen geverifieerd compatibiliteits- of kwaliteitsbewijs.",
    model_compatibility: "Compatibiliteit niet geverifieerd",
    openai_compatible: "OpenAI-compatibel endpoint (niet geïdentificeerd)",
    chat_title: "Lokale chat",
    chat_privacy: "Privégesprekken met AI zijn geen onderzoeksgegevens. Chat vereist een geverifieerd lokaal model en bewaakte runtime; deze versie kan geen prompts aannemen of versturen.",
    no_verified_recommendation: "Nog geen modelaanbeveling: runtimecompatibiliteit, modelgeschiktheid en geheugenbudget zijn niet geverifieerd.",
    shortlist_title: "Modelhypothesen uit metadata",
    shortlist_caution: "Dit zijn meldingen van lokale diensten, geen bewijs van compatibiliteit, kwaliteit, eigendom of installatie. Er is geen model geselecteerd. De gemelde lokale omvang is geen schatting van download- of geheugengebruik.",
    shortlist_check: "Sla je voorkeuren op en controleer lokale diensten om ongeverifieerde hypothesen te bekijken.",
    shortlist_stale: "Voorkeuren gewijzigd. Sla ze op en controleer lokale diensten opnieuw voor actuele hypothesen.",
    shortlist_preferences_missing: "Sla je voorkeuren op en controleer lokale diensten opnieuw.",
    shortlist_preferences_unavailable: "Opgeslagen voorkeuren zijn niet beschikbaar; geen hypothesen.",
    shortlist_metadata_unavailable: "Geen bruikbare metadata van lokale diensten ontvangen. Dit betekent niet dat er geen model bestaat.",
    shortlist_unavailable: "Metadatahypothesen zijn niet beschikbaar of ongeldig; geen aanbeveling.",
    shortlist_insufficient_metadata: "Onvoldoende gerapporteerde metadata; geen aanbeveling.",
    shortlist_no_matching_hints: "Geen passende aanwijzingen in de bekeken vermeldingen. Er kunnen andere modellen of diensten bestaan.",
    shortlist_unqualified_hypothesis: "Eén plausibele metadatahypothese. Niet geselecteerd of geverifieerd.",
    shortlist_ambiguous_hypotheses: "Meerdere plausibele metadatahypothesen. Geen rangschikking of selectie.",
    shortlist_plausible: "Plausibel op basis van gemelde metadata",
    shortlist_needs_evidence: "Meer bewijs nodig",
    shortlist_reported_incompatible: "Gemelde afwijking — geen bewezen incompatibiliteit",
    shortlist_reported_match: "Gemelde overeenkomst",
    shortlist_unknown: "Onbekend",
    shortlist_reported_mismatch: "Gemelde afwijking",
    service_empty: "Geen modelvermeldingen gerapporteerd",
    service_truncated: "Inventarisatie onvolledig",
  },
};
interface Status {
  schema: "essential-status-v1";
  os: string;
  architecture: string;
  available_parallelism: number | null;
  development_mode: true;
  research_transmission_enabled: false;
  inference_enabled: false;
}
type KnowledgeState = "missing" | "not_initialized" | "unsupported_schema" | "unavailable" | "empty" | "stored_unverified";
interface Knowledge {
  schema: "essential-local-knowledge-inventory-v1";
  state: KnowledgeState;
  counts: Record<"gen" | "prefill" | "combined", number> | null;
  offline_collective?: unknown;
  compatibility_verified: false;
  activation_enabled: false;
}
interface LearningReport {
  schema:"essential-local-learning-v1"; state:string; scope:"cpu"|"hybrid";
  model_match_required:boolean;
  source:"latest_completed_local_session"; objective:"cold_screen_combined";
  eligible_rows:number; unique_cells:number;
  evaluation:{training:number;calibration:number;evaluated:number;predicted:number;
    kernel_mae_with_fallback:number;median_mae:number;interval_coverage:number|null;accepted:boolean}|null;
  hypothesis:{parameter:string;value:number;prediction:number;lower:number;upper:number}|null;
  compatibility_verified:false;activation_enabled:false;research_transmission_enabled:false;
}
const runtimeNames = {
  llama_cpp: "llama.cpp", ollama: "Ollama", lm_studio: "LM Studio CLI",
  jan: "Jan", gpt4all: "GPT4All", open_webui: "Open WebUI",
} as const;
type RuntimeId = keyof typeof runtimeNames;
interface RuntimeInventory {
  schema: "essential-runtime-inventory-v1";
  scope: "desktop_path_only" | "unavailable" | "unsupported";
  truncated: boolean;
  hints: {runtime: RuntimeId; binary_found: boolean}[];
  rocm?: unknown;
  compute?: unknown;
}
interface Hardware {
  schema: "essential-hardware-v1";
  accelerator_interfaces?: unknown;
  processor?: unknown;
  source: string;
  capabilities?: {cpu_models: string[]; logical_cpus: number | null; physical_cores: number | null;
    ram_total_bytes: number | null; gpu_state: string;
    gpus: {vendor: string | null; model: string | null; dedicated_memory_bytes: number | null}[]};
  resources?: {ram_available_bytes: number | null; gpu_used_dedicated_memory_bytes: (number | null)[]; admission: "unknown"};
}
interface CacheInventory {
  schema: "essential-model-cache-v1";
  scope: string;
  hints: {provider: string; state: string; entries: number; truncated: boolean}[];
}
const cacheNames: Record<string,string> = {ollama:"Ollama",hugging_face:"Hugging Face",lm_studio:"LM Studio",jan:"Jan",gpt4all:"GPT4All"};
const fields = ["task","language","priority","modality","storage","responsiveness"] as const;
type Requirements = Record<typeof fields[number],string>;
interface NeedsResponse {
  schema: "essential-requirements-v1";
  state: "loaded" | "missing" | "unavailable";
  requirements: Requirements | null;
}
interface ServiceModels {
  schema: "essential-local-models-v1"; scope: string; inference_enabled: false; download_enabled: false;
  shortlist_state?: unknown; shortlist?: unknown;
  services: {provider: string; state: string; truncated: boolean;
    manageability?: string; optimization?: string;
    models: {provider?: string; compatibility?: string; name: string; size_bytes: number | null; architecture: string | null;
      quantization: string | null; format: string | null; kind: string; loaded: boolean | null;
      parameters_reported?: string | null; max_context_tokens?: number | null;
      bits_per_weight_reported?: string | null; vision_reported?: boolean | null;
      tool_use_reported?: boolean | null}[]}[];
}
declare global {
  interface Window { __TAURI__?: { core: { invoke<T>(command: string, args?: Record<string,unknown>): Promise<T> } } }
}
const element = (id: string): HTMLElement => {
  const node = document.getElementById(id);
  if (!node) throw new Error("Missing presentation element");
  return node;
};
// Only a presentation preference is persisted by the webview. AI requirements
// continue to use the native, validated local preferences contract.
const languageKey = "autoference.ui-language.v1";
let language: Language = "en";
let languageState = "language_local";
try {
  const saved = window.localStorage.getItem(languageKey);
  if (saved === "en" || saved === "nl") {
    language = saved;
    languageState = "language_saved";
  }
} catch { languageState = "language_session_only"; }
const chatPresentation = new LocalChatPresentation(element("chat-presentation"), language);
let connection = "pending";
let status: Status | null = null;
let knowledge: Knowledge | null = null;
let localLearning:LearningReport|null=null;
let learningState="unknown";
let learningBusy=false;
let inventory: RuntimeInventory | null = null;
let hardware: Hardware | null = null;
let caches: CacheInventory | null = null;
interface ReferenceLimits {
  schema: "essential-reference-time-limits-v1"; presets: {name: string; minutes: number}[];
  manual_minutes: [number, number]; recommended: string; recommendation_calibrated: boolean; inference_enabled: boolean;
}
let referenceLimits: ReferenceLimits | null = null;
let needsState = "needs_loading";
let deviceReviewed = false;
let localModels: ServiceModels | null = null;
// Presentation-only revision: never show hypotheses computed for older preferences.
let needsRevision = 0;
let shortlistRevision: number | null = null;
let modelServiceState = "unknown";
let modelScanBusy = false;
let inventoryRevision = 0;
let view: View = "overview";
const views: View[] = ["overview", "device", "needs", "knowledge", "runtimes", "settings"];
const t = (key: string) => messages[language][key] ?? messages[language].unknown;
function memory(bytes: number | null | undefined): string {
  return typeof bytes === "number" && Number.isFinite(bytes) && bytes >= 0
    ? new Intl.NumberFormat(language, {maximumFractionDigits: 2}).format(bytes / 1073741824) + " GiB" : t("unknown");
}
function paintLearning():void{
  element("learning-model").hidden=status?.os!=="linux";
  const matched=localLearning?.model_match_required &&
    ["learning_insufficient","learning_validated","learning_abstained"].includes(learningState);
  element("learning-state").textContent=(matched?t("learning_matched")+" ":"")+t(learningState);
  const list=element("learning-details");list.replaceChildren();
  const report=localLearning;if(!report)return;
  const number=(n:number|null):string=>typeof n==="number"&&Number.isFinite(n)
    ?new Intl.NumberFormat(language,{maximumFractionDigits:2}).format(n):t("unknown");
  const add=(name:string,value:string):void=>{
    const term=document.createElement("dt");term.textContent=t(name);
    const description=document.createElement("dd");description.textContent=value;
    list.append(term,description);
  };
  add("learning_scope",t(report.scope==="cpu"?"learning_cpu":"learning_hybrid"));
  add("learning_rows",number(report.eligible_rows));add("learning_cells",number(report.unique_cells));
  if(report.evaluation){
    const e=report.evaluation;
    add("learning_split",[e.training,e.calibration,e.evaluated].map(number).join(" / "));
    add("learning_mae",number(e.kernel_mae_with_fallback)+" / "+number(e.median_mae));
    add("learning_coverage",number(e.predicted)+" / "+number(e.evaluated));
    add("learning_interval",e.interval_coverage===null?t("unknown"):number(e.interval_coverage*100)+"%");
  }
  if(report.hypothesis){
    const h=report.hypothesis;
    add("learning_hypothesis",h.parameter+" = "+number(h.value)+" · "+number(h.prediction)+" ["+number(h.lower)+" – "+number(h.upper)+"]");
  }else if(report.evaluation?.accepted){add("learning_hypothesis",t("learning_no_hypothesis"));}
}
function validLearning(report:LearningReport):boolean{
  const {eligible_rows:rows,unique_cells:cells,evaluation:e,hypothesis:h,state}=report;
  const count=(n:number)=>Number.isSafeInteger(n)&&n>=0;
  const metric=(n:number)=>Number.isFinite(n)&&n>=0;
  if(Object.keys(report).length!==13||!count(rows)||rows>1024||!count(cells)||cells>512||cells>rows)return false;
  if(state==="learning_insufficient")return e===null&&h===null;
  if(state!=="learning_validated"&&state!=="learning_abstained")
    return rows===0&&cells===0&&e===null&&h===null;
  if(!e||Object.keys(e).length!==8||e.accepted!==(state==="learning_validated")||
    ![e.training,e.calibration,e.evaluated,e.predicted].every(count)||
    e.training+e.calibration+e.evaluated!==cells||e.predicted>e.evaluated||
    !metric(e.kernel_mae_with_fallback)||!metric(e.median_mae))return false;
  if(e.predicted===0 ? e.interval_coverage!==null||e.accepted :
    e.interval_coverage===null||!metric(e.interval_coverage)||e.interval_coverage>1)return false;
  return h===null||(e.accepted&&Object.keys(h).length===5&&Number.isSafeInteger(h.value)&&
    ["threads","threads_batch","batch","ubatch","gpu_layers","poll","poll_batch","n_cpu_moe",
      "moe_cache","draft_max","draft_ubatch","draft_threads"].includes(h.parameter)&&
    [h.lower,h.prediction,h.upper].every(metric)&&h.lower<=h.prediction&&h.prediction<=h.upper);
}
async function analyzeLearning(matchGguf=false):Promise<void>{
  if(learningBusy||matchGguf&&status?.os!=="linux")return;
  learningBusy=true;
  const revision=inventoryRevision;
  const button=element("learn-local") as HTMLButtonElement;
  const selected=element("learn-gguf") as HTMLButtonElement;
  const scope=element("learning-execution") as HTMLSelectElement;
  button.disabled=selected.disabled=scope.disabled=true;
  localLearning=null;learningState="pending";paintLearning();
  try{
    const bridge=window.__TAURI__?.core;if(!bridge)throw new Error("Native bridge unavailable");
    const result=await bridge.invoke<LearningReport>("analyze_local_learning",{
      scope:scope.value,matchGguf,dutch:language==="nl"});
    if(result.schema!=="essential-local-learning-v1"||result.scope!==scope.value||
      result.model_match_required!==matchGguf||
      result.source!=="latest_completed_local_session"||result.objective!=="cold_screen_combined"||
      result.compatibility_verified!==false||result.activation_enabled!==false||
      result.research_transmission_enabled!==false||!validLearning(result))throw new Error("Unexpected learning response");
    if(["learning_insufficient","learning_validated","learning_abstained"].includes(result.state)){
      localLearning=result;
    }else if(!["learning_incompatible","learning_no_session","learning_limit","learning_deadline",
      "unsupported_schema","unavailable","missing","unsupported"].includes(result.state)
      &&!(matchGguf&&result.state==="learning_model_mismatch"))throw new Error("Invalid learning state");
    learningState=result.state;
  }catch(reason){
    learningState=reason==="learning_busy"?"inspection_busy":matchGguf?ggufFailure(reason):"unavailable";
  }finally{
    learningBusy=false;button.disabled=selected.disabled=scope.disabled=false;
    if(revision!==inventoryRevision){localLearning=null;learningState="unknown";}
    paintLearning();
    if(revision===inventoryRevision&&view==="knowledge")(matchGguf?selected:button).focus();
  }
}
function paintProcessor(value: unknown): void {
  const cpu = objectRecord(value) ? value : null;
  const arch = status?.architecture;
  const allowed = arch === "x86" || arch === "x86_64"
    ? ["SSE2", "SSSE3", "SSE4.1", "SSE4.2", "AVX", "AVX2", "FMA", "AVX-512F"]
    : arch === "aarch64" && status?.os === "linux" ? ["NEON", "DotProd", "FP16", "SVE", "SVE2"] : [];
  const features = cpu?.process_features;
  element("cpu-features").textContent = Array.isArray(features) && features.length > 0 &&
    features.length <= allowed.length && new Set(features).size === features.length &&
    features.every(feature => allowed.includes(feature)) ? features.join(", ") : t("unknown");

  element("linux-cpu-groups").hidden = status?.os !== "linux";
  const groups = status?.os === "linux" && objectRecord(cpu?.linux_groups) ? cpu.linux_groups : null;
  const count = (n: unknown, limit: number) => typeof n === "number" && Number.isInteger(n) &&
    n > 0 && n <= limit ? String(n) : t("unknown");
  element("cpu-packages").textContent = count(groups?.packages, 1024);
  element("numa-nodes").textContent = count(groups?.numa_nodes, 1024);
  element("cpu-l3").textContent = count(groups?.unified_l3, 1024 * 16);
}
function paintHardware(): void {
  const cap = hardware?.capabilities, res = hardware?.resources;
  element("hardware-state").textContent = t(hardware?.source ?? "unknown");
  element("cpu-model").textContent = cap?.cpu_models?.join(" / ") || t("unknown");
  paintProcessor(hardware?.source === "desktop_native_partial" && res?.admission === "unknown"
    ? hardware.processor : null);
  element("physical-cores").textContent = String(cap?.physical_cores ?? t("unknown"));
  element("logical-cpus").textContent = String(cap?.logical_cpus ?? t("unknown"));
  element("ram-total").textContent = memory(cap?.ram_total_bytes);
  element("ram-available").textContent = memory(res?.ram_available_bytes);
  element("gpu-state").textContent = t(cap?.gpu_state ?? "unknown");
  const list = element("gpu-list"); list.replaceChildren();
  for (const [i,gpu] of (cap?.gpus ?? []).entries()) {
    const item = document.createElement("article");
    item.className = "gpu-card";
    const title = document.createElement("strong");
    title.textContent = [gpu.vendor,gpu.model].filter(Boolean).join(" / ") || t("unknown");
    const detail = document.createElement("p");
    detail.textContent = t("dedicated_memory") + ": " + memory(gpu.dedicated_memory_bytes) + " · " +
      t("used_memory") + ": " + memory(res?.gpu_used_dedicated_memory_bytes?.[i]);
    item.append(title,detail); list.append(item);
  }
  const {rows:interfaces, permissions, pairs} = acceleratorReport(hardware?.accelerator_interfaces);
  const showPermissions = status?.os === "linux" && hardware?.source === "desktop_native_partial" &&
    res?.admission === "unknown";
  for (const kind of ["kfd","render","accel"] as const) {
    element("node-" + kind).textContent = t(showPermissions && permissions ? "node_" + permissions[kind] : "unknown");
  }
  element("accelerator-section").hidden = status?.os !== "linux";
  element("interface-pairs").hidden = !interfaces || interfaces.length < 2;
  for (const kind of ["numa","pci","iommu"] as const) {
    const counts = pairs?.[kind];
    element("pair-" + kind).textContent = counts ?
      [t("pair_same") + " " + counts[0], t("pair_different") + " " + counts[1],
        t("unknown") + " " + counts[2]].join(" · ") : t("unknown");
  }
  element("accelerator-state").textContent = t(!interfaces ? "unknown" : interfaces.length ? "partial" : "accelerator_empty");
  const devices = element("accelerator-list");
  devices.replaceChildren();
  const link = (pair: [number,number] | null) => pair ?
    (pair[0] / 1000).toLocaleString(language) + " GT/s ×" + pair[1] : t("unknown");
  for (const device of interfaces ?? []) {
    const item = document.createElement("article");
    item.className = "gpu-card";
    const title = document.createElement("strong");
    title.textContent = [device.label, t("accelerator_driver"), device.driver ?? t("unknown")].join(" · ");
    const detail = document.createElement("p");
    detail.textContent = [t("accelerator_pool"), memory(device.total), t("accelerator_used"), memory(device.used)].join(" · ");
    item.append(title, detail);
    if (device.gc) {
      const gc = document.createElement("p");
      gc.textContent = t("accelerator_gc") + " · " + device.gc;
      item.append(gc);
    }
    if (device.max || device.current) {
      const pci = document.createElement("p");
      pci.textContent = [t("accelerator_max"), link(device.max), t("accelerator_link"), link(device.current)].join(" · ");
      item.append(pci);
    }
    if (device.sensors) {
      const inputs = document.createElement("p");
      const [temperature, power, energy] = device.sensors;
      inputs.textContent = [t("sensor_inputs"), t("sensor_temp") + " " + temperature,
        t("sensor_power") + " " + power, t("sensor_energy") + " " + energy].join(" · ");
      item.append(inputs);
    }
    devices.append(item);
  }
}
function paintCaches(): void {
  element("cache-state").textContent = t(caches?.scope ?? "unknown");
  const list = element("cache-list"); list.replaceChildren();
  for (const h of caches?.hints ?? []) {
    if (!Object.prototype.hasOwnProperty.call(cacheNames,h.provider)) continue;
    const label = document.createElement("dt"); label.textContent = cacheNames[h.provider];
    const value = document.createElement("dd");
    value.textContent = t(h.state === "not_found" ? "cache_not_found" : h.state) +
      (h.state === "directory_hint" ? " · " + h.entries + " " + t("cache_entries") : "") +
      (h.truncated ? " · " + t("cache_truncated") : "");
    list.append(label,value);
  }
}
type ReportedFit = "reported_match" | "unknown" | "reported_mismatch";
type ModelHypothesis = "plausible" | "needs_evidence" | "reported_incompatible";
type ShortlistEntry = {
  hypothesis: ModelHypothesis;
  task_fit: ReportedFit; language_fit: ReportedFit; modality_fit: ReportedFit;
  storage_fit: ReportedFit; context_fit: ReportedFit;
};
const shortlistKey = (source: string, name: string): string => JSON.stringify([source,name]);
const objectRecord = (value: unknown): value is Record<string,unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);
const fit = (value: unknown): value is ReportedFit =>
  value === "reported_match" || value === "unknown" || value === "reported_mismatch";
const hypothesis = (value: unknown): value is ModelHypothesis =>
  value === "plausible" || value === "needs_evidence" || value === "reported_incompatible";

function readLocalShortlist(value: unknown): {reason:string; entries:Map<string,ShortlistEntry>} | null {
  // Read only the existing Rust presentation contract. Any unexpected authority
  // or malformed entry invalidates the entire optional shortlist.
  if (!objectRecord(value) || value.selected !== null || value.qualified_recommendation !== false ||
      value.catalogue_exhaustive !== false || value.download_authorized !== false ||
      value.execution_authorized !== false || typeof value.reason !== "string" ||
      !["insufficient_metadata","no_matching_hints","unqualified_hypothesis","ambiguous_hypotheses"].includes(value.reason) ||
      !Array.isArray(value.entries) || value.entries.length > 3*256) return null;
  const entries = new Map<string,ShortlistEntry>();
  for (const raw of value.entries) {
    if (!objectRecord(raw) || typeof raw.source !== "string" ||
        !["ollama","lm_studio","openai_compatible"].includes(raw.source) ||
        typeof raw.name !== "string" || !raw.name || [...raw.name].length > 256 ||
        raw.compatibility !== "not_verified" || raw.license_verified !== false ||
        raw.download_authorized !== false || raw.execution_authorized !== false ||
        !hypothesis(raw.hypothesis) || !fit(raw.task_fit) || !fit(raw.language_fit) ||
        !fit(raw.modality_fit) || !fit(raw.storage_fit) || !fit(raw.context_fit)) return null;
    const key = shortlistKey(raw.source,raw.name);
    if (entries.has(key)) return null;
    entries.set(key,{
      hypothesis:raw.hypothesis,task_fit:raw.task_fit,
      language_fit:raw.language_fit,modality_fit:raw.modality_fit,storage_fit:raw.storage_fit,
      context_fit:raw.context_fit
    });
  }
  const rows = [...entries.values()];
  const plausible = rows.filter(row => row.hypothesis === "plausible").length;
  const reason = plausible > 1 ? "ambiguous_hypotheses" : plausible === 1 ? "unqualified_hypothesis" :
    rows.some(row => row.hypothesis === "needs_evidence") ? "insufficient_metadata" : "no_matching_hints";
  return value.reason === reason ? {reason,entries} : null;
}

function serviceUnchecked(): boolean {
  return ["unknown","service_cancelled","service_endpoint_error","inspection_busy"].includes(modelServiceState);
}

function paintShortlist(): Map<string,ShortlistEntry> {
  const status = element("shortlist-state");
  let message = "shortlist_check";
  let result: ReturnType<typeof readLocalShortlist> = null;
  if (localModels) {
    if (shortlistRevision !== needsRevision || !savedNeeds()) {
      message = savedNeeds() ? "shortlist_stale" :
        needsState === "needs_unavailable" ? "shortlist_preferences_unavailable" : "shortlist_preferences_missing";
    } else if (localModels.shortlist_state === "available") {
      if (localModels.services.some(service => service.state === "metadata_responded"))
        result = readLocalShortlist(localModels.shortlist);
      if (result) {
        const entries = result.entries;
        const keys = localModels.services.flatMap(service =>
          service.models.map(model => shortlistKey(service.provider,model.name)));
        if (entries.size !== keys.length || new Set(keys).size !== keys.length ||
            keys.some(key => !entries.has(key))) result = null;
      }
      message = result ? "shortlist_"+result.reason : "shortlist_unavailable";
    } else if (typeof localModels.shortlist_state === "string" &&
        ["preferences_missing","preferences_unavailable","metadata_unavailable","unavailable"].includes(localModels.shortlist_state) &&
        localModels.shortlist === null) {
      message = "shortlist_"+localModels.shortlist_state;
    } else message = "shortlist_unavailable";
  } else if (modelServiceState === "pending") message = "pending";
  else if (modelServiceState === "service_expired") message = "shortlist_expired";
  else if (!serviceUnchecked()) message = "shortlist_metadata_unavailable";
  if (status.textContent !== t(message)) status.textContent = t(message);
  return result?.entries ?? new Map();
}

function validServiceReports(response: ServiceModels, selected: boolean): boolean {
  if (!Array.isArray(response.services) || response.services.length > 3) return false;
  if (response.scope === "unsupported") return !selected && response.services.length === 0;
  if (selected ? response.scope !== "selected_loopback_metadata" || response.services.length !== 1 :
      response.scope !== "fixed_loopback_metadata" || response.services.length === 0) return false;
  const seen = new Set<string>();
  const label = (value: unknown) => typeof value === "string" && value.length > 0 &&
    value.length <= 512 && [...value].length <= 256 && !/\p{Cc}/u.test(value);
  for (const service of response.services) {
    if (!objectRecord(service) || !["ollama","lm_studio","openai_compatible"].includes(service.provider) ||
        (service.manageability !== undefined && service.manageability !== "not_verified") ||
        (service.optimization !== undefined && service.optimization !== "not_verified") ||
        seen.has(service.provider) || typeof service.truncated !== "boolean" ||
        !["metadata_responded","authentication_required","unavailable","invalid_response"].includes(service.state) ||
        !Array.isArray(service.models) || service.models.length > 256 ||
        (service.state !== "metadata_responded" && service.models.length > 0)) return false;
    seen.add(service.provider);
    for (const model of service.models) {
      if (!objectRecord(model) || !label(model.name) ||
          (model.provider !== undefined && model.provider !== service.provider) ||
          (model.compatibility !== undefined && model.compatibility !== "not_verified") ||
          !["llm","embedding","decision","unknown"].includes(model.kind) ||
          [model.architecture, model.quantization, model.format, model.parameters_reported,
            model.bits_per_weight_reported].some(value => value != null && !label(value)) ||
          [model.loaded, model.vision_reported, model.tool_use_reported].some(value =>
            value != null && typeof value !== "boolean") ||
          (model.max_context_tokens != null && model.max_context_tokens > 0xffff_ffff) ||
          [model.size_bytes, model.max_context_tokens].some(value =>
            value != null && (!Number.isSafeInteger(value) || value <= 0))) return false;
    }
  }
  return true;
}

// ADR-009: the native picker imports the runtime; the WebView only shows
// the offered digest and returns the user's answer. It never sees a path.
let trustOffer: {identity: string; backend: string; revision: string} | null = null;
let trustedCopy: string | null = null;
let trustBusy = false;
const hex64 = (value: unknown): value is string => typeof value === "string" && /^[0-9a-f]{64}$/.test(value);
// The folder's path never reaches the WebView: only which choice applies and whether it passes.
let runtimeFolder: {choice: string; state: string} | null = null;
const runtimeFolderChoices: Record<string, string> = {
  default: "runtime_folder_default", chosen: "runtime_folder_chosen", temporary: "runtime_folder_temporary_used",
};
function readRuntimeFolder(value: unknown): {choice: string; state: string} {
  if (!objectRecord(value) || value.schema !== "essential-runtime-folder-v1" || typeof value.choice !== "string" ||
      !(value.choice in runtimeFolderChoices) || typeof value.state !== "string") throw "unavailable";
  return {choice: value.choice, state: value.state};
}
function paintRuntimeFolder(): void {
  const busy = trustBusy || status?.os !== "linux";
  (element("runtime-folder-choose") as HTMLButtonElement).disabled = busy;
  (element("runtime-folder-temporary") as HTMLButtonElement).disabled = busy || runtimeFolder?.choice === "temporary";
  // An empty choice marks a failed status read, not a folder that was refused.
  const text = !runtimeFolder ? "" : runtimeFolder.choice === "" ? t("runtime_folder_unavailable") :
    runtimeFolder.state === "ready" ? t(runtimeFolderChoices[runtimeFolder.choice]) :
    `${t("runtime_folder_refused")} ${t(runtimeFolder.state in messages.en ? runtimeFolder.state : "unavailable")}`;
  if (element("runtime-folder-state").textContent !== text) element("runtime-folder-state").textContent = text;
}
async function changeRuntimeFolder(command: "choose_runtime_folder" | "use_temporary_runtime_folder"): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || status?.os !== "linux" || trustBusy) return;
  trustBusy = true;
  paintTrust("pending");
  try {
    runtimeFolder = readRuntimeFolder(await bridge.invoke<unknown>(command, command === "choose_runtime_folder" ? {dutch: language === "nl"} : {}));
    trustedCopy = null;
    paintTrust("");
  } catch (reason) {
    paintTrust(reason === "cancelled" ? "runtime_folder_cancelled" : typeof reason === "string" && reason in messages.en ? reason : "unavailable");
  } finally {
    trustBusy = false;
    paintTrust();
  }
}
function paintTrust(state?: string): void {
  paintRuntimeFolder();
  (element("trust-runtime") as HTMLButtonElement).disabled = trustBusy || status?.os !== "linux";
  element("trust-revoke").hidden = trustedCopy === null;
  if (state !== undefined) element("trust-state").textContent = state === "pending" ? t("pending") : t(state);
}
async function prepareTrust(): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || status?.os !== "linux" || trustBusy) return;
  trustBusy = true;
  paintTrust("pending");
  try {
    const offer = await bridge.invoke<unknown>("prepare_runtime_trust", {dutch: language === "nl"});
    if (!objectRecord(offer) || Object.keys(offer).length !== 5 || offer.schema !== "essential-runtime-trust-offer-v1" ||
        !hex64(offer.identity) || offer.backend !== "llama.cpp" || typeof offer.revision !== "string" ||
        offer.signature_verified !== false) throw new Error("Invalid trust offer");
    trustOffer = {identity: offer.identity, backend: offer.backend, revision: offer.revision};
    element("trust-digest").textContent = offer.identity;
    element("trust-backend").textContent = offer.backend;
    element("trust-revision").textContent = offer.revision;
    paintTrust("");
    const dialog = element("trust-dialog") as HTMLDialogElement;
    dialog.showModal();
    element("trust-cancel").focus();
  } catch (reason) {
    paintTrust(typeof reason === "string" && reason in messages.en ? reason :
      reason === "cancelled" ? "gguf_cancelled" : "unavailable");
  } finally {
    trustBusy = false;
    paintTrust();
  }
}
async function answerTrust(confirmed: boolean): Promise<void> {
  const bridge = window.__TAURI__?.core;
  const offer = trustOffer;
  trustOffer = null;
  const dialog = element("trust-dialog") as HTMLDialogElement;
  if (dialog.open) dialog.close();
  if (!bridge || !offer) return;
  try {
    await bridge.invoke<unknown>("confirm_runtime_trust", {identity: offer.identity, confirmed});
    trustedCopy = offer.identity;
    paintTrust("trust_granted");
  } catch (reason) {
    paintTrust(reason === "cancelled" ? "trust_declined" : reason === "trust_unknown" ? "trust_unknown" :
      reason === "trust_revoked" ? "trust_revoked_before" : "unavailable");
  }
  element("trust-runtime").focus();
}
async function revokeTrust(): Promise<void> {
  const bridge = window.__TAURI__?.core;
  const identity = trustedCopy;
  if (!bridge || identity === null) return;
  try {
    await bridge.invoke<unknown>("revoke_runtime_trust", {identity});
    trustedCopy = null;
    paintTrust("trust_revoked");
  } catch {
    paintTrust("unavailable");
  }
  element("trust-runtime").focus();
}

// One supervised CPU measurement. The model and the trusted copy are held
// natively; the WebView only starts, polls and cancels.
let referenceBusy = false;
function referenceReason(reason: unknown): string {
  if (typeof reason !== "string") return "reference_failed";
  if (reason.startsWith("reference_") && reason in messages.en) return reason;
  if (reason.startsWith("runtime-") && reason in messages.en) return reason;
  return reason.startsWith("reference_scope_") ? "reference_scope_unavailable" : "reference_failed";
}
const referenceLimitNames: Record<string, string> = {
  quick: "reference_limit_quick", standard: "reference_limit_standard", extended: "reference_limit_extended",
};
let referenceLimitsShown = "";
function paintReferenceLimits(): void {
  const select = element("reference-limit") as HTMLSelectElement;
  // Rebuild the options only when the language or the offered limits change, not on every progress poll.
  const shown = `${language}:${JSON.stringify(referenceLimits)}`;
  if (shown !== referenceLimitsShown) {
    referenceLimitsShown = shown;
    const chosen = select.value || referenceLimits?.recommended || "standard";
    const option = (value: string, label: string) => { const item = document.createElement("option"); item.value = value; item.textContent = label; return item; };
    select.replaceChildren(...(referenceLimits?.presets ?? []).map(preset => option(preset.name,
      `${t(referenceLimitNames[preset.name])}: ${t("reference_up_to")} ${preset.minutes} ${t("reference_minutes_unit")}` +
      (preset.name === referenceLimits?.recommended ? ` (${t("reference_recommended")})` : ""))),
      option("manual", t("reference_limit_manual")));
    select.value = chosen;
  }
  const minutes = element("reference-minutes") as HTMLInputElement;
  if (referenceLimits) [minutes.min, minutes.max] = referenceLimits.manual_minutes.map(String);
  element("reference-minutes-field").hidden = select.value !== "manual";
  select.disabled = referenceBusy;
  minutes.disabled = referenceBusy;
}
function paintReference(text?: string, done = 0, planned = 0): void {
  paintReferenceLimits();
  const enabled = referenceLimits?.inference_enabled === true;
  (element("reference-run") as HTMLButtonElement).disabled = referenceBusy || status?.os !== "linux" || !enabled;
  if (text === undefined && !referenceBusy && !enabled && connection !== "pending") {
    text = t(referenceLimits ? "reference_inference_disabled" : "reference_limits_unavailable");
  }
  element("reference-cancel").hidden = !referenceBusy;
  const bar = element("reference-progress") as HTMLProgressElement;
  bar.hidden = !referenceBusy;
  bar.max = Math.max(planned, 1);
  bar.value = Math.min(done, bar.max);
  if (text !== undefined && element("reference-state").textContent !== text) element("reference-state").textContent = text;
}
async function runReference(): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || status?.os !== "linux" || referenceBusy) return;
  const limit = (element("reference-limit") as HTMLSelectElement).value;
  const minutesInput = element("reference-minutes") as HTMLInputElement;
  if (limit === "manual" && !minutesInput.reportValidity()) return;
  const minutes = limit === "manual" ? Number(minutesInput.value) : null;
  referenceBusy = true;
  paintReference(t("pending"));
  element("reference-cancel").focus();
  let shown = "";
  const timer = window.setInterval(async () => {
    try {
      const progress = await bridge.invoke<unknown>("reference_measurement_progress");
      // A poll answered after the run ended must not replace its final message.
      if (!referenceBusy || !objectRecord(progress) || progress.running !== true) return;
      const done = Number(progress.completed), planned = Number(progress.planned);
      if (!Number.isSafeInteger(done) || !Number.isSafeInteger(planned) || planned < 1) return;
      const text = `${t("reference_running")} ${done} / ${planned}`;
      // Announce only a changed step, not every poll.
      paintReference(text === shown ? undefined : text, done, planned);
      shown = text;
    } catch { /* the run's own result reports failures */ }
  }, 1000);
  try {
    const result = await bridge.invoke<unknown>("run_reference_measurement", {limit, minutes});
    if (!objectRecord(result) || result.schema !== "essential-reference-measurement-v2") throw "reference_failed";
    referenceBusy = false;
    paintReference(result.isolation_weaker === true ? `${t("reference_done")} ${t("reference_weaker")}` : t("reference_done"));
  } catch (reason) {
    referenceBusy = false;
    paintReference(t(referenceReason(reason)));
  } finally {
    window.clearInterval(timer);
    referenceBusy = false;
    paintReference();
  }
  element("reference-run").focus();
}
async function cancelReference(): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || !referenceBusy) return;
  paintReference(t("reference_cancelling"));
  try { await bridge.invoke<unknown>("cancel_reference_measurement"); } catch { /* the run reports the outcome */ }
}

let locationBusy = false;
let locationTimer: number | undefined;
let locationResult: {state: string; value?: string | number; notes?: string[]} | null = null;
function paintLocation(): void {
  element("custom-location").hidden = status?.os !== "linux";
  paintTrust();
  paintReference();
  for (const id of ["inspect-folder", "inspect-runtime"]) {
    (element(id) as HTMLButtonElement).disabled = locationBusy || connection === "pending";
  }
  const result = locationResult;
  element("location-state").textContent = locationBusy ? t("pending") : !result ? "" :
    [t(result.state), result.value, ...(result.notes ?? []).map(t)].filter(x => x !== undefined).join(" · ");
}

async function inspectLocation(folder: boolean): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || status?.os !== "linux" || locationBusy || connection === "pending") return;
  const revision = inventoryRevision;
  window.clearTimeout(locationTimer);
  locationBusy = true;
  locationResult = null;
  paintLocation();
  try {
    const report = await bridge.invoke<unknown>("inspect_selected_location", {dutch:language === "nl", folder});
    if (revision !== inventoryRevision) return;
    if (!objectRecord(report) || Object.keys(report).length !== 4 || report.schema !== "essential-location-v1" ||
        report.compatibility_verified !== false || report.execution_enabled !== false ||
        !objectRecord(report.hint)) throw new Error("Invalid location report");
    const hint = report.hint;
    if (folder && Object.keys(hint).length === 3 && typeof hint.entries === "number" &&
        Number.isInteger(hint.entries) && hint.entries >= 0 && hint.entries <= 2048 &&
        typeof hint.truncated === "boolean" && typeof hint.skipped === "boolean") {
      const notes = [];
      if (hint.truncated) notes.push("location_limit");
      if (hint.skipped) notes.push("location_skipped");
      locationResult = {state:"location_count", value:hint.entries, notes};
    } else if (!folder && Object.keys(hint).length === (hint.checksum_matched === true ? 3 : 2) &&
        (!("checksum_matched" in hint) || hint.checksum_matched === true) && typeof hint.runtime === "string" &&
        Object.prototype.hasOwnProperty.call(runtimeNames, hint.runtime) && typeof hint.execute_bit === "boolean") {
      const notes = [hint.execute_bit ? "location_mode" : "location_no_mode"];
      if (hint.checksum_matched === true) notes.push("location_matched");
      locationResult = {state:"location_match", value:runtimeNames[hint.runtime as RuntimeId],
        notes};
    } else throw new Error("Invalid location hint");
    locationTimer = window.setTimeout(() => {
      locationResult = {state:"location_expired"};
      paintLocation();
    }, 30000);
  } catch (reason) {
    if (revision === inventoryRevision) locationResult = {state:
      reason === "location" ? (folder ? "location_folder_error" : "location_runtime_error") :
      !folder && reason === "mismatch" ? "location_mismatch" :
      !folder && reason === "too_large" ? "location_large" :
      reason === "timeout" ? "location_expired" : reason === "inspection_busy" ? "inspection_busy" :
      reason === "cancelled" ? "gguf_cancelled" : "unavailable"};
  } finally {
    locationBusy = false;
    paintLocation();
    if (revision === inventoryRevision && view === "runtimes") element(folder ? "inspect-folder" : "inspect-runtime").focus();
  }
}

let ggufState = "";
let ggufMatched = false;
const ggufFields = new Set([
  "schema", "file_bytes", "file_count", "checksums_matched", "tensors", "context",
  "reference_minimum", "reference_q8_kv_bytes", "reference_cpu_peak_bytes",
  "cpu_cache_shortfall", "cpu_peak_shortfall", "cpu_pressure_exceeded",
  "declares_minimum", "version", "execution_enabled", "compatibility_verified",
]);
type RamResult = "gguf_ram_short" | "gguf_ram_open" | "gguf_ram_unknown" | "gguf_peak_open" | "gguf_peak_short";
type PressureResult = "gguf_pressure_high" | "gguf_pressure_low" | "gguf_pressure_unknown";
let ggufDetails: [string,number | null | RamResult | PressureResult][] = [];
function paintGguf(): void {
  element("gguf").hidden = status?.os !== "linux";
  (element("inspect-gguf") as HTMLButtonElement).disabled = ggufState === "gguf_pending" || connection === "pending";
  element("gguf-state").textContent = (ggufDetails.length ? t(ggufMatched ? "gguf_matched" : "gguf_checked") + " " : "") +
    (ggufState ? t(ggufState) : "") +
    (ggufDetails.some(([label]) => label === "gguf_kv") ? " " + t("gguf_kv_limit") : "") +
    (ggufDetails.some(([label]) => label === "gguf_peak") ? " " + t("gguf_peak_note") : "");
  const list = element("gguf-details");
  list.replaceChildren();
  for (const [label, value] of ggufDetails) {
    const term = document.createElement("dt");
    term.textContent = t(label);
    const description = document.createElement("dd");
    description.textContent = typeof value === "string" ? t(value)
      : value === null ? t("unknown") : new Intl.NumberFormat(language).format(value);
    list.append(term, description);
  }
}

function ggufFailure(reason: unknown): string {
  return typeof reason === "string" && ["cancelled","timeout","split","invalid","location","checksum","mismatch"].includes(reason)
    ? "gguf_" + reason : reason === "inspection_busy" ? "inspection_busy" : "unavailable";
}

async function inspectGguf(): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || status?.os !== "linux" || connection === "pending" || ggufState === "gguf_pending") return;
  const revision = inventoryRevision;
  ggufDetails = [];
  ggufState = "gguf_pending";
  paintGguf();
  try {
    const file = await bridge.invoke<unknown>("inspect_selected_gguf", {dutch:language === "nl"});
    const positive = (n: unknown): n is number => typeof n === "number" && Number.isSafeInteger(n) && n > 0;
    if (!objectRecord(file) || file.schema !== "essential-selected-gguf-v1" ||
        Object.keys(file).some(key => !ggufFields.has(key)) ||
        file.execution_enabled !== false || file.compatibility_verified !== false ||
        ("checksums_matched" in file && typeof file.checksums_matched !== "boolean") ||
        (file.reference_q8_kv_bytes != null &&
          (!positive(file.reference_q8_kv_bytes) || file.declares_minimum !== true)) ||
        (file.cpu_cache_shortfall != null &&
          (typeof file.cpu_cache_shortfall !== "boolean" || !positive(file.reference_q8_kv_bytes))) ||
        (file.cpu_pressure_exceeded != null &&
          (typeof file.cpu_pressure_exceeded !== "boolean" || !positive(file.reference_q8_kv_bytes))) ||
        (file.reference_cpu_peak_bytes != null &&
          (!positive(file.reference_cpu_peak_bytes) || !positive(file.reference_q8_kv_bytes) ||
           !positive(file.file_bytes) || file.reference_cpu_peak_bytes <= file.reference_q8_kv_bytes + file.file_bytes ||
           (file.cpu_cache_shortfall == null) !== (file.cpu_peak_shortfall == null))) ||
        (file.cpu_peak_shortfall != null &&
          (!positive(file.reference_cpu_peak_bytes) || typeof file.cpu_peak_shortfall !== "boolean" ||
           (file.cpu_cache_shortfall === true && !file.cpu_peak_shortfall))) ||
        (file.version !== 2 && file.version !== 3) || !positive(file.file_bytes) ||
        !positive(file.file_count) || file.file_count > 128 ||
        !positive(file.tensors) || file.tensors > 200000 ||
        (file.context !== null && !positive(file.context)) || file.reference_minimum !== 524288 ||
        file.declares_minimum !== (file.context !== null && file.context >= file.reference_minimum))
      throw new Error("Invalid GGUF report");
    ggufMatched = file.checksums_matched === true;
    ggufDetails = [["gguf_version",file.version],["gguf_files",file.file_count],["gguf_bytes",file.file_bytes],
      ["gguf_tensors",file.tensors],["gguf_context",file.context],["gguf_minimum",file.reference_minimum]];
    if (positive(file.reference_q8_kv_bytes)) {
      ggufDetails.push(["gguf_kv", file.reference_q8_kv_bytes]);
      if (positive(file.reference_cpu_peak_bytes)) ggufDetails.push(["gguf_peak", file.reference_cpu_peak_bytes]);
      const ram: RamResult = file.cpu_cache_shortfall == null ? "gguf_ram_unknown"
        : file.cpu_cache_shortfall ? "gguf_ram_short"
        : file.cpu_peak_shortfall == null ? "gguf_ram_open"
        : file.cpu_peak_shortfall ? "gguf_peak_short" : "gguf_peak_open";
      ggufDetails.push(["gguf_ram", ram]);
      ggufDetails.push(["gguf_pressure", file.cpu_pressure_exceeded == null ? "gguf_pressure_unknown"
        : file.cpu_pressure_exceeded ? "gguf_pressure_high" : "gguf_pressure_low"]);
    }
    ggufState = file.declares_minimum ? "gguf_done" : file.context === null ? "gguf_missing" : "gguf_short";
  } catch (reason) {
    ggufState = ggufFailure(reason);
  } finally {
    if (revision !== inventoryRevision) { ggufDetails = []; ggufState = ""; }
    paintGguf();
    if (revision === inventoryRevision && view === "runtimes") element("inspect-gguf").focus();
  }
}

function paintModels(): void {
  element("inspect-service").hidden = element("custom-service-intro").hidden = status?.os !== "linux";
  for (const id of ["inspect-models", "inspect-service"]) {
    (element(id) as HTMLButtonElement).disabled = modelScanBusy || connection === "pending" || !status;
  }
  element("model-service-state").textContent=t(modelServiceState);
  const shortlist=paintShortlist();
  const list=element("model-service-list"); list.replaceChildren();
  for (const service of localModels?.services ?? []) {
    const card=document.createElement("article"); card.className="gpu-card";
    const title=document.createElement("h3");
    title.textContent=service.provider==="openai_compatible"?t("openai_compatible"):
      service.provider==="ollama"?"Ollama":service.provider==="lm_studio"?"LM Studio":t("unknown");
    const state=document.createElement("p"); state.textContent=t(service.state)+(service.truncated?" · "+t("service_truncated"):"");
    card.append(title,state);
    if (service.models.length>0) {
      const caution=document.createElement("p"); caution.textContent=t("model_characteristics_caution");
      card.append(caution);
    }
    if (service.state==="metadata_responded" && service.models.length===0) {
      const empty=document.createElement("p"); empty.textContent=t("service_empty");card.append(empty);
    }
    for (const model of service.models) {
      const entry=document.createElement("div"); entry.className="model-entry";
      const name=document.createElement("strong"); name.textContent=model.name;
      const metadata=document.createElement("p");
      metadata.textContent=[
        t("model_bytes")+": "+memory(model.size_bytes),
        [model.architecture,model.quantization,model.format].filter(Boolean).join(" / ")
      ].filter(Boolean).join(" · ");
      const details=document.createElement("p");
      const kind=["llm","embedding","decision"].includes(model.kind)?t("model_kind_"+model.kind):t("unknown");
      const yesNo=(value: boolean | null | undefined): string => t(value===true?"model_yes":value===false?"model_no":"unknown");
      const context=typeof model.max_context_tokens==="number"&&Number.isSafeInteger(model.max_context_tokens)&&model.max_context_tokens>0
        ?new Intl.NumberFormat(language).format(model.max_context_tokens):t("unknown");
      details.textContent=[
        t("model_kind")+": "+kind,
        t("model_parameters")+": "+(model.parameters_reported??t("unknown")),
        t("model_context")+": "+context,
        t("model_bits")+": "+(model.bits_per_weight_reported??t("unknown")),
        t("model_vision")+": "+yesNo(model.vision_reported),
        t("model_tools")+": "+yesNo(model.tool_use_reported),
      ].join(" · ");
      const state=document.createElement("p");
      state.textContent=t(model.loaded===true?"model_loaded":model.loaded===false?"model_not_loaded":"model_loaded_unknown")+" · "+t("model_compatibility");
      entry.append(name,metadata,details,state);
      const reported=shortlist.get(shortlistKey(service.provider,model.name));
      if (reported) {
        const summary=document.createElement("p");
        summary.className="model-hypothesis";
        summary.textContent=t("shortlist_"+reported.hypothesis);
        const fits=document.createElement("p");
        fits.textContent=[
          [t("need_task"),reported.task_fit],[t("need_language"),reported.language_fit],
          [t("need_modality"),reported.modality_fit],[t("need_storage"),reported.storage_fit],
          [t("model_context"),reported.context_fit]
        ].map(([label,value])=>label+": "+t("shortlist_"+value)).join(" · ");
        entry.append(summary,fits);
      }
      card.append(entry);
    }
    list.append(card);
  }
}
let serviceTimer: number | undefined;
async function inspectModels(selected = false): Promise<void> {
  if (modelScanBusy || connection === "pending" || !status || (selected && status.os !== "linux")) return;
  window.clearTimeout(serviceTimer);
  const revision=needsRevision;
  const inventoryAtStart = inventoryRevision;
  modelScanBusy=true;localModels=null;shortlistRevision=null;modelServiceState="pending";paint();
  try {
    const bridge=window.__TAURI__?.core;
    if (!bridge) throw new Error("Native bridge unavailable");
    const response = selected ?
      await bridge.invoke<ServiceModels>("inspect_selected_service", {dutch:language === "nl"}) :
      await bridge.invoke<ServiceModels>("inspect_local_models");
    if (inventoryAtStart !== inventoryRevision) return;
    if (response.schema!=="essential-local-models-v1"||response.inference_enabled!==false||
        response.download_enabled!==false||!validServiceReports(response, selected)) throw new Error("Unexpected model metadata");
    modelServiceState = response.scope !== "unsupported" &&
      !response.services.some(report => report.state === "metadata_responded")
      ? "local_service_no_metadata" : response.scope;
    localModels=response;
    shortlistRevision=revision;
    if (selected) serviceTimer = window.setTimeout(() => {
      localModels = null;
      shortlistRevision = null;
      modelServiceState = "service_expired";
      paint();
    }, 30000);
  } catch (reason) {
    if (inventoryAtStart === inventoryRevision)
      modelServiceState = reason === "inspection_busy" ? "inspection_busy" :
        selected && reason === "cancelled" ? "service_cancelled" :
        selected && reason === "endpoint" ? "service_endpoint_error" :
        selected && reason === "timeout" ? "service_expired" : "unavailable";
  } finally {
    modelScanBusy=false;
    if (inventoryAtStart !== inventoryRevision) modelServiceState="unknown";
    paint();
    if (selected && inventoryAtStart === inventoryRevision && view === "runtimes") element("inspect-service").focus();
  }
}
function savedNeeds(): boolean {
  return needsState === "needs_loaded" || needsState === "needs_saved";
}
function nextGuideView(): View {
  return !savedNeeds() ? "needs" : !deviceReviewed ? "device" : "runtimes";
}
function paintGuide(): void {
  // Presentation of observed state only: neither these steps nor any
  // preference or displayed hardware value confer execution authority.
  const next = nextGuideView();
  element("guide-goal-state").textContent = t(needsState);
  element("guide-device-state").textContent = t(connection === "pending" ? "pending" :
    hardware?.source === "desktop_native_partial" && hardware.capabilities ?
      "guide_device_partial" : "guide_device_unknown") + (deviceReviewed ? " " + t("guide_reviewed") : "");
  element("guide-ai-state").textContent = t(serviceUnchecked() ? "guide_ai_not_checked" :
    modelServiceState === "service_expired" ? "service_expired" :
    modelServiceState === "pending" ? "guide_ai_checking" :
    ["fixed_loopback_metadata","selected_loopback_metadata"].includes(modelServiceState) ? "guide_ai_checked" : "guide_ai_unavailable");
  element("guide-next").textContent = t(next === "needs" ? "guide_goal_action" :
    next === "device" ? "guide_device_action" : "guide_ai_action");
  element("needs-next").hidden = !savedNeeds();
  (element("review-device") as HTMLButtonElement).disabled = connection === "pending";
  (element("language") as HTMLSelectElement).value = language;
  const state = element("language-state");
  const message = t(languageState);
  // WebKit can expose a status with an empty Text interface after restart.
  if (state.getAttribute("aria-label") !== message) state.setAttribute("aria-label", message);
  if (state.textContent !== message) state.textContent = message;
}
function showView(next: View): void {
  view = next;
  paint();
  element(view + "-title").focus();
}
function paintComputeFiles(): void {
  const {rocm, files, state} = computeInspection(inventory?.rocm, inventory?.compute);
  element("rocm-state").textContent = t("rocm_" + state);
  const rows = element("rocm-list");
  const tools = element("rocm-tool-list");
  for (const list of [rows, tools, element("library-list"), element("npu-list")]) list.replaceChildren();
  const status = (value?: string | null) => t(!value || value === "unknown" ? "unknown" : "rocm_" + value);
  const row = (list: HTMLElement, label: string, value: string): void => {
    const term = document.createElement("dt");
    term.textContent = label;
    const detail = document.createElement("dd");
    detail.textContent = value;
    list.append(term, detail);
  };
  row(rows, t("rocm_hip_runtime"), status(rocm?.hip_runtime));
  row(rows, t("rocm_llama_backend"), status(rocm?.llama_hip_backend));
  for (const [key, label, , module, target] of computeFiles) {
    const entry = files?.rows.get(key);
    const details = module && entry?.runtime !== "unsupported" ? " · " + module + " — " + status(entry?.ggml) : "";
    row(element(target), label, status(entry?.runtime) + details);
  }
  for (const [tool, label] of Object.entries(rocmToolNames)) {
    row(tools, label, status(rocm?.tools.find(hint => hint.tool === tool)?.presence));
  }
}
function paint(): void {
  document.documentElement.lang = language;
  document.querySelectorAll<HTMLElement>("[data-i18n]").forEach(node => {
    node.textContent = t(node.dataset.i18n ?? "unknown");
  });
  element("navigation").setAttribute("aria-label", language === "nl" ? "Applicatie" : "Application");
  element("bridge").textContent = t(connection);
  element("platform").textContent = status ? status.os + " / " + status.architecture : t("unknown");
  element("threads").textContent = String(status?.available_parallelism ?? t("unknown"));
  element("knowledge-state").textContent = t(knowledge?.state ?? "unknown");
  const offlineCache = knowledge?.offline_collective;
  const cacheState = objectRecord(offlineCache) ? offlineCache.state : undefined;
  element("offline-test-cache-state").textContent = t(
    cacheState === "unconfigured" || cacheState === "fixture_match" || cacheState === "local_fallback"
      ? "offline_cache_" + cacheState : "unknown"
  );
  for (const key of ["gen", "prefill", "combined"] as const) {
    element(key + "-count").textContent = String(knowledge?.counts?.[key] ?? "—");
  }
  element("runtime-state").textContent = t(inventory?.scope ?? "unknown") +
    (inventory?.truncated ? " — " + t("truncated") : "");
  const rows = element("runtime-list");
  rows.replaceChildren();
  for (const hint of inventory?.hints ?? []) {
    if (!Object.prototype.hasOwnProperty.call(runtimeNames, hint.runtime)) continue;
    const label = document.createElement("dt");
    label.textContent = runtimeNames[hint.runtime];
    const value = document.createElement("dd");
    value.textContent = t(hint.binary_found ? "found" : "not_found");
    rows.append(label, value);
  }
  paintHardware(); paintCaches(); paintLocation(); paintGguf(); paintModels(); paintLearning(); paintComputeFiles();
  chatPresentation.setLanguage(language);
  if (element("needs-state").textContent !== t(needsState)) element("needs-state").textContent = t(needsState);
  paintGuide();
  for (const name of views) element(name).hidden = view !== name;
  document.querySelectorAll<HTMLElement>("nav [data-view]").forEach(node => {
    if (node.dataset.view === view) node.setAttribute("aria-current", "page");
    else node.removeAttribute("aria-current");
  });
}
async function refresh(): Promise<void> {
  const button = element("refresh") as HTMLButtonElement;
  button.disabled = true;
  connection = "pending";
  deviceReviewed = false;
  // Refresh invalidates old service results without initiating another loopback request.
  inventoryRevision++;
  localLearning=null;
  if(!learningBusy)learningState="unknown";
  window.clearTimeout(serviceTimer);
  window.clearTimeout(locationTimer);
  locationResult = null;
  ggufDetails = [];
  if (ggufState !== "gguf_pending") ggufState = "";
  localModels = null; shortlistRevision = null; modelServiceState = modelScanBusy ? "pending" : "unknown";
  status = null; knowledge = null; inventory = null; hardware = null; caches = null;
  paint();
  try {
    const bridge = window.__TAURI__?.core;
    if (!bridge) throw new Error("Native bridge unavailable");
    const s = await bridge.invoke<Status>("application_status");
    if (s.schema !== "essential-status-v1" || s.inference_enabled !== false ||
        s.research_transmission_enabled !== false || s.development_mode !== true) throw new Error("Unexpected native status");
    status = s;
    const readInventory = async <T>(command: string, valid: (value: T) => boolean): Promise<T | null> => {
      try {
        const observed = await bridge.invoke<T>(command);
        return observed && valid(observed) ? observed : null;
      } catch {
        return null;
      }
    };

    knowledge = await readInventory<Knowledge>("local_knowledge_summary", value =>
      value.schema === "essential-local-knowledge-inventory-v1" &&
      value.compatibility_verified === false && value.activation_enabled === false);
    inventory = await readInventory<RuntimeInventory>("local_runtime_inventory", value =>
      value.schema === "essential-runtime-inventory-v1" && Array.isArray(value.hints));
    hardware = await readInventory<Hardware>("hardware_inventory", value =>
      value.schema === "essential-hardware-v1");
    try { runtimeFolder = readRuntimeFolder(await bridge.invoke<unknown>("runtime_folder_status")); }
    catch { runtimeFolder = {choice: "", state: "unavailable"}; }
    caches = await readInventory<CacheInventory>("model_cache_inventory", value =>
      value.schema === "essential-model-cache-v1" && Array.isArray(value.hints));
    referenceLimits = await readInventory<ReferenceLimits>("reference_time_limits", value =>
      value.schema === "essential-reference-time-limits-v1" && Array.isArray(value.presets) &&
      value.presets.every(p => objectRecord(p) && ["quick", "standard", "extended"].includes(p.name) &&
        Number.isSafeInteger(p.minutes) && p.minutes > 0) &&
      Array.isArray(value.manual_minutes) && value.manual_minutes.length === 2 &&
      value.manual_minutes.every(Number.isSafeInteger) && typeof value.inference_enabled === "boolean");
    connection = knowledge && inventory && hardware && caches ? "connected" : "failed";
  } catch {
    connection = "failed";
  } finally {
    button.disabled = false;
    paint();
  }
}
function loadForm(response: NeedsResponse): void {
  if (response.schema !== "essential-requirements-v1") throw new Error("Unexpected preferences response");
  if (response.state === "loaded") {
    const requirements = response.requirements;
    if (!requirements) throw new Error("Missing preferences");
    // Reject malformed display data without partially changing the form.
    for (const field of fields) {
      const input = element("needs-" + field) as HTMLSelectElement;
      if (!requirements[field] || !Array.from(input.options).some(option => option.value === requirements[field]))
        throw new Error("Invalid preference value");
    }
    for (const field of fields) (element("needs-" + field) as HTMLSelectElement).value = requirements[field];
    needsState = "needs_loaded";
  } else needsState = response.state === "missing" ? "needs_missing" : "needs_unavailable";
}
function disableNeeds(disabled: boolean): void {
  (element("save-needs") as HTMLButtonElement).disabled = disabled;
  for (const field of fields) (element("needs-" + field) as HTMLSelectElement).disabled = disabled;
}
async function loadNeeds(): Promise<void> {
  disableNeeds(true); needsState = "needs_loading"; paint();
  try {
    const bridge = window.__TAURI__?.core;
    if (!bridge) throw new Error("Native bridge unavailable");
    loadForm(await bridge.invoke<NeedsResponse>("load_requirements"));
  } catch { needsState = "needs_unavailable"; }
  finally { needsRevision++; disableNeeds(false); paint(); }
}
element("requirements-form").addEventListener("change", () => {
  needsRevision++;
  needsState = "needs_dirty";
  paint();
});
element("requirements-form").addEventListener("submit", async event => {
  event.preventDefault();
  if ((element("save-needs") as HTMLButtonElement).disabled) return;
  const request = Object.fromEntries(fields.map(field => [field,(element("needs-" + field) as HTMLSelectElement).value]));
  needsRevision++;
  disableNeeds(true); needsState = "needs_saving"; paint();
  try {
    const bridge = window.__TAURI__?.core;
    if (!bridge) throw new Error("Native bridge unavailable");
    const response = await bridge.invoke<NeedsResponse>("save_requirements",{request});
    if (response.state !== "loaded") throw new Error("Preferences were not saved");
    loadForm(response); needsState = "needs_saved";
  } catch { needsState = "needs_save_failed"; }
  finally { needsRevision++; disableNeeds(false); paint(); }
});
element("language").addEventListener("change", event => {
  language = (event.target as HTMLSelectElement).value === "nl" ? "nl" : "en";
  try {
    window.localStorage.setItem(languageKey, language);
    languageState = window.localStorage.getItem(languageKey) === language ? "language_saved" : "language_session_only";
  } catch { languageState = "language_session_only"; }
  paint();
});
document.querySelectorAll<HTMLButtonElement>("[data-view]").forEach(button => {
  button.addEventListener("click", () => {
    const next = button.dataset.view as View;
    if (!views.includes(next)) return;
    showView(next);
  });
});
element("guide-next").addEventListener("click", () => showView(nextGuideView()));
element("needs-next").addEventListener("click", () => showView("device"));
element("review-device").addEventListener("click", () => {
  deviceReviewed = true;
  showView("runtimes");
});
element("refresh").addEventListener("click", () => { void refresh(); });
element("inspect-gguf").addEventListener("click", () => { void inspectGguf(); });
element("inspect-folder").addEventListener("click", () => { void inspectLocation(true); });
element("inspect-runtime").addEventListener("click", () => { void inspectLocation(false); });
element("trust-runtime").addEventListener("click", () => { void prepareTrust(); });
element("runtime-folder-choose").addEventListener("click", () => { void changeRuntimeFolder("choose_runtime_folder"); });
element("runtime-folder-temporary").addEventListener("click", () => { void changeRuntimeFolder("use_temporary_runtime_folder"); });
element("trust-confirm").addEventListener("click", () => { void answerTrust(true); });
element("trust-cancel").addEventListener("click", () => { (element("trust-dialog") as HTMLDialogElement).close(); });
// Escape, Cancel and closing all answer "no": the pending offer is consumed either way.
element("trust-dialog").addEventListener("close", () => { if (trustOffer) void answerTrust(false); });
element("trust-revoke").addEventListener("click", () => { void revokeTrust(); });
element("reference-run").addEventListener("click", () => { void runReference(); });
element("reference-limit").addEventListener("change", () => { paintReferenceLimits(); });
element("reference-cancel").addEventListener("click", () => { void cancelReference(); });
element("inspect-models").addEventListener("click", () => { void inspectModels(); });
element("inspect-service").addEventListener("click", () => { void inspectModels(true); });
element("learn-local").addEventListener("click",()=>{void analyzeLearning();});
element("learn-gguf").addEventListener("click",()=>{void analyzeLearning(true);});
element("learning-execution").addEventListener("change",()=>{localLearning=null;learningState="unknown";paintLearning();});
void refresh();
void loadNeeds();
export {};
