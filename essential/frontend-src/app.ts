// Presentation only. All inspection and storage operations are native commands.
type Language = "en" | "nl";
type View = "overview" | "knowledge" | "runtimes" | "settings";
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
    runtime_intro: "Check known executables without starting them.",
    knowledge_scope: "Only the existing default desktop profile index is inspected. No database is created or changed by the application.",
    generation: "Generation", prefill: "Prompt processing", combined: "Combined objective",
    qualification: "Stored incumbents are not verified for this environment. Native scientific qualification, guarded activation and rollback are not available yet.",
    runtime_scope: "Desktop PATH hints only. This does not inspect installed models or contact running services.",
    runtime_caution: "A found executable does not prove installation health, compatibility, manageability or optimization support. Nothing is executed or modified.",
    language: "Language", session_language: "Language applies to the current session.",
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
    runtime_intro: "Controleer bekende uitvoerbare bestanden zonder ze te starten.",
    knowledge_scope: "Alleen de bestaande standaardprofielindex op desktop wordt bekeken. De applicatie maakt of wijzigt geen database.",
    generation: "Generatie", prefill: "Promptverwerking", combined: "Gecombineerd doel",
    qualification: "Opgeslagen voorkeursprofielen zijn niet voor deze omgeving geverifieerd. Native wetenschappelijke kwalificatie, beveiligde activatie en rollback zijn nog niet beschikbaar.",
    runtime_scope: "Alleen aanwijzingen uit desktop-PATH. Geïnstalleerde modellen worden niet geïnspecteerd; draaiende diensten worden niet benaderd.",
    runtime_caution: "Een gevonden uitvoerbaar bestand bewijst geen werkende installatie, compatibiliteit, beheerbaarheid of optimalisatieondersteuning. Er wordt niets gestart of gewijzigd.",
    language: "Taal", session_language: "De taal geldt voor de huidige sessie.",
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
  compatibility_verified: false;
  activation_enabled: false;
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
}
declare global {
  interface Window { __TAURI__?: { core: { invoke<T>(command: string): Promise<T> } } }
}
const element = (id: string): HTMLElement => {
  const node = document.getElementById(id);
  if (!node) throw new Error("Missing presentation element");
  return node;
};
let language: Language = "en";
let connection = "pending";
let status: Status | null = null;
let knowledge: Knowledge | null = null;
let inventory: RuntimeInventory | null = null;
let view: View = "overview";
const views: View[] = ["overview", "knowledge", "runtimes", "settings"];
const t = (key: string) => messages[language][key] ?? messages[language].unknown;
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
  status = null; knowledge = null; inventory = null;
  paint();
  try {
    const bridge = window.__TAURI__?.core;
    if (!bridge) throw new Error("Native bridge unavailable");
    const s = await bridge.invoke<Status>("application_status");
    if (s.schema !== "essential-status-v1" || s.inference_enabled !== false ||
        s.research_transmission_enabled !== false || s.development_mode !== true) throw new Error("Unexpected native status");
    status = s;
    const k = await bridge.invoke<Knowledge>("local_knowledge_summary");
    if (k.schema !== "essential-local-knowledge-inventory-v1" ||
        k.compatibility_verified !== false || k.activation_enabled !== false) throw new Error("Unexpected knowledge response");
    knowledge = k;
    const r = await bridge.invoke<RuntimeInventory>("local_runtime_inventory");
    if (r.schema !== "essential-runtime-inventory-v1" || !Array.isArray(r.hints)) throw new Error("Unexpected inventory response");
    inventory = r;
    connection = "connected";
  } catch {
    connection = "failed";
  } finally {
    button.disabled = false;
    paint();
  }
}
element("language").addEventListener("change", event => {
  language = (event.target as HTMLSelectElement).value === "nl" ? "nl" : "en";
  paint();
});
document.querySelectorAll<HTMLButtonElement>("[data-view]").forEach(button => {
  button.addEventListener("click", () => {
    const next = button.dataset.view as View;
    if (!views.includes(next)) return;
    view = next;
    paint();
    element(view + "-title").focus();
  });
});
element("refresh").addEventListener("click", () => { void refresh(); });
void refresh();
export {};
