"""S02.2 offline review guard for the current desktop renderer boundary.

This is a deliberately narrow source/configuration regression, not a Tauri
sandbox test or independent security audit. An approved IPC change must update
the reviewed command set and corresponding adversarial runtime evidence.
"""
import copy
import json
from pathlib import Path
import re
import unittest

TAURI = Path(__file__).resolve().parents[1] / "essential/src-tauri"
COMMANDS = frozenset({
    "application_status", "local_knowledge_summary", "local_runtime_inventory",
    "hardware_inventory", "model_cache_inventory", "load_requirements",
    "save_requirements", "inspect_local_models", "inspect_selected_gguf", "inspect_selected_location", "inspect_selected_service", "analyze_local_learning",
    "prepare_runtime_trust", "confirm_runtime_trust", "revoke_runtime_trust", "trusted_runtimes",
    "run_reference_measurement", "check_settings", "choose_settings", "remembered_choice", "reference_measurement_progress", "cancel_reference_measurement",
    "reference_time_limits", "runtime_folder_status", "use_temporary_runtime_folder", "choose_runtime_folder",
    "research_state", "set_research_membership", "allow_research_tests", "disallow_research_tests",
    "set_research_sharing", "start_research_session", "stop_research_session",
    "research_records", "export_research_records", "delete_research_records",
})
CSP = {
    "default-src": ("'self'",),
    "script-src": ("'self'",),
    "style-src": ("'self'",),
    "img-src": ("'self'",),
    "connect-src": ("ipc:", "http://ipc.localhost"),
    "object-src": ("'none'",),
    "base-uri": ("'none'",),
    "form-action": ("'none'",),
    "frame-src": ("'none'",),
}


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("Duplicate security configuration key")
        result[key] = value
    return result


def read_config(path):
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object)


def require(condition):
    if not condition:
        raise ValueError("Desktop authority boundary changed; review required")


def command_list(source, pattern, quoted):
    # This fixture only accepts the current literal registration form.
    # Do not silently skip a new macro, expression or generated registration.
    found = re.findall(pattern, source, flags=re.DOTALL)
    require(len(found) == 1)
    parts = found[0].strip().rstrip(",").split(",")
    names = []
    token = r'"([a-z][a-z0-9_]*)"' if quoted else r"([a-z][a-z0-9_]*)"
    for part in parts:
        match = re.fullmatch(token, part.strip())
        require(match is not None)
        names.append(match.group(1))
    require(len(names) == len(set(names)))
    return frozenset(names)


def require_closed_boundary(config, capability, manifest, handler, overlay):
    require(type(config) is dict and type(config.get("app")) is dict)
    app = config["app"]
    require(set(app) == {"withGlobalTauri", "windows", "security"})
    require(app["withGlobalTauri"] is True)
    windows = app["windows"]
    require(type(windows) is list and len(windows) == 1)
    require(type(windows[0]) is dict
            and set(windows[0]) == {"label", "title", "width", "height"}
            and windows[0]["label"] == "main")
    security = app["security"]
    require(type(security) is dict and set(security) == {"csp", "capabilities"})
    require(security["capabilities"] == ["essential-status"])
    require(type(security["csp"]) is str)
    directives = {}
    for raw in security["csp"].split(";"):
        words = raw.split()
        if not words:
            continue
        require(words[0] not in directives)
        directives[words[0]] = tuple(words[1:])
    require(directives == CSP)

    require(type(capability) is dict
            and set(capability) == {"identifier", "description", "windows", "permissions"})
    require(capability["identifier"] == "essential-status"
            and capability["windows"] == ["main"])
    permissions = capability["permissions"]
    require(type(permissions) is list and all(type(p) is str for p in permissions))
    require(len(permissions) == len(COMMANDS)
            and set(permissions) == {"allow-" + name.replace("_", "-") for name in COMMANDS})
    require(command_list(manifest, r"\.commands\(\s*&\[(.*?)\]\s*\)", True) == COMMANDS)
    require(command_list(handler, r"tauri::generate_handler!\[(.*?)\]", False) == COMMANDS)
    # The current development package overlay may change bundling, not IPC,
    # renderer origins, capabilities or app security configuration.
    require(type(overlay) is dict and set(overlay) == {"bundle"}
            and type(overlay["bundle"]) is dict)


class DesktopAuthorityBoundaryTests(unittest.TestCase):
    def setUp(self):
        self.config = read_config(TAURI / "tauri.conf.json")
        self.capability = read_config(TAURI / "capabilities/essential-status.json")
        self.manifest = (TAURI / "build.rs").read_text(encoding="utf-8")
        self.handler = (TAURI / "src/lib.rs").read_text(encoding="utf-8")
        self.overlay = read_config(TAURI / "tauri.package-dev.conf.json")

    def test_the_windows_package_changes_only_its_runtime(self):
        # A new settings file could change the app itself, so each one is named here.
        self.assertEqual({p.name for p in TAURI.glob("tauri*.conf.json")},
                         {"tauri.conf.json", "tauri.package-dev.conf.json", "tauri.package-windows.conf.json"})
        files = {f"gen/vcruntime/{name}": name for name in ("vcruntime140.dll", "vcruntime140_1.dll")}
        self.assertEqual(read_config(TAURI / "tauri.package-windows.conf.json"),
                         {"build": {"windows": {"staticVCRuntime": False}}, "bundle": {
                             # Without "skip" the package fetches a program from the internet and runs it.
                             "windows": {"webviewInstallMode": {"type": "skip"}}, "resources": files}})

    def check(self, **overrides):
        inputs = {k: getattr(self, k) for k in
                  ("config", "capability", "manifest", "handler", "overlay")}
        inputs.update(overrides)
        require_closed_boundary(**inputs)

    def test_checked_in_renderer_scope_and_registrations(self):
        self.assertEqual(
            {p.name for p in (TAURI / "capabilities").iterdir()},
            {"essential-status.json"},
        )
        self.check()

    def test_selected_model_command_accepts_only_window_and_language(self):
        signatures = re.findall(r"async fn inspect_selected_gguf\(([^)]*)\)", self.handler)
        self.assertEqual(len(signatures), 1)
        self.assertEqual(re.sub(r"\s+", "", signatures[0]),
                         "window:tauri::WebviewWindow,language:String")
        locations = re.findall(r"async fn inspect_selected_location\(([^)]*)\)", self.handler)
        self.assertEqual([re.sub(r"\s+", "", signature) for signature in locations],
                         ["window:tauri::WebviewWindow,language:String,folder:bool"])
        services = re.findall(r"async fn inspect_selected_service\(([^)]*)\)", self.handler)
        self.assertEqual([re.sub(r"\s+", "", signature) for signature in services],
                         ["window:tauri::WebviewWindow,language:String"])
        learning = re.findall(r"async fn analyze_local_learning\(([^)]*)\)", self.handler)
        self.assertEqual([re.sub(r"\s+", "", signature) for signature in learning],
                         ["window:tauri::WebviewWindow,scope:String,match_gguf:Option<bool>,language:Option<String>"])

    def test_runtime_trust_commands_take_no_path(self):
        # ADR-009: the picker is native; the WebView sends only a digest and an answer.
        expected = {
            "prepare_runtime_trust": "window:tauri::WebviewWindow,language:String",
            "confirm_runtime_trust": "app:tauri::AppHandle,identity:String,confirmed:bool",
            "revoke_runtime_trust": "app:tauri::AppHandle,identity:String",
            "trusted_runtimes": "app:tauri::AppHandle",
        }
        for name, signature in expected.items():
            found = re.findall(rf"async fn {name}\(([^)]*)\)", self.handler)
            self.assertEqual([re.sub(r"\s+", "", s) for s in found], [signature], name)
        # The store's grant is reached only through the confirmation command.
        self.assertEqual(self.handler.count(".grant("), 1)

    def test_reference_measurement_commands_take_nothing_but_the_app(self):
        # Native code holds the model and runtime. A transient pair of integers
        # binds progress and cancellation to one run without naming a path or a descriptor.
        expected = {
            "run_reference_measurement": "app:tauri::AppHandle,limit:String,minutes:Option<u32>,"
                                         "context:u32,compare:bool,run_id:[u32;2],cold:Option<bool>",
            "choose_settings": "app:tauri::AppHandle,undo:bool,view_id:u32",
            "check_settings": "app:tauri::AppHandle",
            # Only a displayed revision and token count can select a saved view.
            "remembered_choice": "app:tauri::AppHandle,forget:bool,show:Option<[u32;2]>",
            "reference_measurement_progress": "app:tauri::AppHandle,run_id:Option<[u32;2]>",
            "cancel_reference_measurement": "app:tauri::AppHandle,run_id:[u32;2]",
            "reference_time_limits": "",
        }
        for name, signature in expected.items():
            found = re.findall(rf"fn {name}\(([^)]*)\)", self.handler)
            self.assertEqual([re.sub(r"\s+", "", s) for s in found], [signature], name)
        # The runtime folder: the WebView picks a choice, never a path.
        for name, signature in {"runtime_folder_status": "app:tauri::AppHandle",
                                "use_temporary_runtime_folder": "app:tauri::AppHandle",
                                "choose_runtime_folder": "window:tauri::WebviewWindow,language:String"}.items():
            found = re.findall(rf"fn {name}\(([^)]*)\)", self.handler)
            self.assertEqual([re.sub(r"\s+", "", s) for s in found], [signature], name)
        self.assertIn('TimeLimit::parse(&limit, minutes).ok_or("reference_limit_invalid")', (TAURI / "src/reference_measurement.rs").read_text(encoding="utf-8"))
        # A status read creates no folder; a folder switch releases the pending and
        # held runtime copies; an offer is granted only in the folder that produced it.
        status = self.handler.split("fn runtime_folder_status(", 1)[1].split("\n}\n", 1)[0]
        self.assertNotIn("private_folder_code", status)
        self.assertIn("probe_private_folder", status)
        measurement = (TAURI / "src/reference_measurement.rs").read_text(encoding="utf-8")
        self.assertIn("*held = None;", measurement.split("fn forget(", 1)[1].split("\n}\n", 1)[0])
        self.assertIn("reference_measurement::forget(app);", self.handler.split("fn forget_held_runtime(", 1)[1].split("\n}\n", 1)[0])
        # Both pickers publish one folder-bound offer and copy. A late answer
        # must never settle a different pick, even across a folder switch.
        self.assertIn("(&from == here).then_some(offer)", self.handler)
        for picker, pin in (("selected_gguf", "pinned"), ("selected_windows", "folder")):
            source = (TAURI / f"src/{picker}.rs").read_text(encoding="utf-8")
            self.assertIn("publish(super::RuntimeOffer { from: held, _pinned: " + pin + ", offer, copy })", source)
        confirm = self.handler.split("async fn confirm_runtime_trust(", 1)[1].split("\n}\n", 1)[0]
        self.assertLess(confirm.index("let _switch = RUNTIME_FOLDER_SWITCH.lock()"), confirm.index(".take()"))
        self.assertLess(confirm.index(".take()"), confirm.index(".grant_copy("))
        self.assertLess(confirm.index(".grant_copy("), confirm.index("settle_copy(&app, copy, here, &identity)"))
        self.assertNotIn("PendingCopy", measurement)
        revoke = self.handler.split("async fn revoke_runtime_trust(", 1)[1].split("\n}\n", 1)[0]
        self.assertLess(revoke.index("RUNTIME_FOLDER_SWITCH.lock()"), revoke.index("store.revoke("))
        self.assertIn("reference_measurement::revoked(&app, &_from, &identity)", revoke)
        self.assertIn("app.state::<HeldIdentity>().matches(folder, identity)", measurement)
        # Start, cancel, publication and end share one gate, and the cancel flag is reset only
        # when a run starts, never in the worker: a cancel just after start counts.
        self.assertEqual(measurement.count("run.cancel.store(false"), 1)
        start = measurement.split("pub async fn run(", 1)[1].split("spawn_blocking", 1)[0]
        self.assertIn("run.cancel.store(false", start)
        self.assertLess(start.index("let mut phase = run.phase.lock()"), start.index("run.cancel.store(false"))
        self.assertLess(start.index("run.cancel.store(false"), start.index("*phase = Phase::Measuring(run_id)"))
        for method in ("request_cancel", "begin_publication"):
            self.assertIn("self.phase.lock()", measurement.split(f"fn {method}(", 1)[1].split("\n    }", 1)[0])
        finish = measurement.split("let finish = ", 1)[1].split("let handover =", 1)[0]
        self.assertLess(finish.index("check_result("), finish.index("run.begin_publication(run_id, end)?"))
        self.assertLess(finish.index("run.begin_publication(run_id, end)?"), finish.index("Comparison::Pending"))
        self.assertIn('*run.phase.lock().map_err(|_| "unavailable")? = Phase::Idle;', measurement)

    def test_research_commands_take_choices_and_never_a_path(self):
        expected = {
            "research_state": "app:tauri::AppHandle",
            "set_research_membership": "app:tauri::AppHandle,joined:bool",
            "allow_research_tests": "app:tauri::AppHandle,kinds:Vec<String>,minutes_per_day:u32,"
                                    "memory_ceiling_bytes:u64,memory_free_bytes:u64",
            "disallow_research_tests": "app:tauri::AppHandle",
            "set_research_sharing": "app:tauri::AppHandle,sharing:String",
            "start_research_session": "app:tauri::AppHandle",
            "stop_research_session": "app:tauri::AppHandle",
            "research_records": "app:tauri::AppHandle,limit:u32,before_session:Option<u32>,before_number:Option<u32>",
            "export_research_records": "app:tauri::AppHandle",
            "delete_research_records": "app:tauri::AppHandle,what:String,session:Option<u32>,number:Option<u32>",
        }
        self.assertEqual(set(expected), {name for name in COMMANDS if "research" in name})
        for name, signature in expected.items():
            found = re.findall(rf"async fn {name}\(([^)]*)\)", self.handler)
            self.assertEqual([re.sub(r"\s+", "", s) for s in found], [signature], name)
        # The end of the application stops a running session.
        self.assertRegex(self.handler, r"RunEvent::Exit = event \{[^}]*ResearchService>>\(\) \{ service\.shut_down\(\)")
        # The reference measurement keeps sessions away until its work has ended.
        reference = (TAURI / "src/reference_measurement.rs").read_text(encoding="utf-8")
        self.assertRegex(reference, r"(?s)let research = [^;]*service\.measure\(\)[^;]*\"reference_busy\"[^;]*\?;"
                                    r".*spawn_blocking\(move \|\| \{\s*let _research = research;")

    def test_supervisor_role_follows_the_inference_switch(self):
        # The supervisor role is reachable from argv; only the build switch may
        # let it start. A literal `true` here would compile and pass every test.
        main = (TAURI / "src/main.rs").read_text(encoding="utf-8")
        calls = re.findall(r"run_supervisor\(([^)]*)\)", main)
        self.assertEqual([re.sub(r"\s+", "", c) for c in calls], ["args,autoference_core::INFERENCE_ENABLED"])

    def test_remote_origins_and_relaxed_csp_refuse(self):
        for suffix in ("; connect-src *", "; script-src 'unsafe-inline'",
                       "; frame-src https://fixture.invalid"):
            with self.subTest(suffix=suffix):
                config = copy.deepcopy(self.config)
                config["app"]["security"]["csp"] += suffix
                with self.assertRaises(ValueError):
                    self.check(config=config)
        config = copy.deepcopy(self.config)
        config["app"]["security"]["csp"] = config["app"]["security"]["csp"].replace(
            "http://ipc.localhost", "https://fixture.invalid")
        with self.assertRaises(ValueError):
            self.check(config=config)
        config = copy.deepcopy(self.config)
        config["app"]["windows"][0]["url"] = "https://fixture.invalid"
        with self.assertRaises(ValueError):
            self.check(config=config)

    def test_scope_and_permission_expansion_refuse(self):
        for key, value in (
            ("windows", ["*"]),
            ("permissions", self.capability["permissions"] + ["shell:default"]),
            ("remote", {"urls": ["https://fixture.invalid"]}),
        ):
            with self.subTest(key=key):
                capability = copy.deepcopy(self.capability)
                capability[key] = value
                with self.assertRaises(ValueError):
                    self.check(capability=capability)
        config = copy.deepcopy(self.config)
        config["app"]["security"]["capabilities"].append("unreviewed")
        with self.assertRaises(ValueError):
            self.check(config=config)

    def test_new_or_inconsistent_registration_and_package_override_refuse(self):
        with self.assertRaises(ValueError):
            self.check(manifest=self.manifest.replace(
                '"application_status",', '"application_status", "unreviewed",', 1))
        with self.assertRaises(ValueError):
            self.check(handler=self.handler.replace(
                "tauri::generate_handler![application_status,",
                "tauri::generate_handler![unreviewed, application_status,", 1))
        overlay = copy.deepcopy(self.overlay)
        overlay["app"] = {"security": {"csp": None}}
        with self.assertRaises(ValueError):
            self.check(overlay=overlay)
        with self.assertRaises(ValueError):
            json.loads('{"app":{"security":null,"security":{}}}',
                       object_pairs_hook=unique_object)


if __name__ == "__main__":
    unittest.main()
