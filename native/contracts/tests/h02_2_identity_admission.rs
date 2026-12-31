//! H02.2: the v2 measurement identity of a recorded run is unchanged when GPU
//! admission or transient device state fluctuates. Synthetic records only.
use autoference_contracts::{identity_consistent, measurement_identity};
use serde_json::{json, Value};

const SERIAL: &str = "SYNTHETIC-SERIAL-0000";

fn gpu() -> Value {
    json!({"pci":"0000:00:00.0", "vendor":"0x1002", "device":"0x0001", "driver":"amdgpu",
        "vram_total":17179869184u64, "vram_used":1048576, "temp":45000,
        "link_width":"16", "link_speed":"16.0 GT/s PCIe",
        "unique_id":SERIAL, "serial_number":SERIAL})
}

fn meta() -> Value {
    json!({
        "version":"0.1.9", "protocol":"native-sse-cold512-gen64-v6-evidence-log4-q8_0",
        "kv_cache":"q8_0", "context":524288, "server_sha256":"a".repeat(64),
        "server_version":"fixture-engine", "model":{"sha256":"b".repeat(64)},
        "hardware":{"cpuinfo":"model name : Synthetic CPU\nflags : a b",
            "affinity":{"all":[0,1,2]}, "cores":[[0],[1],[2]], "l3":[]},
        "platform_inventory":{"kernel":"fixture", "os_release":"fixture", "cmake_options":{}},
        "initial_telemetry":{"mem_total":68719476736u64, "gpus":[gpu()]},
        "safe_gpu":null, "runtime_evidence_logging":{"level":4}
    })
}

fn v2(meta: &Value) -> Value {
    measurement_identity(meta, false).unwrap()
}

fn v1(meta: &Value) -> Value {
    measurement_identity(meta, true).unwrap()
}

#[test]
fn admission_and_transient_device_state_do_not_change_v2_identity() {
    let base = meta();
    // The admitted mapping in the shape the engine records it.
    let admitted = json!({"pci":"0000:00:00.0", "vendor":"0x1002", "device":"0x0001",
        "driver":"amdgpu", "vram_total":17179869184u64, "engine_device":"ROCm0",
        "device_local_verified":true, "link_width":"16", "link_speed":"16.0 GT/s PCIe"});
    let fluctuations: [fn(&mut Value, &Value); 6] = [
        |m, a| m["safe_gpu"] = a.clone(),
        |m, a| m["discovered_gpu"] = a.clone(),
        |m, _| m["initial_telemetry"]["gpus"][0]["vram_used"] = json!(9_999_999),
        |m, _| m["initial_telemetry"]["gpus"][0]["temp"] = json!(90000),
        |m, _| m["initial_telemetry"]["gpus"][0]["link_width"] = json!("4"),
        |m, a| {
            m["safe_gpu"] = a.clone();
            m["safe_gpu"]["device_local_verified"] = json!(false);
        },
    ];
    for (case, change) in fluctuations.into_iter().enumerate() {
        let mut flipped = base.clone();
        change(&mut flipped, &admitted);
        assert_ne!(base, flipped, "fluctuation {case} changed nothing");
        assert_eq!(
            v2(&base),
            v2(&flipped),
            "fluctuation {case} moved the v2 identity"
        );
    }
    // Control: the admission-dependent v1 mapping and v1 link fields do move.
    let mut admitted_meta = base.clone();
    admitted_meta["safe_gpu"] = admitted;
    assert_ne!(v1(&base), v1(&admitted_meta));
    let mut narrowed = base.clone();
    narrowed["initial_telemetry"]["gpus"][0]["link_width"] = json!("4");
    assert_ne!(v1(&base), v1(&narrowed));
    // A stored v2 identity stays consistent after admission flips back and forth.
    let mut stored = admitted_meta.clone();
    stored["measurement_identity"] = v2(&base);
    let admitted = stored["safe_gpu"].clone();
    for admission in [Value::Null, admitted.clone(), Value::Null, admitted] {
        stored["safe_gpu"] = admission;
        assert_eq!(identity_consistent(&stored), Some(v2(&base)));
    }
}

#[test]
fn device_serial_fields_never_enter_identity() {
    let base = meta();
    let mut other = base.clone();
    let gpu = other["initial_telemetry"]["gpus"][0]
        .as_object_mut()
        .unwrap();
    gpu.remove("unique_id");
    gpu.insert("serial_number".into(), json!("SYNTHETIC-SERIAL-9999"));
    assert_eq!(v2(&base), v2(&other));
    assert_eq!(v1(&base), v1(&other));
}

#[test]
fn run_start_device_list_and_bus_address_are_recorded_hardware_context() {
    // Decided on 2026-12-31 (docs/development/track-h-h02.2-handover.md): a device
    // missing from the run-start record, or a different PCI bus address, is a
    // different v2 hardware component.
    let base = meta();
    let mut lost = base.clone();
    lost["initial_telemetry"]["gpus"] = json!([]);
    assert_ne!(v2(&base), v2(&lost));
    let mut moved = base.clone();
    moved["initial_telemetry"]["gpus"][0]["pci"] = json!("0000:00:01.0");
    assert_ne!(v2(&base), v2(&moved));
    let mut unnamed = base;
    unnamed["initial_telemetry"]["gpus"][0]["pci"] = json!("");
    assert_eq!(measurement_identity(&unnamed, false), None);
}
