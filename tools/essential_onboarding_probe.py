"""Fixture-only onboarding interaction and responsive screenshot probe.

Build with the locked TypeScript toolchain first. Run with an installed
Playwright Python package and Chromium. This optional developer probe does not
modify CI, launch Tauri, inspect real services, or exercise physical hardware.
"""
import argparse
import functools
import http.server
import pathlib
import threading

from playwright.sync_api import expect, sync_playwright


ROOT = pathlib.Path(__file__).resolve().parents[1]
FIXTURE = r"""
window.__fixture = {calls: [], saveFails: false, hardwareUnavailable: false, modelResponse: null, holdModelResponse: false, releaseModel: null};
window.__TAURI__ = {core: {invoke: async (command, args) => {
  const f = window.__fixture;
  f.calls.push(command);
  const saved = () => JSON.parse(sessionStorage.getItem("u02-test-requirements") || "null");
  const needs = (value) => ({schema:"essential-requirements-v1",
    state:value ? "loaded" : "missing", requirements:value});
  switch (command) {
    case "application_status":
      if (f.invalidStatus) return {schema:"invalid"};
      return {schema:"essential-status-v1", os:f.os || "fixture",
      architecture:f.architecture || "fixture", available_parallelism:4, development_mode:true,
      research_transmission_enabled:false, inference_enabled:false, newer_data:[], licences:[]};
    case "local_knowledge_summary":
      if (f.knowledgeFails) throw new Error("fixture knowledge read failure");
      return {schema:"essential-local-knowledge-inventory-v1",
      state:f.knowledge || "empty", counts:null, compatibility_verified:false, activation_enabled:false,
      offline_collective:f.offlineCollective};
    case "local_runtime_inventory": return {schema:"essential-runtime-inventory-v1",
      scope:"desktop_path_only", truncated:!!f.truncated, hints:f.programs || []};
    case "hardware_inventory": return f.hardwareUnavailable ?
      {schema:"essential-hardware-v1", source:"unavailable"} :
      {schema:"essential-hardware-v1", source:"desktop_native_partial",
       accelerator_interfaces:f.interfaces, processor:f.processor,
       capabilities:{cpu_models:["Fixture CPU"], logical_cpus:4, physical_cores:null,
         ram_total_bytes:8589934592, gpu_state:"unknown", gpus:[]},
       resources:{ram_available_bytes:null, gpu_used_dedicated_memory_bytes:[], admission:f.admission || "unknown"}};
    case "model_cache_inventory": return {schema:"essential-model-cache-v1",
      scope:"default_desktop_cache_hints", hints:[]};
    case "remembered_choice":
      if (args?.forget !== false) {
        f.calls.push("unexpected_forget");
        throw new Error("Unexpected settings change");
      }
      return {schema:"essential-remembered-choice-v1", names:[]};
    case "load_requirements": return needs(saved());
    case "save_requirements":
      if (f.saveFails) throw new Error("fixture save failure");
      sessionStorage.setItem("u02-test-requirements", JSON.stringify(args.request));
      return needs(saved());
    case "analyze_local_learning":
      f.learningArgs = args;
      if (f.busy) throw "learning_busy";
      if (f.holdLearning) await new Promise(resolve => { f.releaseLearning = resolve; });
      if (f.learningError) throw f.learningError;
      if (f.learning) return f.learning;
      throw "learning_unavailable";
    case "inspect_selected_gguf":
      f.ggufArgs = args;
      if (f.holdGguf) await new Promise(resolve => {f.releaseGguf = resolve});
      if (f.ggufError) throw f.ggufError;
      return f.gguf;
    case "inspect_selected_location":
      f.locationArgs = args;
      if (f.holdLocation) await new Promise(resolve => {f.releaseLocation = resolve});
      if (f.locationError) throw f.locationError;
      return f.locationReport;
    case "inspect_selected_service":
      f.serviceArgs = args;
      if (f.holdService) await new Promise(resolve => {f.releaseService = resolve});
      if (f.serviceError) throw f.serviceError;
      return f.serviceReport;
    case "inspect_local_models":
      if (f.busy) throw "inspection_busy";
      if (f.holdModelResponse) await new Promise(resolve => {f.releaseModel = resolve});
      return f.modelResponse || {schema:"essential-local-models-v1",
        scope:"fixed_loopback_metadata", inference_enabled:false,
        services:[
          {provider:"ollama", state:"metadata_responded", truncated:false, models:[]},
          {provider:"lm_studio", state:"unavailable", truncated:false, models:[]},
          {provider:"openai_compatible", state:"unavailable", truncated:false, models:[]}
        ],
        shortlist_state:saved() ? "available" : "preferences_missing",
        shortlist:saved() ? {entries:[], reason:"no_matching_hints", selected:null,
          qualified_recommendation:false, catalogue_exhaustive:false,
          download_authorized:false, execution_authorized:false} : null,
        download_enabled:false};
    default: throw new Error("Unexpected IPC command: " + command);
  }
}}};
"""
READ_ONLY = {"application_status", "local_knowledge_summary", "local_runtime_inventory",
             "hardware_inventory", "model_cache_inventory", "load_requirements",
             "reference_time_limits", "runtime_folder_status", "research_state"}


def capture(page, output, label):
    for width in (320, 768, 1440):
        page.set_viewport_size({"width": width, "height": 900})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), (
            label, width, "horizontal overflow")
        # A select can clip its selected label even when the document fits.
        # Check all requirement options with the rendered font and a conservative
        # reserve for the native dropdown indicator; screenshots remain necessary.
        clipped = page.locator("#requirements-form select:visible").evaluate_all("""selects => {
          const canvas = document.createElement("canvas");
          const ctx = canvas.getContext("2d");
          return selects.flatMap(select => {
            const style = getComputedStyle(select);
            ctx.font = [style.fontWeight, style.fontSize, style.fontFamily].join(" ");
            const budget = select.clientWidth - parseFloat(style.paddingLeft)
              - parseFloat(style.paddingRight) - 18;
            return [...select.options].filter(option =>
              ctx.measureText(option.textContent || "").width > budget
            ).map(option => select.id + ": " + option.value);
          });
        }""")
        assert not clipped, (label, width, "option text exceeds width budget", clipped)
        if label.startswith("selected-runtime-"):
            separation = page.evaluate("""() => {
              const a = document.querySelector("#inspect-folder").getBoundingClientRect();
              const b = document.querySelector("#inspect-runtime").getBoundingClientRect();
              return Math.max(b.top - a.bottom, b.left - a.right);
            }""")
            assert separation >= 5, (label, width, "focus outline overlaps another button", separation)
        if label == "chat-stream-fixture-en":
            gap = page.evaluate("""() => {
              const response = document.querySelector("[data-chat-response]");
              const stop = document.querySelector("[data-chat-stop]");
              const style = getComputedStyle(response);
              const outline = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
              return stop.getBoundingClientRect().top - response.getBoundingClientRect().bottom - outline;
            }""")
            assert gap >= 3, (label, width, "response focus outline overlaps stop control", gap)
        page.screenshot(path=str(output / f"{label}-{width}.png"), full_page=True)


def open_panel(page, name, heading):
    page.get_by_role("button", name=name, exact=True).press("Enter")
    expect(page.locator(heading)).to_be_focused()


def probe(page, url, output):
    page.goto(url)
    expect(page.locator("#guide-goal-state")).to_have_text("No saved preferences yet.")
    expect(page.locator("#guide-device-state")).to_have_text(
        "Some device information is available. This is not a safety check.")
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY
    assert page.get_by_role("list", name="Get ready for local AI in three steps").count() == 1
    expect(page.get_by_role("heading", name="Why Autoference exists")).to_be_visible()
    expect(page.locator('[data-i18n="research_purpose"]')).to_contain_text("not your personal activity")
    expect(page.locator('[data-i18n="research_exchange"]')).to_contain_text(
        "cannot be traced to a person")
    expect(page.locator('[data-i18n="research_boundary"]')).to_contain_text(
        "not continuous system-wide tuning")
    page.keyboard.press("Tab")
    expect(page.locator(".skip")).to_be_focused()
    page.keyboard.press("Enter")
    expect(page.locator("#content")).to_be_focused()
    capture(page, output, "now-en")

    open_panel(page, "Choose or update your preferences", "#needs-title")
    expect(page.locator('nav [data-view="needs"]')).to_have_attribute("aria-current", "page")
    assert not page.locator("#now").is_visible()
    page.keyboard.press("Tab")
    expect(page.get_by_role("combobox", name="Main use")).to_be_focused()
    page.get_by_role("button", name="Save preferences", exact=True).press("Enter")
    assert "save_requirements" not in page.evaluate("window.__fixture.calls")
    values = {"task": "coding", "language": "nl", "priority": "balanced",
              "modality": "text", "storage": "15", "responsiveness": "high"}
    for field, value in values.items():
        page.locator("#needs-" + field).select_option(value)
    expect(page.locator("#needs-state")).to_have_text("Preferences changed but not saved.")
    page.evaluate("window.__fixture.saveFails = true")
    page.get_by_role("button", name="Save preferences", exact=True).press("Enter")
    expect(page.locator("#needs-state")).to_have_text(
        "Preferences could not be saved. Your choices remain here; try saving again.")
    for field, value in values.items():
        expect(page.locator("#needs-" + field)).to_have_value(value)
    page.evaluate("window.__fixture.saveFails = false")
    page.get_by_role("button", name="Save preferences", exact=True).press("Enter")
    expect(page.locator("#needs-state")).to_have_text("Preferences saved on this device.")
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY | {"save_requirements"}
    capture(page, output, "needs-en")

    open_panel(page, "Next: review device", "#device-title")
    expect(page.locator("#physical-cores")).to_have_text("Unknown")
    expect(page.locator("#ram-available")).to_have_text("Unknown")
    capture(page, output, "device-en")
    open_panel(page, "Next: view local AI options", "#runtimes-title")
    expect(page.locator('#runtimes [data-i18n="runtime_scope"]')).to_have_text(
        "Autoference looks in the folders where your system finds programs and in known places for libraries. "
        "Looking for these programs and libraries contacts no running program.")
    expect(page.locator("#rocm-missing dt").first).to_have_text("ROCm / HIP (AMD) · HIP runtime library")
    assert "inspect_local_models" not in page.evaluate("window.__fixture.calls")
    unavailable = {
        "schema": "essential-local-models-v1", "scope": "fixed_loopback_metadata",
        "inference_enabled": False, "download_enabled": False,
        "shortlist_state": "metadata_unavailable", "shortlist": None,
        "services": [
            {"provider": provider, "state": state, "truncated": False, "models": []}
            for provider, state in (
                ("ollama", "unavailable"), ("lm_studio", "authentication_required"),
                ("openai_compatible", "invalid_response"),
            )
        ],
    }
    page.evaluate("(response) => { window.__fixture.modelResponse = response }", unavailable)
    page.get_by_role("button", name="Check local services").press("Enter")
    expect(page.locator("#model-service-state")).to_contain_text(
        "No local service returned usable model metadata.", timeout=2000)
    expect(page.locator("#shortlist-state")).to_contain_text(
        "This does not establish that no model exists.")
    expect(page.locator(".model-hypothesis")).to_have_count(0)
    expect(page.get_by_text("No model entries reported")).to_have_count(0)
    open_panel(page, "Now", "#now-title")
    expect(page.locator("#guide-ai-state")).to_have_text(
        "Local service metadata is unavailable or unsupported.")
    assert page.evaluate("window.__fixture.calls.filter(c => c === 'inspect_local_models').length") == 1
    open_panel(page, "Local AI", "#runtimes-title")
    capture(page, output, "local-ai-no-metadata-en")
    page.locator("#language").select_option("nl")
    expect(page.locator("#model-service-state")).to_contain_text(
        "Geen lokale dienst heeft bruikbare modelmetadata teruggegeven.")
    capture(page, output, "local-ai-no-metadata-nl")
    page.locator("#language").select_option("en")
    page.evaluate("window.__fixture.modelResponse = null")
    page.get_by_role("button", name="Check local services").press("Enter")
    expect(page.locator("#model-service-state")).to_have_text("The usual addresses on this computer were checked.")
    expect(page.get_by_text("No model entries reported")).to_be_visible()
    expect(page.locator("#shortlist-state")).to_have_text(
        "No matching hints in the inspected entries. Other models or services may exist.")
    assert page.evaluate("window.__fixture.calls.filter(c => c === 'inspect_local_models').length") == 2
    capture(page, output, "local-ai-en")
    open_panel(page, "Now", "#now-title")
    expect(page.locator("#guide-device-state")).to_contain_text("Reviewed this session.")
    expect(page.locator("#guide-ai-state")).to_have_text(
        "Metadata scan completed; compatibility is not verified.")
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY | {
        "save_requirements", "inspect_local_models"}

    # WebKit can change the selected option via AT-SPI without a change event.
    menu = page.get_by_role("combobox", name="App language")
    menu.focus()
    menu.evaluate("select => select.value = 'fr'")
    menu.press("Tab")
    expect(page.locator("html")).to_have_attribute("lang", "fr")
    assert page.evaluate("localStorage.getItem('autoference.ui-language.v1')") == "fr"
    page.locator("#language").select_option("en")
    page.get_by_role("combobox", name="App language").select_option("nl")
    expect(page.locator("html")).to_have_attribute("lang", "nl")
    expect(page.locator("#language-state")).to_have_text("Apptaal op dit apparaat opgeslagen.")
    expect(page.get_by_role("status", name="Apptaal op dit apparaat opgeslagen.", exact=True)).to_be_visible()
    expect(page.locator("#runtimes")).to_contain_text("maakt geen verbinding met actieve programma's")
    expect(page.locator("#rocm-missing dt").first).to_have_text("ROCm / HIP (AMD) · HIP-runtimebibliotheek")
    page.reload()
    expect(page.locator("#guide-goal-state")).to_have_text("Opgeslagen voorkeuren geladen.")
    expect(page.locator("html")).to_have_attribute("lang", "nl")
    expect(page.get_by_role("combobox", name="Apptaal")).to_have_value("nl")
    expect(page.locator("#language-state")).to_have_accessible_name("Apptaal op dit apparaat opgeslagen.")
    expect(page.locator("#language")).to_have_accessible_description("Apptaal op dit apparaat opgeslagen.")
    expect(page.get_by_role("heading", name="Waarom Autoference bestaat")).to_be_visible()
    expect(page.locator('[data-i18n="research_purpose"]')).to_contain_text(
        "niet je persoonlijke activiteiten")
    expect(page.locator('[data-i18n="research_boundary"]')).to_contain_text(
        "Deze toekomstige voordelen zijn nog niet aangetoond.")
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY
    capture(page, output, "now-nl")
    open_panel(page, "Jouw wensen", "#needs-title")
    expect(page.locator("#needs-responsiveness")).to_have_value("high")
    capture(page, output, "needs-nl")
    open_panel(page, "Nu", "#now-title")
    page.evaluate("window.__fixture.hardwareUnavailable = true")
    page.get_by_role("button", name="Apparaat controleren").press("Enter")
    expect(page.locator("#guide-device-state")).to_have_text(
        "Apparaatinformatie ontbreekt of is onbekend. Je kunt deze wel bekijken.")
    open_panel(page, "Bekijk apparaatinformatie", "#device-title")
    expect(page.locator("#ram-total")).to_have_text("Onbekend")
    capture(page, output, "device-unknown-nl")
    open_panel(page, "Volgende: bekijk lokale AI-opties", "#runtimes-title")
    assert "inspect_local_models" not in page.evaluate("window.__fixture.calls")
    page.evaluate("""() => {
      const original = Storage.prototype.setItem;
      Storage.prototype.setItem = function(key, value) {
        if (key === "autoference.ui-language.v1") throw new Error("fixture storage denial");
        return original.call(this, key, value);
      };
    }""")
    page.get_by_role("combobox", name="Apptaal").select_option("en")
    expect(page.locator("#language-state")).to_have_text(
        "Language changed for this session; it could not be saved.")
    expect(page.locator("#language-state")).to_have_accessible_name(
        "Language changed for this session; it could not be saved.")
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY


def probe_shortlist(page, url, output):
    """Presentation fixtures, not a local service or a scientific result."""
    page.goto(url)
    page.evaluate("localStorage.removeItem('autoference.ui-language.v1')")
    page.reload()
    expect(page.locator("#guide-goal-state")).to_have_text("No saved preferences yet.")
    values = {"task": "coding", "language": "nl", "priority": "balanced",
              "modality": "text", "storage": "15", "responsiveness": "high"}
    page.evaluate("(values) => sessionStorage.setItem('u02-test-requirements', JSON.stringify(values))", values)
    page.reload()
    expect(page.locator("#guide-goal-state")).to_have_text("Saved preferences loaded.")
    open_panel(page, "Local AI", "#runtimes-title")
    name = '<img src=x onerror="window.__fixture.injected=true">'
    model = {"name": name, "size_bytes": 1073741824, "kind": "llm",
             "loaded": False, "architecture": None, "quantization": None, "format": "gguf"}
    row = {"source": "lm_studio", "name": name, "hypothesis": "plausible",
           "task_fit": "unknown", "language_fit": "unknown", "modality_fit": "reported_match",
           "storage_fit": "unknown", "context_fit": "unknown", "compatibility": "not_verified",
           "license_verified": False, "download_authorized": False, "execution_authorized": False}
    shortlist = {"entries": [row], "reason": "unqualified_hypothesis", "selected": None,
                 "qualified_recommendation": False, "catalogue_exhaustive": False,
                 "download_authorized": False, "execution_authorized": False}
    response = {"schema": "essential-local-models-v1", "scope": "fixed_loopback_metadata",
                "inference_enabled": False, "download_enabled": False, "shortlist_state": "available",
                "shortlist": shortlist,
                "services": [{"provider": "lm_studio", "state": "metadata_responded",
                              "truncated": False, "models": [model]}]}
    page.evaluate("(response) => {window.__fixture.modelResponse = response}", response)
    page.get_by_role("button", name="Check local services").press("Enter")
    expect(page.locator("#shortlist-state")).to_have_text("One plausible metadata hypothesis. Not selected or verified.")
    expect(page.locator(".model-hypothesis")).to_have_text("Plausible from reported metadata")
    expect(page.locator("#model-service-list")).to_contain_text(name)
    expect(page.locator("#model-service-list img")).to_have_count(0)
    assert not page.evaluate("window.__fixture.injected === true")
    capture(page, output, "shortlist-en")
    page.get_by_role("combobox", name="App language").select_option("nl")
    expect(page.locator(".model-hypothesis")).to_have_text("Plausibel op basis van gemelde metadata")
    capture(page, output, "shortlist-nl")
    page.get_by_role("combobox", name="Apptaal").select_option("en")
    open_panel(page, "Your needs", "#needs-title")
    page.locator("#needs-task").select_option("study")
    assert page.evaluate("window.__fixture.calls.filter(c=>c==='inspect_local_models').length") == 1
    page.get_by_role("button", name="Save preferences").press("Enter")
    expect(page.locator("#needs-state")).to_have_text("Preferences saved on this device.")
    open_panel(page, "Local AI", "#runtimes-title")
    expect(page.locator("#shortlist-state")).to_have_text(
        "Preferences changed. Save them and check local services again to refresh hypotheses.")
    expect(page.locator(".model-hypothesis")).to_have_count(0)
    assert page.evaluate("window.__fixture.calls.filter(c=>c==='inspect_local_models').length") == 1

    # A reply arriving after a preference change must not revive stale evidence.
    page.evaluate("window.__fixture.holdModelResponse = true")
    page.get_by_role("button", name="Check local services").press("Enter")
    page.wait_for_function("typeof window.__fixture.releaseModel === 'function'")
    open_panel(page, "Your needs", "#needs-title")
    page.locator("#needs-task").select_option("analysis")
    page.get_by_role("button", name="Save preferences").press("Enter")
    expect(page.locator("#needs-state")).to_have_text("Preferences saved on this device.")
    open_panel(page, "Local AI", "#runtimes-title")
    page.evaluate("window.__fixture.holdModelResponse = false; window.__fixture.releaseModel()")
    expect(page.locator("#shortlist-state")).to_have_text(
        "Preferences changed. Save them and check local services again to refresh hypotheses.")
    expect(page.locator(".model-hypothesis")).to_have_count(0)
    assert page.evaluate("window.__fixture.calls.filter(c=>c==='inspect_local_models').length") == 2

    # Malformed authority, mismatched identities and unavailable metadata must not render hypotheses.
    response["shortlist"]["execution_authorized"] = True
    page.evaluate("(response) => {window.__fixture.modelResponse = response}", response)
    page.get_by_role("button", name="Check local services").press("Enter")
    expect(page.locator("#shortlist-state")).to_have_text(
        "The metadata hypotheses are unavailable or invalid; no recommendation.")
    expect(page.locator(".model-hypothesis")).to_have_count(0)
    response["shortlist"]["execution_authorized"] = False
    response["shortlist"]["entries"][0]["name"] = "different identity"
    page.evaluate("(response) => {window.__fixture.modelResponse = response}", response)
    page.get_by_role("button", name="Check local services").press("Enter")
    expect(page.locator("#shortlist-state")).to_have_text(
        "The metadata hypotheses are unavailable or invalid; no recommendation.")
    expect(page.locator(".model-hypothesis")).to_have_count(0)
    response["shortlist"]["entries"] = []
    response["services"][0]["models"] = []
    for scope in ("fixed_loopback_metadata", "unsupported"):
        response["scope"] = scope
        if scope == "unsupported":
            response["services"] = []
        page.evaluate("(response) => {window.__fixture.modelResponse = response}", response)
        page.get_by_role("button", name="Check local services").press("Enter")
        expect(page.locator("#shortlist-state")).to_have_text(
            "The metadata hypotheses are unavailable or invalid; no recommendation.")
    response["shortlist_state"], response["shortlist"] = "metadata_unavailable", None
    page.evaluate("(response) => {window.__fixture.modelResponse = response}", response)
    page.get_by_role("button", name="Check local services").press("Enter")
    expect(page.locator("#shortlist-state")).to_have_text(
        "No usable local service metadata was received. This does not establish that no model exists.")
    expect(page.locator(".model-hypothesis")).to_have_count(0)
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY | {
        "save_requirements", "inspect_local_models"}
    print("Local unverified shortlist presentation fixtures passed.")



def probe_chat(page, url, output):
    """Read-only production view plus an explicitly isolated synthetic view."""
    page.goto(url)
    page.evaluate("localStorage.removeItem('autoference.ui-language.v1')")
    page.reload()
    expect(page.locator("#guide-goal-state")).to_have_text("No saved preferences yet.")
    expect(page.locator("#guide-device-state")).to_have_text(
        "Some device information is available. This is not a safety check.")
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY
    open_panel(page, "Local AI", "#runtimes-title")
    expect(page.locator("#chat-presentation")).to_be_hidden()
    expect(page.locator("[data-chat-status]")).to_have_text("Local chat is not available in this build.")
    expect(page.locator("[data-chat-stop]")).to_be_disabled()
    expect(page.locator("#chat-presentation textarea")).to_have_count(0)
    capture(page, output, "chat-unavailable-en")
    page.locator("#language").select_option("nl")
    expect(page.locator("[data-chat-status]")).to_have_text("Lokale chat is niet beschikbaar in deze versie.")
    capture(page, output, "chat-unavailable-nl")
    page.locator("#language").select_option("en")
    initial_calls = page.evaluate("window.__fixture.calls.slice()")
    initial_storage = page.evaluate("JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage)])")

    # The fixture injects only observations into a separate instance of the
    # actual component, never an application command or executable backend.
    page.evaluate("""async () => {
      const {LocalChatPresentation} = await import("./chat-presentation.js");
      const original = document.querySelector("#chat-presentation");
      const root = original.cloneNode(true);
      original.replaceWith(root);
      const view = new LocalChatPresentation(root, "en");
      const f = window.__chatTest = {view, calls: 0};
      f.cancel = () => {
        f.calls++;
        return new Promise((resolve, reject) => {f.resolve = resolve; f.reject = reject;});
      };
      f.current = view.observe(f.cancel);
      f.current.phase("awaiting_admission");
    }""")
    status = page.locator("[data-chat-status]")
    response = page.locator("[data-chat-response]")
    detail = page.locator("[data-chat-detail]")
    stop = page.get_by_role("button", name="Stop local task")
    expect(status).to_have_text("Waiting for native admission.")
    page.evaluate("""() => {
      const f = window.__chatTest;
      f.current.event({kind:"chunk", content:"must not be shown"});
      f.current.phase("starting");
      f.current.phase("running");
      f.current.event({kind:"chunk", content:"Hello "});
      f.current.event({kind:"chunk", content:"<img src=x onerror=alert(1)> 🌱"});
    }""")
    expect(response).to_have_text("Hello <img src=x onerror=alert(1)> 🌱")
    expect(response.locator("img")).to_have_count(0)
    expect(page.get_by_role("region", name="Local response")).to_be_visible()
    response.focus()
    expect(response).to_be_focused()
    capture(page, output, "chat-stream-fixture-en")
    page.evaluate("""() => {
      const f = window.__chatTest;
      f.current.event({kind:"final_observed"});
      f.current.event({kind:"end_marker"});
    }""")
    expect(status).to_have_text("Local task running.")
    stop.press("Enter")
    expect(detail).to_have_text("Stop requested — waiting for native status.")
    expect(stop).to_be_disabled()
    assert page.evaluate("window.__chatTest.calls") == 1
    page.evaluate('window.__chatTest.reject(new Error("private fixture failure"))')
    expect(detail).to_have_text("Stop request failed. Try again.")
    stop.press("Enter")
    assert page.evaluate("window.__chatTest.calls") == 2
    page.evaluate("""() => {
      const f = window.__chatTest;
      f.resolve();
      f.current.phase("draining_cancel");
    }""")
    expect(status).to_have_text("Stopping — waiting for native cleanup.")
    page.evaluate("""() => {
      const current = window.__chatTest.current;
      current.phase("running");
      current.phase("draining_complete");
      current.event({kind:"chunk",content:"late"});
    }""")
    expect(status).to_have_text("Stopping — waiting for native cleanup.")
    expect(response).to_have_text("Hello <img src=x onerror=alert(1)> 🌱")
    page.evaluate('window.__chatTest.current.phase("cancelled")')
    expect(status).to_have_text("Task cancelled.")
    expect(detail).to_have_text("The displayed response may be incomplete.")
    page.evaluate("""() => {
      const f = window.__chatTest;
      const previous = f.current;
      f.current = f.view.observe(f.cancel);
      f.current.phase("running");
      previous.event({kind:"chunk",content:"stale"});
      previous.phase("completed");
      f.current.event({kind:"chunk", content:"new"});
      f.current.event({kind:"chunk", content:"x".repeat(1048576)});
    }""")
    expect(status).to_have_text("Local task running.")
    expect(response).to_have_text("new")
    expect(detail).to_have_text("The displayed response may be incomplete.")
    page.evaluate('window.__chatTest.current.phase("recovery_required")')
    expect(status).to_have_text("Native recovery required; no new task is safe to start.")
    expect(stop).to_be_disabled()
    page.evaluate("""() => {
      const f = window.__chatTest;
      f.current = f.view.observe(f.cancel);
      f.current.phase("running");
      f.current.event({kind:"chunk",content:"partial"});
      f.current.phase("draining_complete");
    }""")
    expect(status).to_have_text("Response ended — waiting for native cleanup.")
    page.evaluate('window.__chatTest.current.phase("completed")')
    expect(status).to_have_text("Task completed; cleanup confirmed.")
    expect(detail).to_have_text("The displayed response may be incomplete.")
    page.evaluate("""() => {
      const f = window.__chatTest;
      f.current = f.view.observe(f.cancel);
      f.current.phase("running");
      f.current.event({kind:"chunk",content:"partial"});
      f.current.phase("failed");
      f.current.phase("running");
      f.view.setLanguage("nl");
    }""")
    expect(status).to_have_text("Taak mislukt.")
    expect(response).to_have_text("partial")
    page.evaluate("""() => {
      const f = window.__chatTest;
      f.view.setLanguage("en");
      f.current = f.view.observe(f.cancel);
      f.current.phase("running");
      f.current.event({kind:"chunk",content:"partial"});
      f.current.phase("<img src=x>");
      f.current.event({kind:"chunk",content:"late"});
    }""")
    expect(status).to_have_text("Native task status is unknown. A fresh observation is required.")
    expect(response).to_have_text("partial")
    expect(detail).to_have_text("The displayed response may be incomplete.")
    expect(stop).to_be_disabled()
    page.evaluate("window.__chatTest.view.clear()")
    expect(response).to_be_hidden()
    assert page.evaluate("window.__fixture.calls") == initial_calls
    assert page.evaluate("JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage)])") == initial_storage
    print("Local chat presentation fixtures passed; no new IPC or storage.")



def probe_selected_learning(page, url, output):
    page.goto(url)
    expect(page.locator("#refresh")).to_be_enabled()
    page.locator("#language").select_option("en")
    open_panel(page, "Local knowledge", "#knowledge-title")
    choose = page.locator("#learn-gguf")
    plain = page.locator("#learn-local")
    scope = page.locator("#learning-execution")
    details = page.locator("#learning-details")
    state = page.locator("#learning-state")
    expect(choose).to_be_hidden()
    report = dict(schema="essential-local-learning-v1", state="learning_insufficient", scope="cpu",
                  source="latest_completed_local_session", objective="cold_screen_combined",
                  model_match_required=True, compatibility_verified=False, activation_enabled=False,
                  research_transmission_enabled=False, eligible_rows=1, unique_cells=1,
                  evaluation=None, hypothesis=None)

    def setup(**kwargs):
        page.evaluate("opts => Object.assign(window.__fixture, opts)", kwargs)

    setup(os="linux", learning=report, holdLearning=True)
    page.locator("#refresh").press("Enter")
    expect(choose).to_be_visible()
    assert "analyze_local_learning" not in page.evaluate("window.__fixture.calls")
    choose.press("Enter")
    for control in (choose, plain, scope):
        expect(control).to_be_disabled()
    assert page.evaluate("window.__fixture.learningArgs") == dict(scope="cpu", matchGguf=True, language="en")
    page.evaluate("window.__fixture.releaseLearning()")
    expect(choose).to_be_focused()
    expect(state).to_contain_text("The selected model matches the session.")
    expect(details).to_contain_text("Eligible recorded measurements")
    capture(page, output, "selected-learning-en")
    setup(holdLearning=False, learningError="cancelled")
    choose.press("Enter")
    expect(state).to_have_text("Inspection cancelled.")
    expect(details).to_be_empty()
    setup(learningError=None, busy=True)
    choose.press("Enter")
    expect(state).to_contain_text("Another local task is active.")
    setup(busy=False, learning=dict(report, model_match_required=False))
    plain.press("Enter")
    expect(plain).to_be_focused()
    expect(state).to_have_text("Too few distinct eligible configurations for separate training, calibration and evaluation.")
    assert page.evaluate("window.__fixture.learningArgs.matchGguf") is False
    evaluated = dict(report, state="learning_validated", eligible_rows=20, unique_cells=20,
                     evaluation=dict(training=10, calibration=5, evaluated=5, predicted=4, accepted=True,
                                     kernel_mae_with_fallback=1, median_mae=2, interval_coverage=1),
                     hypothesis=dict(parameter="threads", value=2, prediction=3, lower=1, upper=5))
    setup(learning=evaluated)
    choose.press("Enter")
    expect(details).to_contain_text("threads = 2")
    for invalid in (dict(report, model_match_required=False), dict(report, model_sha256="fixture"),
                    dict(report, unique_cells=2), dict(evaluated, state="learning_abstained"),
                    dict(evaluated, hypothesis=dict(evaluated["hypothesis"], parameter="unknown")),
                    dict(evaluated, hypothesis=dict(evaluated["hypothesis"], lower=6))):
        setup(learning=invalid, holdLearning=True, releaseLearning=None)
        calls = page.evaluate("window.__fixture.calls").count("analyze_local_learning")
        choose.press("Enter")
        expect(choose).to_be_disabled()
        expect(state).to_have_text("Checking the native application…")
        assert page.evaluate("window.__fixture.calls").count("analyze_local_learning") == calls + 1
        page.evaluate("window.__fixture.releaseLearning()")
        expect(choose).to_be_enabled()
        expect(state).to_have_text("Unavailable")
        expect(details).to_be_empty()
    setup(learning=report, holdLearning=True)
    choose.press("Enter")
    expect(choose).to_be_disabled()
    page.locator("#refresh").press("Enter")
    page.evaluate("window.__fixture.releaseLearning()")
    expect(choose).to_be_enabled()
    expect(state).to_have_text("Unknown")
    expect(details).to_be_empty()
    setup(holdLearning=False)
    choose.press("Enter")
    expect(details).to_contain_text("Eligible recorded measurements")
    scope.select_option("hybrid")
    expect(details).to_be_empty()
    page.locator("#language").select_option("nl")
    setup(learning=dict(report, state="learning_model_mismatch", scope="hybrid", eligible_rows=0, unique_cells=0))
    choose.press("Enter")
    expect(choose).to_be_focused()
    assert page.evaluate("window.__fixture.learningArgs") == dict(scope="hybrid", matchGguf=True, language="nl")
    expect(state).to_contain_text("Het gekozen model wijkt af")
    expect(details).to_be_empty()
    capture(page, output, "selected-learning-nl")


def probe_gguf(page, url, output):
    page.goto(url)
    expect(page.locator("#refresh")).to_be_enabled()
    page.locator("#language").select_option("en")
    open_panel(page, "Local AI", "#runtimes-title")
    expect(page.locator("#gguf")).to_be_hidden()
    report = {"schema": "essential-selected-gguf-v1", "version": 3, "file_bytes": 1073741824, "file_count": 2,
              "reference_minimum": 8192, "declares_minimum": True,
              "context": 9000, "tensors": 2, "execution_enabled": False, "compatibility_verified": False}
    page.evaluate("report => Object.assign(window.__fixture, {os:'linux', gguf:report})", report)
    page.locator("#refresh").press("Enter")
    choose = page.locator("#inspect-gguf")
    details = page.locator("#gguf-details")
    state = page.locator("#gguf-state")
    expect(choose).to_be_enabled()
    assert "inspect_selected_gguf" not in page.evaluate("window.__fixture.calls")
    choose.press("Enter")
    expect(choose).to_be_focused()
    expect(details).to_contain_text("9,000")
    expect(details).to_contain_text("Reference minimum in tokens")
    expect(details.get_by_text("Files checked", exact=True).locator("xpath=following-sibling::dd[1]")).to_have_text("2")
    expect(state).to_contain_text("The declared context meets the reference minimum.")
    expect(state).to_contain_text("SHA-256 computed.")
    expect(details).not_to_contain_text("RAM for CPU inference")
    expect(details).not_to_contain_text("Memory and I/O pressure")
    page.evaluate("Object.assign(window.__fixture.gguf, {checksums_matched:true, reference_q8_kv_bytes:35651584})")
    for shortfall, label in ((None, "Could not check available RAM."),
                             (False, "Total memory needs are unknown."),
                             (True, "Too little RAM after the safety reserve.")):
        page.evaluate("v => window.__fixture.gguf.cpu_cache_shortfall = v", shortfall)
        choose.press("Enter")
        expect(details).to_contain_text(label)
        expect(details).to_contain_text("RAM for CPU inference at inspection")
        expect(details).to_contain_text("Could not verify both pressure readings.")
    for exceeded, label in ((False, "Both readings were within the CPU limits."),
                            (True, "Check again when the system is less busy.")):
        page.evaluate("v => window.__fixture.gguf.cpu_pressure_exceeded = v", exceeded)
        choose.press("Enter")
        expect(details).to_contain_text(label)
        expect(details).not_to_contain_text("Could not verify both pressure readings.")
    for cache, peak, label in ((False, False, "within 91% of RAM left after the safety reserve. Process limits remain unverified."),
                               (None, None, "Could not check available RAM."),
                               (False, True, "The estimated peak exceeds the CPU budget of 91%"),
                               (True, True, "Too little RAM after the safety reserve.")):
        page.evaluate("""v => Object.assign(window.__fixture.gguf,
            {reference_cpu_peak_bytes:6611229736, cpu_cache_shortfall:v[0], cpu_peak_shortfall:v[1]})""",
                      [cache, peak])
        choose.press("Enter")
        expect(details).to_contain_text(label)
        expect(details).to_contain_text("6,611,229,736")
        expect(details).not_to_contain_text("Total memory needs are unknown.")
    expect(state).to_contain_text("Each SHA-256 matches the value you entered.")
    expect(state).to_contain_text("Flash Attention, batch 256 and microbatch 64")
    expect(state).to_contain_text("excludes model weights and working memory")
    expect(details).to_contain_text("35,651,584")
    assert page.evaluate("window.__fixture.ggufArgs") == {"language": "en"}
    capture(page, output, "selected-gguf-en")
    page.locator("#language").select_option("nl")
    expect(details).to_contain_text("9.000")
    expect(state).to_contain_text("De gemelde context voldoet aan het referentieminimum.")
    expect(state).to_contain_text("Elke SHA-256 komt overeen met de ingevoerde waarde.")
    expect(state).to_contain_text("exclusief modelgewichten en werkgeheugen")
    expect(details).to_contain_text("35.651.584")
    expect(details).to_contain_text("6.611.229.736")
    expect(state).to_contain_text("Flash Attention, batch 256 en microbatch 64")
    expect(details).to_contain_text("Te weinig RAM na aftrek van de veiligheidsreserve.")
    expect(details).to_contain_text("Geheugen- en I/O-druk bij controle")
    expect(details).to_contain_text("Controleer opnieuw als het systeem minder belast is.")
    expect(details).to_contain_text("Gecontroleerde bestanden")
    capture(page, output, "selected-gguf-nl")
    page.evaluate("Object.assign(window.__fixture.gguf, {cpu_cache_shortfall:false, cpu_pressure_exceeded:false})")
    choose.press("Enter")
    expect(details).to_contain_text("Het geschatte piekverbruik is hoger dan het CPU-budget van 91%")
    expect(details).to_contain_text("Beide metingen bleven binnen de grenzen")
    page.evaluate("window.__fixture.gguf.cpu_pressure_exceeded = null")
    page.evaluate("window.__fixture.gguf.cpu_peak_shortfall = false")
    choose.press("Enter")
    expect(details).to_contain_text("De schatting bleef binnen 91%")
    expect(details).to_contain_text("Proceslimieten blijven ongeverifieerd.")
    expect(details).to_contain_text("De druk kon niet voor beide bronnen worden vastgesteld.")
    page.evaluate("Object.assign(window.__fixture.gguf, {reference_cpu_peak_bytes:null, cpu_peak_shortfall:null})")
    for shortfall, label in ((False, "Het totale geheugengebruik is onbekend."),
                             (None, "Het beschikbare RAM kon niet worden gecontroleerd.")):
        page.evaluate("v => window.__fixture.gguf.cpu_cache_shortfall = v", shortfall)
        choose.press("Enter")
        expect(details).to_contain_text(label)
        expect(details).not_to_contain_text("Te weinig RAM")
    for code, warning in (("checksum", "64 hexadecimale tekens"), ("mismatch", "SHA-256 komt niet overeen.")):
        page.evaluate("code => window.__fixture.ggufError = code", code)
        choose.press("Enter")
        expect(state).to_contain_text(warning)
        expect(state).not_to_contain_text("Elke SHA-256")
        expect(details).to_be_empty()
    page.evaluate("window.__fixture.ggufError = null")
    for context, warning in ((8000, "De gemelde context is te klein"),
                             (None, "Het bestand vermeldt geen bruikbare contextlengte")):
        page.evaluate("r => window.__fixture.gguf = r", dict(report, context=context, declares_minimum=False))
        choose.press("Enter")
        expect(state).to_contain_text(warning)
        expect(details).to_contain_text("8.192")
        expect(details).not_to_contain_text("KV-cache")
        expect(details).to_contain_text("Onbekend" if context is None else "8.000")
    page.evaluate("window.__fixture.ggufError = 'cancelled'")
    choose.press("Enter")
    expect(state).to_have_text("Controle geannuleerd.")
    expect(choose).to_be_focused()
    expect(details).to_be_empty()
    assert page.evaluate("window.__fixture.ggufArgs") == {"language": "nl"}
    page.evaluate("window.__fixture.ggufError = 'inspection_busy'")
    choose.press("Enter")
    expect(state).to_contain_text("Er loopt al een lokale taak.")
    expect(details).to_be_empty()
    page.evaluate("window.__fixture.ggufError = null")
    page.locator("#language").select_option("en")
    peak_report = dict(report, reference_q8_kv_bytes=35651584, reference_cpu_peak_bytes=6611229736,
                       cpu_cache_shortfall=False, cpu_peak_shortfall=False)
    for unsafe in (dict(report, execution_enabled=True), dict(report, compatibility_verified=True),
                   dict(report, path="fixture"), dict(report, digest="fixture"),
                   dict(peak_report, approved=True), dict(peak_report, extra=None),
                   dict(report, cpu_pressure_exceeded=True), dict(peak_report, cpu_pressure_exceeded="false"),
                   dict(peak_report, cpu_pressure_exceeded=0),
                   dict(peak_report, reference_cpu_peak_bytes=1073741824),
                   dict(peak_report, reference_cpu_peak_bytes=2**53),
                   dict(peak_report, cpu_cache_shortfall=True), dict(peak_report, cpu_peak_shortfall=None),
                   dict(peak_report, reference_cpu_peak_bytes=None), dict(peak_report, cpu_peak_shortfall=1),
                   dict(peak_report, reference_q8_kv_bytes=None),
                   dict(report, reference_q8_kv_bytes=0), dict(report, reference_q8_kv_bytes=2**53),
                   dict(report, reference_q8_kv_bytes=1.5), dict(report, reference_q8_kv_bytes="35651584"),
                   dict(report, reference_q8_kv_bytes=35651584, context=1024, declares_minimum=False),
                   dict(report, cpu_cache_shortfall=False), dict(report, cpu_cache_shortfall=True),
                   dict(report, reference_q8_kv_bytes=35651584, cpu_cache_shortfall="false"),
                   dict(report, reference_q8_kv_bytes=35651584, cpu_cache_shortfall=0),
                   dict(report, file_count=0), dict(report, file_count=129), dict(report, file_count=1.5),
                   dict(report, file_count=None), dict(report, checksums_matched="true"), dict(report, checksums_matched=1),
                   dict(report, context=1024), dict(report, context=None), dict(report, declares_minimum=False),
                   dict(report, reference_minimum=1024), dict(report, declares_minimum=1),
                   dict(report, version=4), dict(report, tensors=0), dict(report, file_bytes=2**53)):
        page.evaluate("report => window.__fixture.gguf = report", unsafe)
        choose.press("Enter")
        expect(state).to_have_text("Unavailable")
        expect(details).to_be_empty()
    page.evaluate("report => Object.assign(window.__fixture, {holdGguf:true, gguf:report})", report)
    choose.press("Enter")
    expect(choose).to_be_disabled()
    page.locator("#refresh").press("Enter")
    expect(page.locator("#refresh")).to_be_enabled()
    page.evaluate("window.__fixture.releaseGguf()")
    expect(choose).to_be_enabled()
    expect(state).to_be_empty()
    expect(details).to_be_empty()
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY | {"remembered_choice", "inspect_selected_gguf"}
    folder = page.locator("#inspect-folder")
    runtime = page.locator("#inspect-runtime")
    location = page.locator("#location-state")
    root = {"schema": "essential-location-v1", "hint": {"entries": 0, "skipped": True, "truncated": True},
            "execution_enabled": False, "compatibility_verified": False}
    file = dict(root, hint={"runtime": "llama_cpp", "execute_bit": False})
    def set_location(value):
        page.evaluate("r => window.__fixture.locationReport = r", value)

    page.clock.install()
    set_location(root)
    folder.press("Enter")
    expect(folder).to_be_focused()
    expect(location).to_contain_text("GGUF entries at inspection · 0 · The inspection limit was reached.")
    assert page.evaluate("window.__fixture.locationArgs") == {"folder": True, "language": "en"}
    page.clock.fast_forward(30001)
    expect(location).to_contain_text("The result expired.")
    set_location(dict(root, hint=dict(root["hint"], entries=2048)))
    folder.press("Enter")
    expect(location).to_contain_text(" · 2,048 · ")
    calls = page.evaluate("window.__fixture.calls").count("inspect_selected_location")
    page.clock.fast_forward(15000)
    page.locator("#language").select_option("de")
    expect(location).to_contain_text(" · 2.048 · ")
    page.locator("#language").select_option("en")
    expect(location).to_contain_text(" · 2,048 · ")
    assert page.evaluate("window.__fixture.calls").count("inspect_selected_location") == calls
    page.clock.fast_forward(15001)
    expect(location).to_contain_text("The result expired.")
    set_location(file)
    runtime.press("Enter")
    expect(location).to_have_text("Filename match · llama.cpp · No execute bit was set.")
    set_location(dict(file, hint=dict(file["hint"], checksum_matched=True)))
    runtime.press("Enter")
    expect(location).to_contain_text("SHA-256 matches the value you entered. The source remains unverified.")
    capture(page, output, "selected-runtime-en")
    page.locator("#language").select_option("nl")
    expect(location).to_contain_text("Er was geen uitvoerbit ingesteld.")
    expect(location).to_contain_text("De bron blijft ongeverifieerd.")
    capture(page, output, "selected-runtime-nl")
    for reason, text in (("mismatch", "Controleer het runtimebestand"), ("too_large", "limiet van 1 GiB")):
        page.evaluate("reason => window.__fixture.locationError = reason", reason)
        runtime.press("Enter")
        expect(location).to_contain_text(text)
        expect(location).not_to_contain_text("De bron blijft ongeverifieerd.")
    page.evaluate("window.__fixture.locationError = 'timeout'")
    runtime.press("Enter")
    expect(location).to_contain_text("Het resultaat is verlopen.")
    page.evaluate("window.__fixture.locationError = null")
    for unsafe in (root, dict(file, path="private"), dict(file, execution_enabled=True), dict(file, compatibility_verified=True),
                   dict(file, hint={"runtime":"__proto__", "execute_bit":True}),
                   dict(file, hint=dict(file["hint"], checksum_matched="true")),
                   dict(file, hint=dict(file["hint"], checksum_matched=False)),
                   dict(file, hint=dict(file["hint"], checksum_matched=True, digest="unexpected")),
                   dict(file, hint=dict(file["hint"], path="private"))):
        set_location(unsafe)
        runtime.press("Enter")
        expect(location).to_have_text("Niet beschikbaar")
    assert page.evaluate("window.__fixture.locationArgs") == {"folder": False, "language": "nl"}
    for count in (-1, 2049, 0.5):
        set_location(dict(root, hint=dict(root["hint"], entries=count)))
        folder.press("Enter")
        expect(location).to_have_text("Niet beschikbaar")
    set_location(root)
    page.evaluate("window.__fixture.holdLocation = true")
    folder.press("Enter")
    expect(runtime).to_be_disabled()
    page.locator("#refresh").press("Enter")
    expect(page.locator("#refresh")).to_be_enabled()
    page.evaluate("window.__fixture.releaseLocation()")
    expect(runtime).to_be_enabled()
    expect(location).to_be_empty()
    assert set(page.evaluate("window.__fixture.calls")) == READ_ONLY | {"remembered_choice", "inspect_selected_gguf", "inspect_selected_location"}
    choose_service = page.locator("#inspect-service")
    default_scan = page.locator("#inspect-models")
    cards = page.locator("#model-service-list article")
    state = page.locator("#model-service-state")
    selected = {"schema": "essential-local-models-v1", "scope": "selected_loopback_metadata",
                "inference_enabled": False, "download_enabled": False, "shortlist_state": "preferences_missing",
                "services": [{"provider": "openai_compatible", "truncated": False, "state": "metadata_responded",
                              "models": [{"name": "fixture-local", "kind": "unknown"}]}]}
    page.evaluate("r => window.__fixture.serviceReport = r", selected)
    choose_service.press("Enter")
    expect(choose_service).to_be_focused()
    expect(cards).to_have_count(1)
    expect(cards.first).to_contain_text("fixture-local")
    assert page.evaluate("window.__fixture.serviceArgs") == {"language": "nl"}
    expect(state).to_contain_text("Waar de modellen draaien is onbekend.")
    capture(page, output, "selected-service-nl")
    page.locator("#language").select_option("en")
    expect(state).to_contain_text("Where models run is unknown.")
    capture(page, output, "selected-service-en")
    page.clock.fast_forward(30001)
    expect(cards).to_have_count(0)
    expect(state).to_contain_text("Service metadata expired.")
    expect(page.locator("#shortlist-state")).to_contain_text("expired model list")
    for reason, text in (("cancelled", "Service check cancelled."), ("endpoint", "Enter 127.0.0.1")):
        page.evaluate("reason => window.__fixture.serviceError = reason", reason)
        choose_service.press("Enter")
        expect(state).to_contain_text(text)
        expect(page.locator("#guide-ai-state")).to_contain_text("Local services have not been checked.")
        expect(page.locator("#shortlist-state")).to_contain_text("Check local services")
    page.evaluate("window.__fixture.serviceError = null")
    for unsafe in (dict(selected, scope="fixed_loopback_metadata"), dict(selected, services=[]),
                   dict(selected, services=selected["services"] + [dict(selected["services"][0], provider="ollama")]),
                   dict(selected, inference_enabled=True), dict(selected, download_enabled=True)):
        page.evaluate("r => window.__fixture.serviceReport = r", unsafe)
        choose_service.press("Enter")
        expect(state).to_have_text("Unavailable")
        expect(cards).to_have_count(0)
    page.evaluate("r => window.__fixture.modelResponse = r", selected)
    default_scan.press("Enter")
    expect(state).to_have_text("Unavailable")
    page.evaluate("r => Object.assign(window.__fixture, {holdService:true, serviceReport:r})", selected)
    choose_service.press("Enter")
    expect(default_scan).to_be_disabled()
    page.locator("#refresh").press("Enter")
    expect(page.locator("#refresh")).to_be_enabled()
    page.evaluate("window.__fixture.releaseService()")
    expect(default_scan).to_be_enabled()
    expect(cards).to_have_count(0)
    expect(state).to_have_text("Unknown")


def probe_cold_rates(page, url):
    """Use a fresh page without the default bridge. Only synthetic IPC runs."""
    page.add_init_script(FIXTURE + r"""
    window.__fixture.os = "linux";
    const original = window.__TAURI__.core.invoke;
    window.__TAURI__.core.invoke = async (command, args) => {
      if (command === "use_temporary_runtime_folder") {
        window.__fixture.calls.push(command);
        return {schema:"essential-runtime-folder-v1", choice:"temporary", state:"ready"};
      }
      if (command === "remembered_choice" && args.forget === false) {
        window.__fixture.calls.push(command);
        if (window.__fixture.speeds === "refused") throw "unavailable";
        return {schema:"essential-remembered-choice-v1", names:[], speeds:window.__fixture.speeds};
      }
      if (command === "trusted_runtimes") {
        window.__fixture.calls.push(command);
        return {schema:"essential-trusted-runtimes-v1", copies:[["a".repeat(64), "llama.cpp", "r1", "2024-02-29"]]};
      }
      if (command === "reference_time_limits") {
        window.__fixture.calls.push(command);
        return {schema:"essential-reference-time-limits-v1", presets:[{name:"standard", minutes:10}],
          manual_minutes:[1,1440], contexts:[4096,524288], recommended:"standard",
          inference_enabled:true, cold_cpu:true};
      }
      if (command === "reference_measurement_progress") {
        window.__fixture.calls.push(command);
        return {running:false, completed:1, planned:4};
      }
      if (command === "run_reference_measurement") {
        window.__fixture.calls.push(command);
        window.__fixture.sent = args;
        if (args.compare) {
          const now = performance.now.bind(performance);
          performance.now = () => now() + 180000;
          throw "reference_deadline";
        }
        if (window.__fixture.hold) await new Promise(resolve => window.__fixture.release = resolve);
        return {schema:"essential-cold-comparison-v2", baseline:{generation:[11,12], prefill:[101,102]},
          candidate:{generation:[13,14], prefill:[201,202]}};
      }
      return original(command, args);
    };
    """)
    page.goto(url)
    page.locator('[data-view="runtimes"]').click()
    context = page.locator("#reference-context")
    context.select_option("524288")
    button = page.locator("#cold-run")
    button.click()
    state = page.locator("#reference-state")
    expect(state).to_contain_text("Prompt processing 101 – 102 Generation 11 – 12")
    expect(state).to_contain_text("Prompt processing 201 – 202 Generation 13 – 14")
    sent = page.evaluate("window.__fixture.sent")
    assert sent["context"] == 524288 and sent["cold"] is True and sent["compare"] is False
    trusted = page.locator("#trust-others-list")
    prefix = "llama.cpp · r1 · aaaaaaaaaaaa · "
    expect(trusted.locator("span")).to_be_visible()
    expect(trusted.locator("span")).to_have_text(prefix + "29 Feb 2024")
    expect(trusted.locator("button")).to_have_accessible_description(prefix + "29 Feb 2024")
    page.locator("#language").select_option("nl")
    expect(trusted.locator("span")).to_have_text(prefix + "29 feb 2024")
    expect(trusted.locator("button")).to_have_accessible_description(prefix + "29 feb 2024")
    expect(state).to_contain_text("Promptverwerking 101 – 102 Generatie 11 – 12")
    expect(state).to_contain_text("Promptverwerking 201 – 202 Generatie 13 – 14")
    context.select_option("4096")
    expect(button).to_be_disabled()
    expect(state).to_be_empty()
    context.select_option("524288")
    expect(button).to_be_enabled()
    expect(state).to_be_empty()
    calls = page.evaluate("window.__fixture.calls")
    assert calls.count("run_reference_measurement") == 1
    expected = READ_ONLY | {"remembered_choice", "trusted_runtimes", "run_reference_measurement"}
    assert set(calls) == expected
    page.evaluate("""window.__fixture.gguf = {schema:"essential-selected-gguf-v1", version:3,
      file_bytes:1073741824, file_count:1, reference_minimum:8192, declares_minimum:true,
      context:524288, tensors:2, execution_enabled:false, compatibility_verified:false}""")
    for selector in ("#inspect-gguf", "#runtime-folder-temporary"):
        button.click()
        expect(state).to_contain_text("201 – 202")
        page.locator(selector).click()
        expect(state).to_be_empty()
    expect(page.locator("#gguf-details")).not_to_be_empty()
    expect(page.locator("#runtime-folder-temporary")).to_be_disabled()
    # A refresh can finish before the measurement response arrives.
    page.evaluate("window.__fixture.hold = true")
    button.click()
    page.wait_for_function("typeof window.__fixture.release === 'function'")
    page.locator("#refresh").click()
    expect(page.locator("#refresh")).to_be_enabled()
    page.evaluate("window.__fixture.release()")
    expect(button).to_be_enabled()
    expect(state).to_be_empty()
    calls = page.evaluate("window.__fixture.calls")
    assert calls.count("run_reference_measurement") == 4
    expected |= {"inspect_selected_gguf", "use_temporary_runtime_folder"}
    assert set(calls) - {"reference_measurement_progress"} == expected
    page.locator("#language").select_option("en")
    page.locator("#compare-run").click()
    expect(state).to_contain_text("Time to choose, as an estimate")
    context.select_option("4096")
    expect(state).to_be_empty()
    # The last single measurement returns after a refresh or restart, and leaves when
    # the saved choice cannot be read or no longer has it.
    page.evaluate("""window.__fixture.speeds = {context:8192, isolation_weaker:true, generation:[21,22], prefill:[301,302]}""")
    page.locator("#refresh").click()
    expect(state).to_contain_text("Last measurement Context size in tokens 8,192 CPU sets were not available")
    expect(state).to_contain_text("Prompt processing 301 – 302 Generation 21 – 22")
    page.evaluate("[window.__kept, window.__fixture.speeds] = [window.__fixture.speeds, 'refused']")
    page.locator("#refresh").click()
    expect(state).to_be_empty()
    page.evaluate("window.__fixture.speeds = window.__kept")
    page.locator("#refresh").click()
    expect(state).to_contain_text("Generation 21 – 22")
    page.evaluate("window.__fixture.speeds = null")
    page.locator("#refresh").click()
    expect(state).to_be_empty()
    # After a restart nothing was chosen yet, so the size of the last measurement comes back with it.
    page.goto(url)
    expect(page.locator("#refresh")).to_be_enabled()
    page.evaluate("window.__fixture.speeds = {context:524288, isolation_weaker:false, generation:[21,22], prefill:[301,302]}")
    page.locator("#refresh").click()
    expect(context).to_have_value("524288")


def probe_service_refresh(page, url):
    page.goto(url)
    expect(page.locator("#refresh")).to_be_enabled()
    page.locator("#language").select_option("en")
    open_panel(page, "Local AI", "#runtimes-title")
    check = page.locator("#inspect-models")
    cards = page.locator("#model-service-list article")
    check.press("Enter")
    expect(cards).to_have_count(3)
    page.locator("#refresh").press("Enter")
    expect(page.locator("#refresh")).to_be_enabled()
    expect(cards).to_have_count(0, timeout=1500)
    expect(page.locator("#model-service-state")).to_have_text("Unknown")
    assert page.evaluate("window.__fixture.calls.filter(c => c === 'inspect_local_models').length") == 1

    page.evaluate("window.__fixture.holdModelResponse = true")
    check.press("Enter")
    page.wait_for_function("typeof window.__fixture.releaseModel === 'function'")
    page.evaluate("window.__fixture.invalidStatus = true")
    page.locator("#refresh").press("Enter")
    expect(page.locator("#refresh")).to_be_enabled()
    expect(check).to_be_disabled()
    expect(cards).to_have_count(0)
    page.evaluate("window.__fixture.invalidStatus = false")
    page.locator("#refresh").press("Enter")
    expect(page.locator("#refresh")).to_be_enabled()
    expect(check).to_be_disabled()
    expect(page.locator("#model-service-state")).to_have_text("Checking the native application…")
    page.locator("#language").select_option("nl")
    expect(page.locator("#model-service-state")).to_have_text("Native applicatie controleren…")
    page.evaluate("window.__fixture.holdModelResponse = false; window.__fixture.releaseModel()")
    expect(check).to_be_enabled()
    expect(page.locator("#model-service-state")).to_have_text("Onbekend")
    page.locator("#language").select_option("en")
    expect(cards).to_have_count(0)
    assert page.evaluate("window.__fixture.calls.filter(c => c === 'inspect_local_models').length") == 2

    page.evaluate("window.__fixture.busy = true")
    check.press("Enter")
    expect(page.locator("#model-service-state")).to_contain_text("Another local task is active.")
    expect(cards).to_have_count(0)
    open_panel(page, "Local knowledge", "#knowledge-title")
    page.locator("#learn-local").press("Enter")
    expect(page.locator("#learning-state")).to_contain_text("Another local task is active.")
    expect(page.locator("#learn-local")).to_be_enabled()
    open_panel(page, "Local AI", "#runtimes-title")
    page.evaluate("window.__fixture.busy = false")

    model = {"name": "example", "kind": "unknown", "provider": "ollama"}
    report = {"provider": "ollama", "state": "metadata_responded", "models": [model], "truncated": False}
    for services in (
        [dict(report, models=None)], [report, report], [dict(report, optimization="verified")],
        [dict(report, models=[dict(model, max_context_tokens=2**32)])],
        [dict(report, models=[dict(model, provider="lm_studio")])],
        [dict(report, models=[dict(model, name="x"*257)])],
    ):
        page.evaluate("""services => window.__fixture.modelResponse = {
            schema:"essential-local-models-v1", scope:"fixed_loopback_metadata",
            inference_enabled:false, download_enabled:false, services
        }""", services)
        check.press("Enter")
        expect(check).to_be_enabled()
        expect(cards).to_have_count(0)
        expect(page.locator("#model-service-state")).to_have_text("Unavailable")
    page.evaluate("window.__fixture.modelResponse = null")
    check.press("Enter")
    expect(cards).to_have_count(3)


def probe_partial_refresh(page, url, output):
    page.goto(url)
    expect(page.locator("#bridge")).to_have_text("Device check finished.")
    open_panel(page, "Device", "#device-title")
    expect(page.locator("#cpu-model")).to_have_text("Fixture CPU")

    page.evaluate("""Object.assign(window.__fixture, {calls:[], knowledgeFails:true, os:"linux", truncated:true,
      programs:[{runtime:"ollama", binary_found:true, presence:"found"},
        {runtime:"jan", binary_found:false, presence:"unknown"},
        {runtime:"lm_studio", binary_found:false}],
      architecture:"x86_64", processor:{process_features:["SSE2","AVX2","FMA"],
        linux_groups:{packages:1, numa_nodes:2, unified_l3:null}},
      interfaces:{source:"linux_class_partial",
       pairs:{numa:[1,0,0],pci:[0,1,0],iommu:[0,0,1]},
       node_permissions:{kfd:"read_write", render:"denied", accel:"missing"}, rows:[
        {interface:"drm", driver:"amdgpu", module_version:null,
         sensor_inputs:[2,1,0],
         graphics_ip_versions:[[11,0,3]], max_link:[32000,16], reported_vram_bytes:null,
         snapshot:{used_vram_bytes:null, current_link:[2500,8]}},
        {interface:"accel", driver:"ivpu", module_version:null,
         reported_vram_bytes:null, snapshot:{used_vram_bytes:null}}]}})""")
    page.locator("#refresh").press("Enter")
    expect(page.locator("#bridge")).to_contain_text("Some native inspection results are unavailable.")
    expect(page.locator("#cpu-model")).to_have_text("Fixture CPU", timeout=2000)
    assert page.evaluate("window.__fixture.calls") == [
        "application_status", "local_knowledge_summary", "local_runtime_inventory",
        "hardware_inventory", "runtime_folder_status", "model_cache_inventory",
        "reference_time_limits", "remembered_choice",
    ]
    expect(page.locator("#runtime-list dt")).to_have_text(["Ollama"])
    expect(page.locator("#runtime-missing dd")).to_have_text(["Unknown", "Unknown"])
    cards = page.locator("#accelerator-list article")
    expect(page.locator("#cpu-features")).to_have_text("SSE2, AVX2, FMA")
    expect(page.locator("#cpu-packages")).to_have_text("1")
    expect(page.locator("#numa-nodes")).to_have_text("2")
    expect(page.locator("#cpu-l3")).to_have_text("Unknown")
    expect(page.locator("#node-kfd")).to_have_text("Read and write permissions reported")
    expect(page.locator("#node-render")).to_have_text("Permission denied")
    expect(page.locator("#node-accel")).to_have_text("Device node missing")
    expect(cards).to_have_count(2)
    expect(cards.first).to_contain_text("AMD graphics IP · 11.0.3")
    expect(cards.first).to_contain_text("Sensor input counts · Temperature 2 · Power 1 · Energy 0")
    expect(cards.last).not_to_contain_text("Sensor input counts")
    expect(page.locator("#pair-numa")).to_have_text("Same 1 · Different 0 · Unknown 0")
    expect(page.locator("#pair-pci")).to_have_text("Same 0 · Different 1 · Unknown 0")
    expect(page.locator("#pair-iommu")).to_have_text("Same 0 · Different 0 · Unknown 1")
    expect(cards.first).to_contain_text("PCIe maximum · 32 GT/s ×16 · PCIe at inspection · 2.5 GT/s ×8")
    expect(cards.last).not_to_contain_text("PCIe")
    capture(page, output, "device-partial-refresh-en")

    page.get_by_role("combobox", name="App language").select_option("nl")
    expect(page.locator("#bridge")).to_contain_text("Een deel van de native inspectie is niet beschikbaar.")
    expect(cards.first).to_contain_text("Grafische IP-versie van AMD · 11.0.3")
    expect(cards.first).to_contain_text("Aantal sensoringangen · Temperatuur 2 · Vermogen 1 · Energie 0")
    expect(page.locator("#pair-pci")).to_have_text("Gelijk 0 · Verschillend 1 · Onbekend 0")
    expect(cards.first).to_contain_text("PCIe bij controle · 2,5 GT/s ×8")
    expect(page.locator("#device")).to_contain_text("CPU-instructies")
    expect(page.locator("#node-render")).to_have_text("Toegang geweigerd")
    capture(page, output, "device-partial-refresh-nl")
    page.evaluate("""window.__fixture.knowledgeFails = false;
        window.__fixture.truncated = false;
        window.__fixture.programs = [{runtime:"jan", binary_found:false, presence:"unknown"},
            {runtime:"ollama", binary_found:false, presence:"not_observed"}];
        window.__fixture.processor = {process_features:["AVX2","AVX2","not-a-feature"],
            linux_groups:{packages:0, numa_nodes:2.5, unified_l3:32769}};
        window.__fixture.interfaces.rows[0].snapshot.current_link = [64000, 16]""")
    page.locator("#refresh").press("Enter")
    expect(page.locator("#bridge")).to_have_text("Apparaatcontrole afgerond.")
    expect(page.locator("#runtime-list dt")).to_have_count(0)
    expect(page.locator("#runtime-missing dd")).to_have_text(["Onbekend", "Niet gedetecteerd tijdens deze scan"])
    expect(cards).to_have_count(0)
    expect(page.locator("#accelerator-state")).to_have_text("Onbekend")
    expect(page.locator("#node-kfd")).to_have_text("Onbekend")
    expect(page.locator("#interface-pairs")).to_be_hidden()
    expect(page.locator("#pair-numa")).to_have_text("Onbekend")
    for selector in ("#cpu-features", "#cpu-packages", "#numa-nodes", "#cpu-l3"):
        expect(page.locator(selector)).to_have_text("Onbekend")
    expect(page.locator("#device")).not_to_contain_text("not-a-feature")
    page.evaluate("""Object.assign(window.__fixture, {architecture:"aarch64",
      processor:{process_features:["AVX2"], linux_groups:null}})""")
    page.locator("#refresh").press("Enter")
    expect(page.locator("#platform")).to_contain_text("aarch64")
    expect(page.locator("#cpu-features")).to_have_text("Onbekend")
    page.evaluate("window.__fixture.processor.process_features = ['NEON','SVE2']")
    page.locator("#refresh").press("Enter")
    expect(page.locator("#cpu-features")).to_have_text("NEON, SVE2")
    page.evaluate("window.__fixture.admission = 'admitted'")
    page.locator("#refresh").press("Enter")
    expect(page.locator("#bridge")).to_have_text("Apparaatcontrole afgerond.")
    expect(page.locator("#cpu-features")).to_have_text("Onbekend")

    page.evaluate("window.__fixture.calls = []; window.__fixture.invalidStatus = true")
    page.locator("#refresh").press("Enter")
    expect(page.locator("#bridge")).to_contain_text("Een deel van de native inspectie is niet beschikbaar.")
    expect(page.locator("#cpu-model")).to_have_text("Onbekend")
    assert page.evaluate("window.__fixture.calls") == ["application_status"]



def probe_offline_cache_status(page, url, output):
    page.goto(url)
    expect(page.locator("#refresh")).to_be_enabled()
    page.locator("#language").select_option("en")
    open_panel(page, "Local knowledge", "#knowledge-title")
    diagnostic = page.locator("#offline-test-cache-state")
    expect(diagnostic).to_have_text("Unknown", timeout=2000)

    def set_cache_state(value):
        page.evaluate("""value => {
            window.__fixture.offlineCollective = value;
            window.__fixture.calls = [];
        }""", value)
        refresh = page.locator("#refresh")
        refresh.press("Enter")
        expect(refresh).to_be_enabled()
        assert page.evaluate("window.__fixture.calls") == [
            "application_status", "local_knowledge_summary", "local_runtime_inventory",
            "hardware_inventory", "model_cache_inventory",
        ]

    page.evaluate("window.__fixture.knowledge = 'missing'")
    set_cache_state(None)
    expect(page.locator("#knowledge-state")).to_have_text(
        "No Autoference research database was found on this computer, so there is nothing to show here. This is normal if you have not used the research tools. If you have just added one, choose Check device.")
    expect(page.locator("#knowledge-body")).to_be_hidden()
    page.evaluate("window.__fixture.knowledge = null")
    set_cache_state({"state": "unconfigured"})
    expect(page.locator("#knowledge-body")).to_be_visible()
    expect(diagnostic).to_have_text("Not configured")
    set_cache_state({"state": "fixture_match"})
    expect(diagnostic).to_have_text("Matching synthetic test data")
    capture(page, output, "offline-test-cache-en")
    expect(page.locator("#gen-count")).to_have_text("—")

    page.locator("#language").select_option("nl")
    expect(diagnostic).to_have_text("Passende synthetische testgegevens")
    set_cache_state({"state": "local_fallback"})
    expect(diagnostic).to_have_text("Geen bruikbare testgegevens")
    capture(page, output, "offline-test-cache-fallback-nl")

    for unavailable in ({"state": "expired"}, {"state": ["fixture_match"]}, None):
        set_cache_state({"state": "fixture_match"})
        expect(diagnostic).to_have_text("Passende synthetische testgegevens")
        set_cache_state(unavailable)
        expect(diagnostic).to_have_text("Onbekend")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium", help="Path to a local Chromium executable")
    parser.add_argument("--output", type=pathlib.Path, required=True,
                        help="Directory for generated fixture screenshots")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    if not (ROOT / "essential/frontend/app.js").is_file():
        raise SystemExit("Build the TypeScript frontend before running this probe")
    handler = functools.partial(http.server.SimpleHTTPRequestHandler,
                                directory=str(ROOT / "essential/frontend"))
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        url = f"http://127.0.0.1:{server.server_port}/"
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(executable_path=args.chromium)
                try:
                    context = browser.new_context(viewport={"width": 1440, "height": 900})
                    # Only the ephemeral fixture origin is permitted.
                    context.route("**/*", lambda route: route.continue_()
                                  if route.request.url.startswith(url) else route.abort())
                    context.add_init_script(FIXTURE)
                    page = context.new_page()
                    probe(page, url, args.output)
                    page.close()
                    page = context.new_page()
                    # Separate tab/session for shortlist fixtures.
                    probe_shortlist(page, url, args.output)
                    page.close()
                    page = context.new_page()
                    probe_chat(page, url, args.output)
                    page.close()
                    for check in (probe_gguf, probe_selected_learning, probe_service_refresh,
                                  probe_partial_refresh, probe_offline_cache_status):
                        page = context.new_page()
                        try:
                            if check is probe_service_refresh:
                                check(page, url)
                            else:
                                check(page, url, args.output)
                        finally:
                            page.close()
                    context.close()
                    page = browser.new_page(locale="en-GB")
                    try:
                        page.route("**/*", lambda route: route.continue_()
                                   if route.request.url.startswith(url) else route.abort())
                        probe_cold_rates(page, url)
                    finally:
                        page.close()
                finally:
                    browser.close()
        finally:
            server.shutdown()
            thread.join()
    print("Fixture onboarding interaction, semantic role/focus, persistence and responsive checks passed.")
    print("Screenshots are fixture output; inspect them visually. No native or physical evidence.")


if __name__ == "__main__":
    main()
