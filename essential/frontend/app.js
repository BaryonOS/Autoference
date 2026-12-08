// Static dependency-free development shell; no browser network requests.
const messages = {
  en: {
    subtitle: "Local AI for everyone. Learn collectively. Optimize individually.",
    "status-title": "Application status", "language-label": "Language",
    stage: "Development foundation — not a local inference application yet.",
    "platform-label": "Process platform", "threads-label": "Available parallelism",
    "discovery-label": "Hardware discovery", "models-label": "Existing local AI",
    "knowledge-label": "Local knowledge", "privacy-label": "Research participation",
    note: "No models are downloaded, no inference is started and no research data is transmitted.",
    refresh: "Refresh status", pending: "Checking native application boundary…",
    connected: "Native status received. No execution authorization.",
    unavailable: "Native status is unavailable. No discovery conclusion can be drawn.",
    not_inspected: "Not inspected", unavailable_value: "Not connected",
    private: "Development build — external contribution disabled", unknown: "Unknown",
  },
  nl: {
    subtitle: "Lokale AI voor iedereen. Samen leren. Individueel optimaliseren.",
    "status-title": "Applicatiestatus", "language-label": "Taal",
    stage: "Ontwikkelfundament — nog geen werkende lokale AI-applicatie.",
    "platform-label": "Procesplatform", "threads-label": "Beschikbare paralleliteit",
    "discovery-label": "Hardwaredetectie", "models-label": "Bestaande lokale AI",
    "knowledge-label": "Lokale kennis", "privacy-label": "Onderzoeksdeelname",
    note: "Er worden geen modellen gedownload, geen inferentie gestart en geen onderzoeksgegevens verzonden.",
    refresh: "Status vernieuwen", pending: "Native applicatie-interface controleren…",
    connected: "Native status ontvangen. Geen uitvoeringstoestemming.",
    unavailable: "Native status niet beschikbaar. Geen conclusie over detectie mogelijk.",
    not_inspected: "Niet onderzocht", unavailable_value: "Niet verbonden",
    private: "Ontwikkelversie — externe bijdrage uitgeschakeld", unknown: "Onbekend",
  },
};
const el = (id) => document.getElementById(id);
let language = "en";
let state = null;
let connection = "pending";
function paint() {
  const t = messages[language];
  document.documentElement.lang = language;
  for (const id of ["subtitle", "status-title", "language-label", "stage", "platform-label", "threads-label", "discovery-label", "models-label", "knowledge-label", "privacy-label", "note", "refresh"]) {
    el(id).textContent = t[id];
  }
  el("bridge").textContent = t[connection];
  el("platform").textContent = state ? state.os + " / " + state.architecture : t.unknown;
  el("threads").textContent = state?.available_parallelism ?? t.unknown;
  el("discovery").textContent = state?.hardware_discovery === "not_inspected" ? t.not_inspected : t.unknown;
  el("models").textContent = state?.local_ai_discovery === "not_inspected" ? t.not_inspected : t.unknown;
  el("knowledge").textContent = state?.knowledge === "unavailable" ? t.unavailable_value : t.unknown;
  el("privacy").textContent = state?.development_mode === true && state?.research_transmission_enabled === false ? t.private : t.unknown;
}
async function refresh() {
  el("refresh").disabled = true;
  connection = "pending";
  state = null;
  paint();
  try {
    const status = await window.__TAURI__.core.invoke("application_status");
    if (status.schema !== "essential-status-v1" || status.inference_enabled !== false ||
        status.research_transmission_enabled !== false || status.development_mode !== true) {
      throw new Error("Unrecognized or unexpected native status");
    }
    state = status;
    connection = "connected";
  } catch {
    connection = "unavailable";
  } finally {
    el("refresh").disabled = false;
    paint();
  }
}
el("language").addEventListener("change", (event) => {
  language = event.target.value === "nl" ? "nl" : "en";
  paint();
});
el("refresh").addEventListener("click", refresh);
refresh();
