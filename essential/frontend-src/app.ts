import { ReferenceCancel, measurementStep, missingInputControl, parseRunId, recoveryState } from "./reference-cancel.js";
import { acceleratorReport, inventoryCount } from "./accelerator-presentation.js";
import { LocalChatPresentation } from "./chat-presentation.js";
import { languageNames, messages, offeredLanguages, type Language } from "./messages.js";
import { allowedADay, deletedParts, deletionParts, deliberate, draftOf, endKey, joinNotes, kindKey, lastView, leftToday, levelOf, limitNames, limitsOf, nextDay, outcomeKey, recordDay, researchLocales, outcomes, parseRecords,
  parseResearchState, questionKey, refusalKey, sharingView, topLine, whyKey, workView,
  type Action, type Attempt, type AttemptId, type Deletion, type Draft, type ResearchState, type Tests, unavailableKey } from "./research-presentation.js";
import {changedChoice, chosenKeys, chosenNotes, completedComparison, fittingContext, formatMinutes, formatRemaining, matchingOptions, measuredRates, measurementContext, readSelection, minimumSaving, optionParts, parseChosen, parseRates, parseSpeeds, type Speeds, parseTrusted, reloadedChoice, remainingSeconds, retryMinutes} from "./settings-presentation.js";
import type {Chosen, Rates, TrustedCopy} from "./settings-presentation.js";
import { computeFiles, computeInspection, rocmToolNames, wasFound } from "./rocm-presentation.js";
// Presentation only. All inspection and storage operations are native commands.
type View = "now" | "device" | "needs" | "knowledge" | "runtimes" | "participation" | "settings";
interface Status {
  schema: "essential-status-v1";
  os: string;
  architecture: string;
  available_parallelism: number | null;
  development_mode: true;
  research_transmission_enabled: false;
  inference_enabled: boolean;
  /** The folders of the app when a newer version saved data there; else empty. */
  newer_data: string[];
  licences: string[];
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
  hints: {runtime: RuntimeId; binary_found: boolean; presence?: string}[];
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
const isLanguage = (value: string | null): value is Language =>
  value !== null && Object.prototype.hasOwnProperty.call(messages, value);
let language: Language = "en";
let languageState = "language_local";
try {
  const saved = window.localStorage.getItem(languageKey);
  if (isLanguage(saved)) {
    language = saved;
    languageState = "language_saved";
  }
} catch { languageState = "language_session_only"; }
const languageMenu = element("language") as HTMLSelectElement;
// A language that is not offered is listed only when it was the saved choice at start.
const listedLanguages = (Object.keys(messages) as Language[]).filter(tag => offeredLanguages.includes(tag) || tag === language)
  .sort((a, b) => languageNames[a].localeCompare(languageNames[b], "en"));
const englishNames = new Intl.DisplayNames(["en"], {type: "language"});
function paintLanguageMenu(): void {
  languageMenu.replaceChildren(...listedLanguages.map(tag => {
    const name = languageNames[tag];
    // Not every reader knows the script of a language they do not use.
    const option = new Option(tag === language || /\p{Script=Latin}/u.test(name) ? name : `${name} (${englishNames.of(tag)})`, tag);
    option.lang = tag;
    return option;
  }));
  languageMenu.value = language;
}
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
  cold_cpu?: boolean;
  schema: "essential-reference-time-limits-v1"; presets: {name: string; minutes: number}[];
  manual_minutes: [number, number]; contexts: number[]; recommended: string; recommendation_calibrated: boolean; inference_enabled: boolean;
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
let view: View = "now";
const views: View[] = ["now", "device", "needs", "runtimes", "knowledge", "participation", "settings"];
const t = (key: string): string => messages[language][key] ?? messages.en[key] ?? messages[language].unknown ?? messages.en.unknown;
function show(node: HTMLElement, key: string): void {
  node.textContent = t(key);
  // Screen readers need the real language of a message that fell back to English.
  const own = messages[language][key] !== undefined || (messages.en[key] === undefined && messages[language].unknown !== undefined);
  if (own) node.removeAttribute("lang"); else node.lang = "en";
}
// Several texts in one node; each message that fell back to English carries its own language mark.
type Part = string | {key: string; heading?: boolean};
function showParts(node: HTMLElement, parts: Part[], separator = " "): void {
  const next = node.cloneNode(false) as HTMLElement;
  parts.forEach((part, index) => {
    const span = document.createElement("span");
    if (typeof part === "string") span.textContent = part; else show(span, part.key);
    if (typeof part !== "string" && part.heading) span.className = "part-heading";
    next.append(...(index ? [separator] : []), span);
  });
  // An unchanged status must not be announced again.
  if (!node.isEqualNode(next)) node.replaceChildren(...next.childNodes);
}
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
      scope:scope.value,matchGguf,language});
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
function paintProcessor(value: unknown, format: Intl.NumberFormat): void {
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
  const count = (n: unknown, limit: number) => inventoryCount(n, format, 1, limit) ?? t("unknown");
  element("cpu-packages").textContent = count(groups?.packages, 1024);
  element("numa-nodes").textContent = count(groups?.numa_nodes, 1024);
  element("cpu-l3").textContent = count(groups?.unified_l3, 1024 * 16);
}
function paintHardware(format: Intl.NumberFormat): void {
  const cap = hardware?.capabilities, res = hardware?.resources;
  element("hardware-state").textContent = t(hardware?.source ?? "unknown");
  element("cpu-model").textContent = cap?.cpu_models?.join(" / ") || t("unknown");
  paintProcessor(hardware?.source === "desktop_native_partial" && res?.admission === "unknown"
    ? hardware.processor : null, format);
  element("physical-cores").textContent = inventoryCount(cap?.physical_cores, format, 1) ?? t("unknown");
  element("logical-cpus").textContent = inventoryCount(cap?.logical_cpus, format, 1) ?? t("unknown");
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
      [t("pair_same") + " " + format.format(counts[0]), t("pair_different") + " " + format.format(counts[1]),
        t("unknown") + " " + format.format(counts[2])].join(" · ") : t("unknown");
  }
  element("accelerator-state").textContent = t(!interfaces ? "unknown" : interfaces.length ? "partial" : "accelerator_empty");
  const devices = element("accelerator-list");
  devices.replaceChildren();
  const link = (pair: [number,number] | null) => pair ?
    format.format(pair[0] / 1000) + " GT/s ×" + format.format(pair[1]) : t("unknown");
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
      inputs.textContent = [t("sensor_inputs"), t("sensor_temp") + " " + format.format(temperature),
        t("sensor_power") + " " + format.format(power), t("sensor_energy") + " " + format.format(energy)].join(" · ");
      item.append(inputs);
    }
    devices.append(item);
  }
}
function appendDetail(list: HTMLElement, label: string, value: string, ...lines: string[]): HTMLElement {
  const term = document.createElement("dt"); term.textContent = label;
  const detail = document.createElement("dd"); detail.textContent = value;
  for (const line of lines) detail.append(document.createElement("br"), line);
  list.append(term, detail);
  return term;
}
type FoundRow = [label: string, value: string, found: boolean];
// What was found stays in view; the rest goes to the one closed list.
function paintRows(name: string, rows: FoundRow[]): void {
  const found = element(name + "-list"), missing = element(name + "-missing");
  for (const list of [found, missing]) list.replaceChildren();
  for (const [label, value, seen] of rows) {
    appendDetail(seen ? found : missing, label, value);
  }
  for (const list of [found, missing]) list.hidden = !list.childElementCount;
}
function paintFound(): void {
  const names = ["runtime", "rocm", "cache"];
  for (const name of ["rocm", "cache"]) element(name + "-found").hidden = element(name + "-list").hidden;
  for (const name of ["rocm", "cache"]) (element(name + "-missing").previousElementSibling as HTMLElement).hidden = element(name + "-missing").hidden;
  const scanned = inventory?.scope === "desktop_path_only" && !!caches?.hints.length;
  element("nothing-found").hidden = !scanned || names.some(name => !element(name + "-list").hidden)
    || !!localModels?.services.some(service => service.state === "metadata_responded");
  const rest = names.reduce((sum, name) => sum + element(name + "-missing").querySelectorAll("dt").length, 0);
  element("not-found").hidden = connection === "pending" || !rest;
  showParts(element("not-found-summary"), [{key: "not_found_rest"}, new Intl.NumberFormat(language).format(rest)]);
}
function paintCaches(): void {
  element("cache-state").textContent = t(caches?.scope ?? "unknown");
  paintRows("cache", (caches?.hints ?? []).filter(h => Object.prototype.hasOwnProperty.call(cacheNames, h.provider)).map(h =>
    [cacheNames[h.provider], t(h.state === "not_found" ? "cache_not_found" : h.state) +
      (h.state === "directory_hint" ? " · " + h.entries + " " + t("cache_entries") : "") +
      (h.truncated ? " · " + t("cache_truncated") : ""), wasFound(h.state)]));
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
// Null when the trust decisions could not be read.
let trustedCopies: TrustedCopy[] | null = [];
let trustedTurn = 0;
let paintedTrusted = "";
// A forgotten copy can still be revoked, but is no longer selected.
let runtimeSelected = false;
let trustBusy = false;
const hex64 = (value: unknown): value is string => typeof value === "string" && /^[0-9a-f]{64}$/.test(value);
// The folder's path never reaches the WebView: only which choice applies and whether it passes.
// Where this application can choose, trust and measure. Only Linux also has the choices of folders and files beside it.
const measures = (): boolean => status?.os === "linux" || status?.os === "windows";
let runtimeFolder: {choice: string; state: string; advice?: string} | null = null;
const runtimeFolderChoices: Record<string, string> = {
  default: "runtime_folder_default", chosen: "runtime_folder_chosen", temporary: "runtime_folder_temporary_used",
};
function readRuntimeFolder(value: unknown): {choice: string; state: string; advice?: string} {
  if (!objectRecord(value) || value.schema !== "essential-runtime-folder-v1" || typeof value.choice !== "string" ||
      !(value.choice in runtimeFolderChoices) || typeof value.state !== "string") throw "unavailable";
  return {choice: value.choice, state: value.state, advice: typeof value.advice === "string" ? value.advice : undefined};
}
function paintRuntimeFolder(): void {
  const busy = trustBusy || referenceBusy || status?.os !== "linux";
  (element("runtime-folder-choose") as HTMLButtonElement).disabled = busy;
  (element("runtime-folder-temporary") as HTMLButtonElement).disabled = busy || runtimeFolder?.choice === "temporary";
  // An empty choice marks a failed status read, not a folder that was refused.
  showParts(element("runtime-folder-state"), (!runtimeFolder ? [] : runtimeFolder.choice === "" ? ["runtime_folder_unavailable"] :
    runtimeFolder.state === "ready" ? [runtimeFolderChoices[runtimeFolder.choice]] :
    ["runtime_folder_refused", runtimeFolder.state in messages.en ? runtimeFolder.state : "unavailable",
      ...(runtimeFolder.advice ? [`runtime_folder_advice_${runtimeFolder.advice}`] : [])]).map(key => ({key})));
}
async function changeRuntimeFolder(command: "choose_runtime_folder" | "use_temporary_runtime_folder"): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || status?.os !== "linux" || trustBusy) return;
  trustBusy = true;
  paintTrust("pending");
  try {
    runtimeFolder = readRuntimeFolder(await bridge.invoke<unknown>(command, command === "choose_runtime_folder" ? {language} : {}));
    trustedCopy = null;
    trustedCopies = [];  // They belong to the folder before.
    runtimeSelected = false;
    chosen = null;
    dropRemembered();
    paintReference();
    await readRemembered(false);  // The new folder has a choice of its own.
    paintTrust("");
  } catch (reason) {
    paintTrust(reason === "cancelled" ? "runtime_folder_cancelled" : typeof reason === "string" && reason in messages.en ? reason : "unavailable");
  } finally {
    trustBusy = false;
    paintTrust();
  }
}
let trustState = "";
function paintTrust(state = trustState): void {
  trustState = state;
  paintChoiceAvailability();
  paintRuntimeFolder();
  (element("trust-runtime") as HTMLButtonElement).disabled = trustBusy || referenceBusy || !measures();
  element("trust-revoke").hidden = trustedCopy === null;
  element("trust-others").inert = trustBusy;  // A folder may be changing.
  showParts(element("trust-state"), state ? [{key: state}] : []);
  paintTrusted();
}
function paintTrusted(): void {
  const others = trustedCopies?.filter(copy => copy.identity !== trustedCopy) ?? [];
  // A measurement repaints every second; a button that is replaced loses its focus.
  const painted = JSON.stringify([language, trustedCopies === null, others]);
  if (painted === paintedTrusted) return;
  paintedTrusted = painted;
  element("trust-others").hidden = trustedCopies !== null && others.length === 0;
  element("trust-others-state").textContent = trustedCopies === null ? t("unavailable") : "";
  element("trust-others-list").replaceChildren(...others.map(copy => {
    const item = document.createElement("li"), text = document.createElement("span"), button = document.createElement("button");
    // The start of the digest that the question about trust showed in full.
    text.id = "trusted-" + copy.identity;
    text.textContent = [copy.backend, copy.revision, copy.identity.slice(0, 12),
      new Intl.DateTimeFormat(language, {dateStyle: "medium", timeZone: "UTC"}).format(new Date(copy.day))].join(" · ") + " ";
    button.type = "button";
    button.textContent = t("trust_revoke");
    button.setAttribute("aria-describedby", text.id);
    button.addEventListener("click", () => { void revokeTrust(copy.identity); });
    item.append(text, button);
    return item;
  }));
}
async function prepareTrust(): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || !measures() || trustBusy) return;
  trustBusy = true;
  paintTrust("pending");
  try {
    const offer = await bridge.invoke<unknown>("prepare_runtime_trust", {language});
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
    await recallSettings("trust-runtime");
    paintTrust("trust_granted");
  } catch (reason) {
    paintTrust(reason === "cancelled" ? "trust_declined" : reason === "trust_unknown" ? "trust_unknown" :
      reason === "trust_revoked" ? "trust_revoked_before" : "unavailable");
  }
  element("trust-runtime").focus();
}
// Also a copy that was forgotten or replaced earlier can start again until its trust is revoked.
async function readTrusted(): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || !measures()) return;
  const turn = ++trustedTurn;
  let copies: TrustedCopy[] | null;
  try {
    copies = parseTrusted(await bridge.invoke<unknown>("trusted_runtimes"));
  } catch (reason) {
    // Any other reason is about the folder, which has its own message.
    copies = reason === "unavailable" || reason instanceof Error ? null : [];
  }
  if (turn !== trustedTurn) return;  // A newer read, perhaps of another folder, is on its way.
  trustedCopies = copies;
  paintTrusted();
}
async function revokeTrust(identity: string | null): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || identity === null) return;
  try {
    await bridge.invoke<unknown>("revoke_runtime_trust", {identity});
    if (identity === trustedCopy) {
      trustedCopy = null;
      runtimeSelected = false;
      chosen = null;
      dropRemembered();
      paintReference();
      await readRemembered(false);
    }
    await readTrusted();
    paintTrust("trust_revoked");
  } catch {
    paintTrust("unavailable");
  }
  // During a measurement the button is disabled and cannot take the focus.
  element(referenceBusy ? "trust-state" : "trust-runtime").focus();
}

// One supervised CPU measurement. The model and the trusted copy are held
// natively; the WebView only starts, polls and cancels.
let referenceBusy = false;
let referenceCancel: ReferenceCancel | undefined;
function referenceReason(reason: unknown): string {
  if (typeof reason !== "string") return "reference_failed";
  if (reason === "reference_busy" && research?.session.state === "running") return refusalKey("session_running");
  if (reason === "reference_launch_failed") return "reference_runtime_not_ready";
  if (reason.startsWith("reference_") && reason in messages.en) return reason;
  if (reason.startsWith("runtime-") && reason in messages.en) return reason;
  return reason.startsWith("reference_scope_") ? "reference_scope_unavailable" : "reference_failed";
}
const referenceLimitNames: Record<string, string> = {
  quick: "reference_limit_quick", standard: "reference_limit_standard", extended: "reference_limit_extended",
};
let referenceLimitsShown = "";
// What the person chose; a model that declares less lowers only what is shown.
let wantedContext: number | null = null;
function paintReferenceLimits(): void {
  const select = element("reference-limit") as HTMLSelectElement;
  const context = element("reference-context") as HTMLSelectElement;
  // Rebuild the options only when the language or the offered limits change, not on every progress poll.
  const shown = `${language}:${JSON.stringify(referenceLimits)}`;
  if (shown !== referenceLimitsShown) {
    referenceLimitsShown = shown;
    const chosen = select.value || referenceLimits?.recommended || "standard";
    const option = (value: string, label: string) => { const item = document.createElement("option"); item.value = value; item.textContent = label; return item; };
    select.replaceChildren(...(referenceLimits?.presets ?? []).map(preset => option(preset.name,
      `${t(referenceLimitNames[preset.name])}: ${t("reference_up_to")} ${formatMinutes(preset.minutes, language)}`)),
      option("manual", t("reference_limit_manual")));
    select.value = chosen;
    context.replaceChildren(...(referenceLimits?.contexts ?? []).map(tokens =>
      option(String(tokens), new Intl.NumberFormat(language).format(tokens))));
  }
  // A checked model offers only the sizes it declares.
  const declared = ggufDetails.find(([key]) => key === "gguf_context")?.[1];
  const longest = typeof declared === "number" ? declared : null;
  for (const item of context.options) item.disabled = longest !== null && Number(item.value) > longest;
  context.value = String(fittingContext(referenceLimits?.contexts ?? [],
    wantedContext ?? lastContext ?? 8192, longest));
  context.disabled = referenceBusy;
  const minutes = element("reference-minutes") as HTMLInputElement;
  element("reference-recommended").textContent = referenceLimits
    ? `${t(referenceLimitNames[referenceLimits.recommended])}: ${t("reference_recommended")}.` : "";
  if (referenceLimits) [minutes.min, minutes.max] = referenceLimits.manual_minutes.map(String);
  element("reference-minutes-field").hidden = select.value !== "manual";
  select.disabled = referenceBusy;
  minutes.disabled = referenceBusy;
}
const coldContext = 524288;
function offersCold(): boolean {
  return status?.os === "linux" && referenceLimits?.cold_cpu === true && referenceLimits.contexts.includes(coldContext);
}
const measuredSetting = (key: string, rates: Rates): ReferencePart[] => [
  {key, heading: true}, {key: "prefill"}, {range: rates.prefill},
  {key: "generation"}, {range: rates.generation},
];
const keptSpeeds = ({context, weaker, rates}: Speeds): ReferencePart[] => [
  {key: "reference_last", heading: true}, {key: "reference_context"}, {tokens: context},
  ...(weaker ? [{key: "reference_weaker"}] : []), ...measuredSetting("cold_baseline", rates),
];
// Cold runs retain local history, including incomplete trials.
const noHistoryMessages = new Set([
  "reference_deadline", "reference_too_slow", "reference_run_too_long", "reference_computer_busy",
  "reference_too_warm", "reference_two_minutes", "reference_total_used", "reference_not_on_mains",
  "reference_sensor_missing", "reference_runtime_not_ready", "reference_failed",
]);
// Keep values until rendering so a language change also updates the current result.
type ReferencePart = {key: string; heading?: boolean} | {range: [number, number]} | {done: number; planned: number} | {seconds: number} | {minutes: number} | {tokens: number};
let referenceParts: ReferencePart[] = [];
// Shown when nothing newer is reported, so a restart does not lose the measured speeds.
let lastMeasurement: ReferencePart[] = [];
let lastContext: number | null = null;  // After a restart the model's own limit is not known yet.
// Clear only displayed results. Preserve active progress, safety notices and local history.
function clearReferenceResult(): void {
  if (referenceParts.some(part => "key" in part &&
      (part.key === "reference_done" || part.key === "reference_time_needed"))) {
    referenceParts = [];
  }
}
function clearRetryEstimate(): void {
  if (referenceParts.some(part => "minutes" in part)) {
    referenceParts = referenceParts.filter(part => !("minutes" in part) &&
      !("key" in part && part.key === "reference_time_needed"));
    paintReference();
  }
}
function retryEstimate(): number | null {
  const estimate = referenceParts.find(part => "minutes" in part);
  if (!estimate || !referenceLimits?.inference_enabled) return null;
  const [min, max] = referenceLimits.manual_minutes;
  return estimate.minutes >= min && estimate.minutes <= max ? estimate.minutes : null;
}
function offeredContext(): number | null {
  const selected = Number((element("reference-context") as HTMLSelectElement).value);
  return referenceLimits?.inference_enabled ? measurementContext(chosen, referenceLimits.contexts, selected) : null;
}
function paintReference(parts?: ReferencePart[]): void {
  paintReferenceLimits();
  const enabled = referenceLimits?.inference_enabled === true;
  const size = Number((element("reference-context") as HTMLSelectElement).value);
  const disabled = referenceBusy || settingsBusy() || !measures() || !enabled || !referenceLimits?.contexts.includes(size);
  for (const id of ["reference-run", "compare-run"]) (element(id) as HTMLButtonElement).disabled = disabled;
  const coldButton = element("cold-run") as HTMLButtonElement;
  coldButton.hidden = element("cold-note").hidden = !offersCold();
  const coldContextChosen = !coldButton.hidden && size === coldContext;
  coldButton.disabled = disabled || !coldContextChosen;
  element("reference-limit-note").hidden = coldContextChosen;
  element("reference-limit").setAttribute("aria-describedby", coldContextChosen
    ? "reference-recommended" : "reference-recommended reference-limit-note");
  element("cold-context").textContent = new Intl.NumberFormat(language).format(coldContext);
  if (parts) referenceParts = parts;
  const recovered = referenceParts.some(part => "key" in part && part.key === "reference_ended");
  if (!parts && !referenceBusy && !enabled && connection !== "pending" && !recovered && !retryRecovery) {
    referenceParts = [{key: referenceLimits ? "reference_inference_disabled" : "reference_limits_unavailable"}];
  }
  element("reference-use-estimate").hidden = retryEstimate() === null;
  element("reference-cancel").hidden = !referenceBusy || !referenceCancel;
  element("reference-feedback").hidden = !measures() && !referenceBusy && !retryRecovery && !recovered;
  element("reference-check").hidden = !retryRecovery;
  element("reference-cancel").setAttribute("aria-disabled", String(!referenceCancel || referenceCancel.requested));
  const bar = element("reference-progress") as HTMLProgressElement;
  bar.hidden = !referenceBusy;
  const progress = referenceParts.find(part => "done" in part);
  if (progress || !referenceBusy) {
    bar.max = progress?.planned ?? 1;
    bar.value = progress?.done ?? 0;
  }
  showParts(element("reference-state"), (referenceParts.length ? referenceParts : lastMeasurement).map(part => {
    if ("key" in part) return part;
    if ("range" in part) {
      const rate = new Intl.NumberFormat(researchLocales(language), {maximumSignificantDigits: 5});
      return part.range.map(value => rate.format(value)).join(" – ");
    }
    if ("minutes" in part) return formatMinutes(part.minutes, language);
    if ("seconds" in part) return formatRemaining(part.seconds, language);
    const count = new Intl.NumberFormat(researchLocales(language));
    if ("tokens" in part) return count.format(part.tokens);
    return `${count.format(part.done)} / ${count.format(part.planned)}`;
  }));
  element("remembered").hidden = !rememberedIncomplete && rememberedNames.length === 0;
  element("remembered-incomplete").hidden = !rememberedIncomplete;
  element("remembered-label").hidden = element("remembered-names").hidden = rememberedNames.length === 0;
  element("remembered-forget").setAttribute("aria-describedby",
    (rememberedIncomplete ? "remembered-incomplete " : "") + "remembered-names remembered-forget-note remembered-error");
  element("remembered-names").replaceChildren(...rememberedNames.map(name => {
    const item = document.createElement("li");
    item.dir = "auto";
    item.textContent = name ?? t("unknown");
    return item;
  }));
  element("remembered-error").textContent = forgetError ? t(forgetError) : "";
  // Another model or copy during a run would leave its result with the wrong one.
  paintGguf();
  paintTrust();
  paintChosen();
}
let chosen: Chosen | null = null;
let chosenFailure: string | null = null;
let changingSetting = false;
let readingChoice: Promise<void> | null = null;
function settingsBusy(): boolean { return changingSetting || readingChoice !== null; }
function canReadSettings(): boolean {
  return !!window.__TAURI__?.core && !referenceBusy && !settingsBusy() && !trustBusy && ggufState !== "gguf_pending";
}
function canCopySettings(): boolean {
  return canReadSettings() && !!chosen?.current && !!chosen.copyIdentity;
}
function nextMeasurementStep() {
  const refused = status?.os === "linux" && !!runtimeFolder?.choice && runtimeFolder.state !== "ready";
  return measurementStep(refused, runtimeSelected);
}
function focusMeasurementControl(id: string): void {
  const target = element(id);
  target.scrollIntoView({block: "center"});
  target.focus({preventScroll: true});
}
function paintChoiceAvailability(): void {
  (element("remembered-forget") as HTMLButtonElement).disabled = !canReadSettings();
  const next = element("gguf-next") as HTMLButtonElement;
  next.hidden = ggufState !== "gguf_done" || !ggufDetails.some(([key, count]) => key === "gguf_files" && count === 1) ||
    !referenceLimits?.inference_enabled;
  next.disabled = !canReadSettings() || !measures();
  if (!next.hidden) next.textContent = t(nextMeasurementStep().label);
  element("settings-use-context").hidden = offeredContext() === null;
  for (const id of ["settings-use-context", "reference-use-estimate"]) {
    (element(id) as HTMLButtonElement).disabled = !canReadSettings() || !measures();
  }
  (element("settings-context") as HTMLSelectElement).disabled = !canReadSettings();
  (element("settings-copy") as HTMLButtonElement).disabled = !canCopySettings();
  (element("settings-reload") as HTMLButtonElement).disabled = !canReadSettings();
}
function paintProfiles(rows: Chosen["profiles"]): void {
  const profiles = element("chosen-profiles");
  if (profiles.hidden !== !rows.length) profiles.hidden = !rows.length;
  const next = profiles.cloneNode(false) as HTMLElement;
  const count = new Intl.NumberFormat(language);
  for (const profile of rows) {
    const device = profile.card ? "GPU" : t("learning_cpu");
    const term = appendDetail(next, t(profile.label), t("settings_cpu_threads"),
      t("prefill") + "\u00a0" + count.format(profile.prompt),
      t("generation") + "\u00a0" + count.format(profile.generation));
    term.append(document.createElement("br"), device);
    if (profile.context !== undefined) {
      term.append(document.createElement("br"), t("reference_context") + ": " + count.format(profile.context));
    }
  }
  // The progress timer also repaints this live region.
  if (!profiles.isEqualNode(next)) profiles.replaceChildren(...next.childNodes);
}
let paintedTimes: Chosen["timings"] | undefined;
let timesLanguage = "";
function paintTimes(choice: Chosen | null): void {
  if (paintedTimes === choice?.timings && timesLanguage === language) return;
  const details = element("chosen-times") as HTMLDetailsElement;
  const tables = element("chosen-tables");
  if (paintedTimes !== choice?.timings) details.open = false;
  paintedTimes = choice?.timings;
  timesLanguage = language;
  tables.replaceChildren();
  details.hidden = !choice?.timings.length;
  if (!choice || details.hidden) return;
  element("chosen-not-measured").hidden = !choice.saved || choice.timings.some(row => row.saved);
  const count = new Intl.NumberFormat(language);
  const time = new Intl.NumberFormat(language, {maximumSignificantDigits: 4});
  for (const [index, row] of choice.timings.entries()) {
    const table = document.createElement("table");
    const labels = [index === 0 && t("settings_baseline"), index === choice.better && t("settings_faster_profile"),
      row.saved && t("settings_saved_profile"), row.card ? "GPU" : t("learning_cpu")].filter(Boolean);
    const caption = table.createCaption();
    caption.append(labels.join(" · "), document.createElement("br"),
      t("settings_cpu_threads") + " · " + t("prefill") + " " + count.format(row.prompt) +
      " · " + t("generation") + " " + count.format(row.generation));
    const header = table.createTHead().insertRow();
    for (const key of ["settings_round", "settings_cold", "settings_warm"]) {
      const column = document.createElement("th");
      column.scope = "col";
      column.textContent = t(key);
      header.append(column);
    }
    const body = table.createTBody();
    for (const [round, pair] of row.seconds.entries()) {
      const line = body.insertRow();
      const number = document.createElement("th");
      number.scope = "row";
      number.textContent = count.format(round + 1);
      line.append(number);
      for (const seconds of pair) line.insertCell().textContent = time.format(seconds);
    }
    tables.append(table);
  }
}
function paintChosen(): void {
  paintTimes(chosen);
  paintChoiceAvailability();
  paintProfiles(chosen?.profiles ?? []);
  element("chosen-settings").hidden = chosen === null;
  if (!chosen) return;
  const picker = element("settings-context") as HTMLSelectElement;
  const {context, contexts, measuredContext} = chosen;
  const key = JSON.stringify([language, context, contexts, measuredContext]);
  if (picker.dataset.options !== key) {
    picker.dataset.options = key;
    element("settings-context-label").hidden = !contexts.some(size => size !== context);
    const count = new Intl.NumberFormat(language);
    // Undo may leave this context at standard, with saved choices elsewhere.
    const options = contexts.includes(context) ? contexts : [context, ...contexts];
    picker.replaceChildren(...options.map(size => {
      const item = document.createElement("option");
      item.value = String(size);
      item.textContent = count.format(size) + (size === measuredContext ? " — " + t("settings_last_comparison") : "");
      item.disabled = !contexts.includes(size);
      return item;
    }));
  }
  picker.value = String(context);
  const percent = new Intl.NumberFormat(language, {style: "percent", maximumFractionDigits: 0});
  const minimum = (fraction: number) => percent.format(minimumSaving(fraction));
  const {found, saved} = chosenKeys(chosen, chosenFailure);
  const showSaving = !chosen.stale && chosen.better !== null;
  if (!showSaving) delete element("chosen-result").dataset.sign; else element("chosen-result").dataset.sign = "better";
  showParts(element("chosen-result"), [{key: found},
    ...(!showSaving ? [] : [minimum(chosen.saving) + " (" + t("settings_vs_standard") + ")."])]);
  showParts(element("chosen-state"), [`${t("reference_context")}: ${new Intl.NumberFormat(language).format(chosen.context)}.`,
    ...(chosen.savedSaving === undefined ? [] : [t("settings_vs_saved") + ": " + minimum(chosen.savedSaving) + "."]),
    ...chosenNotes(chosen).map(key => ({key})),
    ...(saved === null ? [] : [{key: saved}])]);
  // Each option stays whole on its line; the copied text has no line breaks.
  element("chosen-flags").replaceChildren(...optionParts(chosen.current ? chosen.saved : null).flatMap((part, index) => {
    const span = document.createElement("span");
    span.textContent = part;
    return index ? [" ", span] : [span];
  }));
  element("chosen-options").hidden = !chosen.current;
  (element("settings-use") as HTMLButtonElement).disabled = referenceBusy || settingsBusy() || !chosen.canSave;
  element("settings-reload").hidden = !chosen.stale && !chosen.unreadable;
  element("settings-undo").hidden = chosen.saved === null;
  (element("settings-undo") as HTMLButtonElement).disabled = referenceBusy || settingsBusy() || chosen.viewId === null;
}
async function chooseSettings(action: "save" | "undo" | "copy" | "show", context?: number): Promise<void> {
  const bridge = window.__TAURI__?.core;
  if (!bridge || referenceBusy || settingsBusy() || !chosen || (action === "save" && !chosen.canSave)) return;
  if (action === "show" && (!canReadSettings() || !context || context === chosen.context || !chosen.contexts.includes(context))) return;
  if (action === "copy" && !canCopySettings()) return;
  if (action !== "copy" && (chosen.viewId === null || (action === "undo" && chosen.saved === null))) return;
  const before = chosen;
  const restoreFocus = action === "show" && document.activeElement === element("settings-context");
  const turn = rememberedTurn, revision = inventoryRevision;
  const stillSelected = () => chosen === before && turn === rememberedTurn && revision === inventoryRevision;
  changingSetting = true;
  chosenFailure = null;
  paintReference();
  try {
    if (action === "copy") {
      const result = await bridge.invoke<unknown>("check_settings");
      if (!stillSelected() || trustBusy || ggufState === "gguf_pending") return;
      if (!matchingOptions(before, result)) throw "reference_changed";
    } else {
      const result = action === "show"
        ? await bridge.invoke<unknown>("remembered_choice", {forget: false, show: [before.viewId, context]})
        : await bridge.invoke<unknown>("choose_settings", {undo: action === "undo", viewId: before.viewId});
      if (!stillSelected()) return;
      const next = parseChosen(result);
      if (!next || next.viewId === null || next.viewId === before.viewId ||
          (action === "show" && (next.unreadable || next.context !== context))) {
        // An invalid success reply cannot establish which revision was committed.
        chosen = changedChoice(before, "invalid");
        return;
      }
      chosen = next;
    }
  } catch (reason) {
    if (stillSelected()) {
      if (reason === "settings_not_saved") chosenFailure = reason;
      else {
        chosen = changedChoice(before, action === "show" ? "invalid" : action);
        if (reason !== "reference_changed" && reason !== "settings_not_compared") chosenFailure = "settings_unreadable";
      }
    }
    return;
  } finally {
    changingSetting = false;
    paintReference();
    // Disabling the menu while the native read runs can drop keyboard focus.
    if (restoreFocus && turn === rememberedTurn && revision === inventoryRevision &&
        chosen && document.activeElement === document.body) {
      element(chosen.stale ? "settings-reload" :
        element("settings-context-label").hidden ? "chosen-result" : "settings-context").focus();
    }
  }
  // Select after repaint so a refused copy leaves the checked options marked for manual copying.
  if (action !== "copy" || document.hidden || !element("settings-copy").getClientRects().length) return;
  const flags = element("chosen-flags"), selection = window.getSelection();
  if (!selection || flags.textContent !== before.saved) return;
  selection.selectAllChildren(flags);
  if (selection.toString() === before.saved && document.execCommand("copy")) showParts(element("chosen-state"), [{key: "settings_copied"}, ...chosenNotes(chosen).map(key => ({key}))]);
}
// A held file can be new or restored. Its name says nothing about persistence.
let rememberedNames: (string | null)[] = [];
let rememberedIncomplete = false;
let forgetError = "";
let rememberedTurn = 0;  // A reply to an older question is dropped.
function dropRemembered(): void {
  rememberedTurn += 1;
  rememberedNames = [];
  rememberedIncomplete = false;
  forgetError = "";
  lastMeasurement = [];
  lastContext = null;
  clearReferenceResult();
}
async function readRemembered(forget: boolean, reload?: Chosen): Promise<void> {
  void readTrusted();  // Every change of choice or folder comes through here.
  const bridge = window.__TAURI__?.core;
  if (!bridge || !measures() || referenceBusy || (forget && !canReadSettings())) return;
  clearRetryEstimate();
  const turn = ++rememberedTurn;
  // Each native read replaces the displayed revision. Only the newest waiting read may follow it.
  if (readingChoice) await readingChoice;
  if (turn !== rememberedTurn || referenceBusy) return;
  readingChoice = loadChoice(bridge, forget, turn, reload);
  paintReference();
  try {
    await readingChoice;
  } finally {
    readingChoice = null;
    paintReference();
    const active = document.activeElement;
    if (forget && turn === rememberedTurn && view === "runtimes" &&
        (active === document.body || active === element("remembered-forget"))) {
      focusMeasurementControl(rememberedIncomplete || rememberedNames.length ? "remembered-forget" : "reference-limit");
    }
    if (reload && turn === rememberedTurn && document.activeElement === document.body) {
      element(chosen?.stale ? "settings-reload" : "chosen-result").focus();
    }
  }
}
async function loadChoice(bridge: NonNullable<Window["__TAURI__"]>["core"], forget: boolean, turn: number, reload?: Chosen): Promise<void> {
  try {
    const value = readSelection(await bridge.invoke<unknown>("remembered_choice", {forget}), forget);
    if (turn !== rememberedTurn || (reload && chosen !== reload)) return;
    if (!value) throw "settings_unreadable";
    const next = reload ? reloadedChoice(reload, value.settings) : parseChosen(value.settings);
    if (reload && !next) throw "settings_unreadable";
    if (forget) {
      clearReferenceResult();
      ggufDetails = [];
      ggufState = "";
    }
    rememberedNames = value.names;
    rememberedIncomplete = value.incomplete;
    forgetError = "";
    // Forgetting the choice does not end the trust, so that can still be revoked.
    runtimeSelected = !forget && hex64(value.trusted);
    if (runtimeSelected) {
      trustedCopy = value.trusted as string;
      if (referenceParts.some(part => "key" in part && part.key === "reference_runtime_not_selected")) referenceParts = [];
    }
    chosen = next;
    chosenFailure = null;
    const speeds = parseSpeeds(value.speeds);
    lastMeasurement = speeds ? keptSpeeds(speeds) : [];
    lastContext = speeds?.context ?? null;
  } catch (reason) {
    if (turn === rememberedTurn && !forget) {
      runtimeSelected = false;
      lastMeasurement = [];
      lastContext = null;
    }
    if (reload && turn === rememberedTurn && chosen === reload) {
      chosen = changedChoice(reload, "invalid");
      chosenFailure = "settings_unreadable";
    }
    if (forget && turn === rememberedTurn) {
      forgetError = typeof reason === "string" && reason in messages.en ? reason : "unavailable";
    }
  }
}
// Clear the old names before the read so the new selection remains available.
async function recallSettings(checked: ReturnType<typeof missingInputControl>): Promise<void> {
  if (checked && referenceParts.some(part => "key" in part && missingInputControl(part.key) === checked)) {
    referenceParts = [];
  }
  chosen = null;
  dropRemembered();
  paintReference();  // The previous options must not stay copyable while reading.
  await readRemembered(false);
}
const runKey = "essential-reference-run-v1";
let retryRecovery: number[] | null = null;

function runInWindow(): number[] | null {
  try { return parseRunId(window.sessionStorage.getItem(runKey)); }
  catch { return null; }
}
function rememberRun(id: number[] | null): void {
  try {
    if (id) window.sessionStorage.setItem(runKey, JSON.stringify(id));
    else window.sessionStorage.removeItem(runKey);
  } catch { /* Without session storage, the current page still controls the run. */ }
}

function stopControl(bridge: NonNullable<Window["__TAURI__"]>["core"], runId: number[]): ReferenceCancel {
  const stop = new ReferenceCancel(() => bridge.invoke<unknown>("cancel_reference_measurement", {runId}), result => {
    if (referenceCancel !== stop) return;
    paintReference([{key: result === "unconfirmed" ? "reference_stop_unconfirmed" : "reference_stop_refused"}]);
  });
  return stop;
}

// Reloading loses the original invocation promise. Only observe the matching
// native run and never infer success or cancellation from its disappearance.
async function recoverReference(bridge: NonNullable<Window["__TAURI__"]>["core"], runId: number[]): Promise<void> {
  retryRecovery = null;
  referenceBusy = true;
  const stop = stopControl(bridge, runId);
  let first = true;
  let idleReads = 0;
  for (;;) {
    let timer: number | undefined;
    const reply = await Promise.race([
      bridge.invoke<unknown>("reference_measurement_progress", {runId}).catch(() => null),
      new Promise<null>(resolve => { timer = window.setTimeout(() => resolve(null), 3000); }),
    ]);
    window.clearTimeout(timer);
    const state = recoveryState(reply);
    // The invocation can still be in transit at reload. Bound automatic
    // rechecks, then keep the ID for manual checks until a run is observed.
    const unobserved = first && state === "ended";
    if (unobserved && ++idleReads < 4) {
      await new Promise(resolve => window.setTimeout(resolve, 1000));
      continue;
    }
    if (state === "ended" || state === "other" || state === "unknown") {
      referenceCancel = undefined;
      await stop.finish();
      referenceBusy = state === "unknown";
      if (referenceBusy || unobserved) retryRecovery = runId;
      else rememberRun(null);
      paintReference([{key: retryRecovery ? "reference_progress_unknown" :
        state === "other" ? "reference_busy" : "reference_ended"}]);
      if (!referenceBusy) await readRemembered(false);
      if (retryRecovery && view === "now" && document.activeElement === document.body) {
        showView("runtimes");
        element("reference-check").focus();
      }
      paint();
      return;
    }
    referenceCancel = state === "measuring" ? stop : undefined;
    if (referenceCancel) stop.started();
    if (!referenceCancel || !stop.requested) {
      const parts: ReferencePart[] = [{key: state === "stopping" ? "reference_cancelling" :
        state === "finishing" ? "reference_finishing" : "reference_resumed"}];
      if (referenceCancel && referenceParts.some(p => "key" in p && p.key === "reference_stop_unconfirmed")) {
        parts.unshift({key: "reference_stop_unconfirmed"});
      }
      if (objectRecord(reply)) {
        const {completed, planned} = reply;
        if (typeof completed === "number" && Number.isSafeInteger(completed) && completed >= 0 &&
            typeof planned === "number" && Number.isSafeInteger(planned) && planned > 0 && completed <= planned) {
          parts.push({done: completed, planned});
        }
      }
      paintReference(parts);
    }
    if (first && view === "now" && document.activeElement === document.body) {
      showView("runtimes");
      element(referenceCancel ? "reference-cancel" : "reference-state").focus();
    }
    first = false;
    await new Promise(resolve => window.setTimeout(resolve, 1000));
  }
}

async function runReference(mode: "reference" | "compare" | "cold"): Promise<void> {
  const compare = mode === "compare", cold = mode === "cold";
  const bridge = window.__TAURI__?.core;
  if (!bridge || !measures() || referenceBusy || settingsBusy()) return;
  const limit = (element("reference-limit") as HTMLSelectElement).value;
  const minutesInput = element("reference-minutes") as HTMLInputElement;
  if (limit === "manual" && !minutesInput.reportValidity()) return;
  const minutes = limit === "manual" ? Number(minutesInput.value) : null;
  const context = Number((element("reference-context") as HTMLSelectElement).value);
  if (!referenceLimits?.inference_enabled || !referenceLimits.contexts.includes(context)) return;
  if (cold && (!offersCold() || context !== coldContext)) return;
  // Correlate delayed stop requests with this measurement only, including across reloads.
  const runId = Array.from(crypto.getRandomValues(new Uint32Array(2)));
  const stop = stopControl(bridge, runId);
  const turn = rememberedTurn, revision = inventoryRevision;
  const stillSelected = () => turn === rememberedTurn && revision === inventoryRevision &&
    context === Number((element("reference-context") as HTMLSelectElement).value);
  const priorRun = retryRecovery;
  retryRecovery = null;
  referenceCancel = stop;
  referenceBusy = true;
  paintReference([{key: "pending"}]);
  element("reference-cancel").focus();
  const started = performance.now();
  const budget = minutes ?? referenceLimits?.presets.find(preset => preset.name === limit)?.minutes ?? 0;
  let lastDone = -1, completedAt = 0;
  let waited = false;  // Runs that had to wait say nothing about how long the rest takes.
  let polling = false;
  const timer = window.setInterval(async () => {
    if (stop.poll() || polling) return;
    polling = true;
    try {
      const progress = await bridge.invoke<unknown>("reference_measurement_progress");
      // A late reply cannot replace cancellation or another run's progress.
      if (!objectRecord(progress) || progress.running !== true) return;
      stop.started();
      if (stop.requested) return;
      const {completed: done, planned} = progress;
      const waiting = progress.waiting === true;  // Also before the first run, when no plan is known.
      waited ||= waiting;
      if (typeof done !== "number" || typeof planned !== "number" ||
          !Number.isSafeInteger(done) || !Number.isSafeInteger(planned) || done < 0 || done > planned || (planned < 1 && !waiting)) return;
      const parts: ReferencePart[] = planned < 1 ? [] : [{key: compare || cold ? "compare_running" : "reference_running"}, {done, planned}];
      const elapsed = performance.now() - started;
      if (done !== lastDone) { lastDone = done; completedAt = elapsed; }
      const estimate = compare && !waited ? remainingSeconds(done, planned, completedAt, budget) : null;
      if (waiting) parts.push({key: "compare_waiting"});
      if (estimate !== null) {
        const seconds = estimate - (elapsed - completedAt) / 1000;
        // Coarse updates avoid announcing a countdown every second.
        if (seconds > 0) parts.push({key: "compare_remaining"}, {seconds});
      }
      if (referenceParts.some(part => "key" in part && part.key === "reference_stop_unconfirmed")) {
        parts.unshift({key: "reference_stop_unconfirmed"});
      }
      paintReference(parts);
    } catch { /* the run's own result reports failures */ }
    finally { polling = false; }
  }, 1000);
  let missing: ReturnType<typeof missingInputControl> = null;
  let measuredMs = 0;
  try {
    let result: unknown;
    try {
      rememberRun(runId);
      result = await bridge.invoke<unknown>("run_reference_measurement", {
        limit, minutes, context, compare, runId, ...(cold ? {cold: true} : {}),
      });
    } catch (reason) {
      // A refused replacement cannot rule out a delayed earlier dispatch.
      retryRecovery = priorRun;
      throw reason;
    } finally {
      rememberRun(retryRecovery);
      measuredMs = performance.now() - started;
      window.clearInterval(timer);
      referenceCancel = undefined;
      await stop.finish();
    }
    if (!stillSelected()) {
      referenceParts = [];
      return;
    }
    if (cold) {
      if (!objectRecord(result) || result.schema !== "essential-cold-comparison-v2" || Object.keys(result).length !== 3 ||
          !parseRates(result.baseline) || !parseRates(result.candidate)) throw "cold_unavailable";
      referenceBusy = false;
      paintReference([{key: "reference_done"}, ...measuredSetting("cold_baseline", result.baseline),
        ...measuredSetting("cold_candidate", result.candidate)]);
      return;
    }
    if (compare) {
      const parsed = completedComparison(result, context);
      if (!parsed) {
        // A completed native run can replace the prior view even if the reply is unusable.
        if (chosen) chosen = changedChoice(chosen, "invalid");
        chosenFailure = null;
        throw "reference_failed";
      }
      chosen = parsed;
      chosenFailure = null;
      referenceBusy = false;
      paintReference([{key: "reference_done"}]);
      element("chosen-settings").scrollIntoView({block: "nearest"});
      return;
    }
    if (!objectRecord(result) || result.schema !== "essential-reference-measurement-v3") throw "reference_failed";
    const rates = measuredRates(result.measurement);
    if (!rates) throw "reference_failed";
    lastMeasurement = keptSpeeds({context, weaker: result.isolation_weaker === true, rates});
    referenceBusy = false;
    paintReference([{key: "reference_done"}, ...(result.isolation_weaker === true ? [{key: "reference_weaker"}] : []),
      ...measuredSetting("cold_baseline", rates)]);
  } catch (reason) {
    // A cold stop retains local history. Use the neutral local-task message.
    const key = cold && reason === "reference_cancelled" ? "chat_cancelled" : referenceReason(reason);
    missing = missingInputControl(reason);
    if (missing === "trust-runtime" && stillSelected()) runtimeSelected = false;
    const parts: ReferencePart[] = [{key: cold && noHistoryMessages.has(key) ? "cold_unavailable" : key}];
    if (compare && (reason === "reference_too_slow" || reason === "reference_deadline")) {
      const progress = await bridge.invoke<unknown>("reference_measurement_progress").catch(() => null);
      const needed = objectRecord(progress) ? retryMinutes(progress.completed, progress.planned,
        measuredMs, budget, referenceLimits?.manual_minutes[1] ?? 0) : null;
      if (needed !== null && stillSelected()) parts.push({key: "reference_time_needed"}, {minutes: needed});
    }
    referenceBusy = false;
    paintReference(parts);
  } finally {
    referenceBusy = false;
    paintReference();
    // Let the user keep focus if they moved elsewhere while measuring.
    // WebKit can still report the hidden Stop button as active.
    const active = document.activeElement;
    if (view === "runtimes" && (active === document.body || active === element("reference-cancel"))) {
      const control = missing === "trust-runtime" ? nextMeasurementStep().control : missing;
      if (control && stillSelected() && !element(control).matches(":disabled")) focusMeasurementControl(control);
      else element(`${mode}-run`).focus({preventScroll: compare});
    }
  }
}
function cancelReference(): void {
  if (!referenceCancel || referenceCancel.requested) return;
  referenceCancel.request();
  if (referenceCancel.requested) paintReference([{key: "reference_cancelling"}]);
}

let locationBusy = false;
let locationTimer: number | undefined;
let locationResult: {state: string; value?: string | number; notes?: string[]} | null = null;
function paintLocation(): void {
  element("custom-location").hidden = !measures();
  element("reference-notes").hidden = !measures();
  // Windows has one folder, one file per model, its own package and no temperature.
  for (const id of ["location-choices", "runtime-folder-choices", "runtime-source"]) element(id).hidden = status?.os === "windows";
  for (const id of ["runtime-source-windows", "reference-no-temperature"]) element(id).hidden = status?.os !== "windows";
  paintTrust();
  paintReference();
  for (const id of ["inspect-folder", "inspect-runtime"]) {
    (element(id) as HTMLButtonElement).disabled = locationBusy || connection === "pending";
  }
  const result = locationResult;
  const value = typeof result?.value === "number" ? new Intl.NumberFormat(language).format(result.value) : result?.value;
  showParts(element("location-state"), locationBusy ? [{key: "pending"}] : !result ? [] :
    [{key: result.state}, ...(value === undefined ? [] : [value]), ...(result.notes ?? []).map(key => ({key}))], " · ");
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
    const report = await bridge.invoke<unknown>("inspect_selected_location", {language, folder});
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
  paintChoiceAvailability();
  element("gguf").hidden = !measures();
  const windows = status?.os === "windows";
  element("gguf-intro").hidden = windows;
  element("gguf-intro-windows").hidden = !windows;
  (element("inspect-gguf") as HTMLButtonElement).disabled = ggufState === "gguf_pending" || connection === "pending" || referenceBusy;
  showParts(element("gguf-state"), [ggufDetails.length ? (ggufMatched ? "gguf_matched" : "gguf_checked") : "",
    windows && ["gguf_pending", "gguf_location", "gguf_split"].includes(ggufState) ? `${ggufState}_windows` : ggufState,
    ggufDetails.some(([label]) => label === "gguf_kv") ? "gguf_kv_limit" : "",
    ggufDetails.some(([label]) => label === "gguf_peak") ? "gguf_peak_note" : ""].filter(Boolean).map(key => ({key})));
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
  if (!bridge || !measures() || connection === "pending" || ggufState === "gguf_pending" || referenceBusy) return;
  const revision = inventoryRevision;
  ggufDetails = [];
  ggufState = "gguf_pending";
  paintGguf();
  try {
    const file = await bridge.invoke<unknown>("inspect_selected_gguf", {language});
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
        (file.context !== null && !positive(file.context)) || (file.reference_minimum !== 4096 && file.reference_minimum !== 8192) ||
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
    await recallSettings(file.file_count === 1 ? "inspect-gguf" : null);
    ggufState = file.declares_minimum ? "gguf_done" : file.context === null ? "gguf_missing" : "gguf_short";
  } catch (reason) {
    ggufState = ggufFailure(reason);
    // Cancelled in the first window the earlier model stays, later it is released: ask which.
    chosen = null;
    dropRemembered();
    paintReference();
    await readRemembered(false);
  } finally {
    if (revision !== inventoryRevision) { ggufDetails = []; ggufState = ""; }
    paintReference();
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
  element("shortlist").hidden=!localModels?.services.some(service=>service.models.length>0);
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
      await bridge.invoke<ServiceModels>("inspect_selected_service", {language}) :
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
  const state = element("language-state");
  const message = t(languageState);
  // WebKit can expose a status with an empty Text interface after restart.
  if (state.getAttribute("aria-label") !== message) state.setAttribute("aria-label", message);
  if (state.textContent !== message) state.textContent = message;
}
function showView(next: View): void {
  view = next;
  researchMessage = [];
  paint();
  element(view + "-title").focus();
  if (view === "now" || view === "participation") void readResearch();
  if (view === "participation") void loadRecords();
}
function paintComputeFiles(): void {
  const {rocm, files, state} = computeInspection(inventory?.rocm, inventory?.compute);
  element("rocm-state").textContent = t("rocm_" + state);
  const status = (value?: string | null) => t(!value || value === "unknown" ? "unknown" : "rocm_" + value);
  const row = (label: string, value?: string | null): FoundRow => [label, status(value), wasFound(value)];
  paintRows("rocm", [row(t("rocm_hip_runtime"), rocm?.hip_runtime), row(t("rocm_llama_backend"), rocm?.llama_hip_backend),
    ...computeFiles.map(([key, label, , module]): FoundRow => {
      const entry = files?.rows.get(key);
      const details = module && entry?.runtime !== "unsupported" && entry?.ggml && entry.ggml !== "unknown" ? " · " + module + " — " + status(entry?.ggml) : "";
      return [label, status(entry?.runtime) + details, wasFound(entry?.runtime, entry?.ggml)];
    }),
    ...Object.entries(rocmToolNames).map(([tool, label]) => row(label, rocm?.tools.find(hint => hint.tool === tool)?.presence))]);
}
let research: ResearchState | null = null;
let researchFailed = false;
let researchMessage: Part[] = [];
let draft: Draft | null = null;
let researchAsked = 0;
let researchShown = 0;
let researchWaiting = 0;
let researchQueue: Promise<void> = Promise.resolve();
let researchTimer: number | undefined;
let nowAction: Action | undefined;
let attempts: Attempt[] = [];
let attemptsNext: AttemptId | undefined;
let attemptsAsked = 0;
let attemptsPainted = "";
let deletion: Deletion | null = null;
const limitLabels = {minutes_per_day: "research_limit_minutes", memory_ceiling_bytes: "research_limit_memory",
  memory_free_bytes: "research_limit_free"};
const limitUnits = {minutes_per_day: 1, memory_ceiling_bytes: 2 ** 20, memory_free_bytes: 2 ** 30};

async function callResearch(command: string, args: Record<string, unknown> = {}): Promise<unknown> {
  const bridge = window.__TAURI__?.core;
  if (!bridge) throw "research_unavailable";
  return bridge.invoke<unknown>(command, args);
}
// Each of these commands answers with the whole state.
async function askResearch(command: string, args?: Record<string, unknown>, queued = false): Promise<void> {
  const asked = ++researchAsked;
  try {
    const answer = parseResearchState(await callResearch(command, args).finally(() => { if (queued) researchWaiting--; }));
    if (!answer) throw "research_unavailable";
    // A newer answer is already shown, but may not contain this change.
    if (asked < researchShown) { if (queued) void readResearch(); return; }
    researchShown = asked;
    const test = ({session}: ResearchState) => session.state === "running" ? session.test ?? 0 : null;
    const moved = research !== null && test(research) !== test(answer);
    research = answer;
    researchFailed = false;
    if (!researchWaiting || !answer.choices.readable) draft = draftOf(answer, draft);
    if (moved && view === "participation") void loadRecords();
  } catch (reason) {
    if (command === "research_state") { if (asked > researchShown) researchFailed = true; }
    else {
      researchMessage = [{key: refusalKey(reason)}];
      if (command === "start_research_session" && reason === "session_unavailable") void readResearch();
    }
    if (queued && !researchWaiting && research) draft = draftOf(research, null);
  }
  watchResearch();
  paintResearch();
}
const readResearch = (): Promise<void> => askResearch("research_state");
// One after another, so that the last choice of the person is the one that is stored.
function changeResearch(command: string, args?: Record<string, unknown>): void {
  researchMessage = [];
  researchWaiting++;
  const ask = () => askResearch(command, args, true);
  researchQueue = researchQueue.then(ask, ask);
  paintResearch();
}
// Not in the queue: stopping never waits for another choice.
function stopResearch(): void {
  researchMessage = [];
  void askResearch("stop_research_session");
}
function watchResearch(): void {
  window.clearTimeout(researchTimer);
  if (!research || document.hidden) return;
  const wait = research.session.state === "running" ? 0 : nextDay(Date.now()) - Date.now();
  researchTimer = window.setTimeout(() => { void readResearch(); }, wait + 1000);
}
function chooseTests(change: Partial<Tests>): void {
  if (!draft) return;
  const tests = {...draft.tests, ...change};
  draft = {open: true, tests};
  if (tests.kinds.length) changeResearch("allow_research_tests", {kinds: tests.kinds, minutesPerDay: tests.minutes_per_day,
    memoryCeilingBytes: tests.memory_ceiling_bytes, memoryFreeBytes: tests.memory_free_bytes});
  else refuseTests();
}
function refuseTests(): void {
  if (research?.choices.tests.allowed || researchWaiting) changeResearch("disallow_research_tests");
  else paintResearch();
}
async function loadRecords(more = false): Promise<void> {
  const asked = ++attemptsAsked;
  let found: ReturnType<typeof parseRecords> = null;
  try {
    found = parseRecords(await callResearch("research_records", {limit: more ? 20 : Math.min(100, Math.max(20, attempts.length)),
      ...(more && attemptsNext ? {beforeSession: attemptsNext.session, beforeNumber: attemptsNext.number} : {})}));
    if (!found) throw "research_unavailable";
  } catch (reason) {
    if (research?.records.state !== "unavailable") researchMessage = [{key: refusalKey(reason)}];
  }
  if (asked !== attemptsAsked) return;
  attempts = [...(more ? attempts : []), ...(found?.records ?? [])];
  attemptsNext = found?.next;
  paintResearch();
}
function showJson(text: string): void {
  element("records-json").textContent = text;
  element("records-json").hidden = !text;
  paintResearch();
}
async function toggleJson(): Promise<void> {
  if (!element("records-json").hidden) { showJson(""); return; }
  researchMessage = [];
  try { showJson(String(await callResearch("export_research_records"))); }
  catch (reason) { researchMessage = [{key: refusalKey(reason)}]; paintResearch(); }
}
function askDeletion(what: Deletion): void {
  deletion = what;
  changed.set("delete-confirm", performance.now());
  showParts(element("delete-what"), deletionParts(what, language));
  element("delete-running").hidden = research?.session.state !== "running" || what.what === "attempt" &&
    !attempts.some(a => a.session === what.session && a.number === what.number && a.outcome === "running");
  (element("delete-dialog") as HTMLDialogElement).showModal();
}
async function deleteRecords(): Promise<void> {
  const what = deletion;
  (element("delete-dialog") as HTMLDialogElement).close();
  if (!what) return;
  try {
    const answer = await callResearch("delete_research_records", {...what});
    if (!objectRecord(answer) || !Number.isSafeInteger(answer.removed)) throw "research_unavailable";
    researchMessage = deletedParts(what, Number(answer.removed), language);
    showJson("");
  } catch (reason) { researchMessage = [{key: refusalKey(reason)}]; }
  await Promise.all([readResearch(), loadRecords()]);
}
const put = (id: string, key: string): void => showParts(element(id), [{key}]);
// When a button appeared or got another meaning.
const changed = new Map<string, number>();
function mean(id: string, key: string): void {
  const node = element(id);
  if (node.dataset.means !== key) changed.set(id, performance.now());
  node.dataset.means = key;
  put(id, key);
}
function onlyDeliberate(event: MouseEvent | KeyboardEvent): void {
  const pressed = (event.target as Element).closest<HTMLElement>("button, label:has([type=checkbox], [type=radio]), [type=checkbox], [type=radio]");
  if (!pressed || pressed.id === "now-stop" || event instanceof KeyboardEvent && event.key !== "Enter") return;
  if (deliberate(event, performance.now() - (changed.get(pressed.id) ?? -Infinity))) return;
  event.preventDefault();
  event.stopPropagation();
}
// A control that disappears while it has the focus hands it to a stable place.
function setHidden(id: string, hidden: boolean, next: string): void {
  const node = element(id);
  if (node.hidden && !hidden) changed.set(id, performance.now());
  const focused = hidden && !node.hidden && node.contains(document.activeElement);
  node.hidden = hidden;
  if (focused) element(next).focus();
}
function duration(ms: number | undefined): Part {
  if (ms === undefined) return {key: "research_unknown_yet"};
  const [unit, size] = ms < 60000 ? ["second", 1000] as const : ["minute", 60000] as const;
  return new Intl.NumberFormat(researchLocales(language), {style: "unit", unit, unitDisplay: "long"}).format(Math.floor(ms / size));
}
const amount = (value: number | undefined): Part => value === undefined ? {key: "research_unknown_yet"} :
  new Intl.NumberFormat(researchLocales(language)).format(value);
function paintNow(): void {
  const work = workView(research, researchFailed), session = research?.session;
  const running = session?.state === "running";
  put("now-work-title", work.heading);
  put("now-lead", work.lead);
  const newDay = new Intl.DateTimeFormat(researchLocales(language), {timeStyle: "short"}).format(nextDay(Date.now()));
  showParts(element("now-note"), work.note ? [{key: work.note}, ...(work.action === "limits" ? [newDay] : [])] : []);
  element("now-run").hidden = !running;
  if (research && running) {
    showParts(element("now-test"), [amount(session.test)]);
    showParts(element("now-most"), [amount(session.max_tests)]);
    put("now-why", whyKey(research));
    showParts(element("now-left"), [duration(leftToday(research))]);
  }
  setHidden("now-stop", !running, "now-work-title");
  nowAction = work.action;
  if (nowAction) mean("now-action", {start: "research_start_now", choose: "research_off_action", reset: "research_choices_reset", limits: "research_change_limits",
    retry: "research_retry", "delete-attempt": "research_delete_unread", "delete-everything": "research_delete_all"}[nowAction]);
  setHidden("now-action", !nowAction, "now-work-title");
  setHidden("now-delete-all", !work.orDelete, "now-work-title");
  const last = lastView(research), block = element("now-last");
  block.hidden = !last;
  if (last) {
    // After a stop that protects the device, that comes first.
    const place = element(last.protected ? "now-work" : "now-today");
    if (block.nextElementSibling !== place) place.before(block);
    put("now-last-title", last.protected ? "research_protected" : "research_last");
    put("now-last-end", last.end);
    showParts(element("now-last-tests"), [amount(last.tests)]);
    element("now-last-note").hidden = !last.cut;
    element("now-last-limits").hidden = !last.protected;
    element("now-last-unsaved").hidden = !last.unsaved;
  }
  element("now-today").hidden = research?.available === false;
  element("boundary-model").hidden = status?.os !== "linux";
  showParts(element("today-used"), [duration(research?.today.used_ms)]);
  showParts(element("today-allowed"), [duration(research ? allowedADay(research) : undefined)]);
  showParts(element("today-tests"), [amount(research?.records.complete)]);
}
function paintParticipation(): void {
  const readable = research?.choices.readable === true, joined = readable && research?.choices.joined === true;
  // Starting again is refused for the data of a newer version.
  setHidden("choices-reset", research?.choices.readable !== false || research.choices.newer === true, "participation-title");
  element("choices-unread").hidden = research?.choices.readable !== false;
  put("membership-title", joined ? "research_member" : "research_together");
  put("membership-lead", joined ? "research_member_lead" : "research_together_lead");
  element("membership-terms").hidden = joined;
  mean("membership", joined ? "research_leave" : "research_join");
  element("membership").dataset.sign = joined ? "leave" : "people";
  showParts(element("membership-note"), (joined ? ["research_leave_note"] : joinNotes(research)).map(key => ({key})));
  (element("membership") as HTMLButtonElement).disabled = !readable;
  for (const [name, panel] of [["rules", "rules"], ["sample", "sample"], ["records-json", "json"]]) {
    const open = !element(name).hidden;
    put(name + "-toggle", "research_" + panel + (panel === "json" ? open ? "_close" : "" : open ? "_close" : "_open"));
    element(name + "-toggle").setAttribute("aria-expanded", String(open));
  }
  if (research?.available === false) put("tests-unavailable", unavailableKey(research));
  element("tests-unavailable").hidden = research?.available !== false;
  // A permission given earlier can always be withdrawn, also where no test can run.
  setHidden("tests-choice", research?.available === false && !draft?.open, "participation-title");
  const allow = element("tests-allow") as HTMLInputElement;
  allow.disabled = !readable;
  allow.checked = draft?.open === true;
  element("tests-open").hidden = !readable || !draft?.open || research?.available === false;
  if (research && draft) {
    const list = element("tests-kinds"), offered = research.kinds;
    if (list.childElementCount !== offered.length ||
        offered.some(({kind}, i) => list.children[i].getAttribute("data-sign") !== "kind-" + kind)) list.replaceChildren(...offered.map(({kind}) => {
      const label = document.createElement("label"), box = document.createElement("input"), words = document.createElement("span");
      const name = document.createElement("strong"), question = document.createElement("small");
      label.dataset.sign = "kind-" + kind;
      box.type = "checkbox"; box.value = kind;
      question.id = "question-" + kind;
      box.setAttribute("aria-describedby", question.id);
      words.append(name, question);
      label.append(box, words);
      return label;
    }));
    for (const box of list.querySelectorAll<HTMLInputElement>("input")) {
      box.checked = draft.tests.kinds.includes(box.value);
      const [name, question] = box.nextElementSibling?.children ?? [];
      showParts(name as HTMLElement, [{key: kindKey(box.value)}]);
      const entry = offered.find(({kind}) => kind === box.value);
      const needed = entry?.memory_bytes ?? 0;
      showParts(question as HTMLElement, [{key: questionKey(box.value)},
        ...(entry?.processor_limited ? [{key: "research_state_unavailable"}] : []),
        ...(needed > draft.tests.memory_ceiling_bytes ? [{key: "research_kind_needs_memory"},
          new Intl.NumberFormat(researchLocales(language)).format(Math.ceil(needed / limitUnits.memory_ceiling_bytes)) + " MiB"] : [])]);
    }
    showParts(element("kinds-none"), draft.open && !draft.tests.kinds.length ? [{key: "research_kinds_none"}] : []);
    const level = levelOf(research, draft.tests);
    // Without levels the exact numbers are the only way; the person may close them again.
    if (!research.levels && !element("tests-levels").hidden) (element("limits-each") as HTMLDetailsElement).open = true;
    element("tests-levels").hidden = !research.levels;
    for (const {name, ...limits} of research.levels ?? []) {
      const option = document.querySelector<HTMLInputElement>(`[name="tests-level"][value="${name}"]`);
      if (option) option.checked = name === level;
      showParts(element(`level-${name}-note`), limitNames.flatMap((limit, index) =>
        [...(index ? ["\n"] : []), {key: limitLabels[limit]}, amount(limits[limit] / limitUnits[limit])]));
    }
    showParts(element("level-own"), research.levels && !level ? [{key: "research_level_own"}] : []);
    for (const name of limitNames) {
      const input = element(name) as HTMLInputElement, [low, high] = research.limits[name].map(value => value / limitUnits[name]);
      [input.min, input.max] = [String(low), String(high)];
      showParts(element(name + "-range"), [amount(low), "–", amount(high)]);
      // Not while the person types in it.
      if (document.activeElement !== input) input.value = String(draft.tests[name] / limitUnits[name]);
    }
  }
  for (const {way, chosen, closed} of sharingView(research)) {
    const option = document.querySelector<HTMLInputElement>(`[name="research-sharing"][value="${way}"]`);
    if (option) [option.checked, option.disabled] = [chosen, closed];
  }
  element("sharing-unchosen").hidden = !readable || research?.choices.sharing !== undefined;
}
function paintRecords(): void {
  const records = research?.records, unreadable = records?.state === "attempt-unreadable";
  element("records-unread").hidden = !unreadable && records?.state !== "unavailable";
  put("records-unread", unreadable ? "research_record_unread" : records?.newer ? "newer_data" : "research_records_repair");
  setHidden("records-delete-unread", !unreadable, "records-title");
  for (const name of outcomes) showParts(element("count-" + name), [amount(records?.[name])]);
  const none = records?.state === "ready" && !attempts.length && outcomes.every(name => records[name] === 0);
  element("records-none").hidden = !none;
  setHidden("records-json-toggle", none || records?.state === "unavailable", "records-title");
  setHidden("records-delete-all", none || records?.newer === true, "records-title");
  setHidden("records-more", !attemptsNext, "records-title");
  const painted = JSON.stringify([language, attempts]);
  if (painted === attemptsPainted) return;
  attemptsPainted = painted;
  const list = element("records-list"), focused = list.contains(document.activeElement) ? document.activeElement?.id : undefined;
  const make = (tag: string, id: string, parts: Part[]): HTMLElement => {
    const node = document.createElement(tag);
    node.id = id;
    showParts(node, parts, " · ");
    return node;
  };
  const remover = (id: string, key: string, named: string, what: Deletion): HTMLElement => {
    const button = make("button", id, [{key}]) as HTMLButtonElement;
    button.type = "button";
    button.setAttribute("aria-labelledby", `${id} ${named}`);
    button.addEventListener("click", () => askDeletion(what));
    return button;
  };
  const open = new Set([...list.querySelectorAll("details[open]")].map(node => node.id));
  const contributionOf = (contribution: {text?: string; refused?: string}, id: string, named: string): HTMLElement => {
    if (contribution.text === undefined) {
      const why = make("p", id + "-unshared", []);
      showParts(why, [{key: "research_contribution_none"}, {key: "research_contribution_" + contribution.refused}]);
      return why;
    }
    const details = document.createElement("details"), exact = document.createElement("pre");
    details.id = id + "-shared";
    details.open = open.has(details.id);
    const summary = make("summary", id + "-share", [{key: "research_contribution"}]);
    summary.setAttribute("aria-labelledby", `${summary.id} ${named}`);
    exact.textContent = contribution.text;
    exact.id = id + "-exact";
    exact.tabIndex = 0;
    exact.setAttribute("role", "group");
    exact.setAttribute("aria-labelledby", `${summary.id} ${named}`);
    details.append(summary, make("p", id + "-share-note", [{key: "research_contribution_note"}]), exact);
    return details;
  };
  list.replaceChildren(...[...new Set(attempts.map(a => a.session))].flatMap(session => {
    const own = attempts.filter(a => a.session === session), title = `session-${session}`;
    const head = document.createElement("div"), rows = document.createElement("ul");
    head.className = "record-row";
    const heading = make("h4", title, []);
    showParts(heading, [{key: "research_session"}, amount(session)]);
    head.append(heading, remover(`delete-${title}`, "research_delete_session", title, {what: "session", session}));
    rows.append(...own.map(attempt => {
      const {number} = attempt, id = `attempt-${session}-${number}`, row = document.createElement("li"), words = document.createElement("div");
      row.className = "record-row";
      const name = make("p", id, []);
      showParts(name, [{key: "research_test"}, amount(number)]);
      words.append(name, make("p", id + "-result", (attempt.kind ? [attempt.kind] : [...new Set(attempt.phases.map(phase => phase.workload))])
        .map((kind): Part => ({key: kindKey(kind)})).concat({key: outcomeKey(attempt)}, recordDay(attempt.day, language))));
      if (attempt.readable && attempt.cause) words.append(make("p", id + "-cause", [{key: endKey(attempt.cause)}]));
      if (attempt.contribution) words.append(contributionOf(attempt.contribution, id, `${title} ${id}`));
      row.append(words, remover(`delete-${id}`, "research_delete", `${title} ${id}`, {what: "attempt", session, number}));
      return row;
    }));
    return [head, rows];
  }));
  if (focused) (document.getElementById(focused) ?? element("records-title")).focus();
}
function paintResearch(): void {
  const line = topLine(research, researchFailed);
  put("research-status", line.key);
  setHidden("research-stop", !line.stop, view + "-title");
  showParts(element("research-message"), researchFailed && research ? [{key: refusalKey("research_unavailable")}] : researchMessage);
  paintNow(); paintParticipation(); paintRecords();
}
function paint(): void {
  const format = new Intl.NumberFormat(researchLocales(language));
  document.documentElement.lang = language;
  document.querySelectorAll<HTMLElement>("[data-i18n]").forEach(node => show(node, node.dataset.i18n ?? "unknown"));
  element("navigation").setAttribute("aria-label", t("navigation_label"));
  show(element("bridge"), connection);
  // Without a status, during a refresh, the line stays as it is.
  if (status) {
    for (const [list, paths] of [["newer-data-folders", status.newer_data], ["licences-files", status.licences]] as const)
      if (JSON.stringify([...element(list).children].map(item => item.textContent)) !== JSON.stringify(paths))
        element(list).replaceChildren(...paths.map(path => {
          const item = document.createElement("li");
          item.textContent = path;
          return item;
        }));
    put("newer-data-line", "newer_data");
    put("newer-data-delete", "newer_data_folders");
    element("newer-data").hidden = !status.newer_data.length;
    element("licences").hidden = !status.licences.length;
  }
  element("platform").textContent = status ? status.os + " / " + status.architecture : t("unknown");
  element("threads").textContent = inventoryCount(status?.available_parallelism, format, 1) ?? t("unknown");
  show(element("knowledge-state"), knowledge?.state === "missing" ? "knowledge_missing" : knowledge?.state ?? "unknown");
  // Unchanged while a check runs, so that nothing appears and disappears.
  if (connection !== "pending") for (const id of ["knowledge-scope", "knowledge-body"]) element(id).hidden = knowledge?.state === "missing";
  const offlineCache = knowledge?.offline_collective;
  const cacheState = objectRecord(offlineCache) ? offlineCache.state : undefined;
  element("offline-test-cache-state").textContent = t(
    cacheState === "unconfigured" || cacheState === "fixture_match" || cacheState === "local_fallback"
      ? "offline_cache_" + cacheState : "unknown"
  );
  for (const key of ["gen", "prefill", "combined"] as const) {
    element(key + "-count").textContent = inventoryCount(knowledge?.counts?.[key], format, 0) ?? "—";
  }
  // Built from several messages, so no single language mark applies.
  element("runtime-state").removeAttribute("lang");
  element("runtime-state").textContent = t(inventory?.scope ?? "unknown") +
    (inventory?.truncated ? " — " + t("truncated") : "");
  paintRows("runtime", (inventory?.scope === "desktop_path_only" ? inventory.hints : [])
    .filter(hint => hint && Object.prototype.hasOwnProperty.call(runtimeNames, hint.runtime))
    .map(hint => {
      const found = hint.binary_found === true && (hint.presence === undefined || hint.presence === "found");
      const absent = hint.binary_found === false && inventory?.truncated === false &&
        (hint.presence === undefined || hint.presence === "not_observed");
      return [runtimeNames[hint.runtime], t(found ? "found" : absent ? "not_found" : "unknown"), found];
    }));
  paintHardware(format); paintCaches(); paintLocation(); paintGguf(); paintModels(); paintLearning(); paintComputeFiles(); paintFound();
  chatPresentation.setLanguage(language);
  if (element("needs-state").textContent !== t(needsState)) element("needs-state").textContent = t(needsState);
  paintGuide();
  paintResearch();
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
  clearReferenceResult();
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
    const interrupted = retryRecovery ?? (!referenceBusy ? runInWindow() : null);
    if (interrupted) void recoverReference(bridge, interrupted);
    const s = await bridge.invoke<Status>("application_status");
    if (s.schema !== "essential-status-v1" || typeof s.inference_enabled !== "boolean" || ![s.newer_data, s.licences].every(paths => Array.isArray(paths) && paths.every(path => typeof path === "string")) ||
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
      Array.isArray(value.contexts) && value.contexts.every(Number.isSafeInteger) &&
      Array.isArray(value.manual_minutes) && value.manual_minutes.length === 2 &&
      value.manual_minutes.every(Number.isSafeInteger) && typeof value.inference_enabled === "boolean");
    if (!referenceBusy) await readRemembered(false);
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
  const chosen = (event.target as HTMLSelectElement).value;
  language = isLanguage(chosen) ? chosen : "en";
  try {
    window.localStorage.setItem(languageKey, language);
    languageState = window.localStorage.getItem(languageKey) === language ? "language_saved" : "language_session_only";
  } catch { languageState = "language_session_only"; }
  paintLanguageMenu();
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
element("gguf-next").addEventListener("click", () => {
  const next = element("gguf-next") as HTMLButtonElement;
  if (!next.hidden && !next.disabled) focusMeasurementControl(nextMeasurementStep().control);
});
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
element("trust-revoke").addEventListener("click", () => { void revokeTrust(trustedCopy); });
element("reference-run").addEventListener("click", () => { void runReference("reference"); });
element("compare-run").addEventListener("click", () => { void runReference("compare"); });
element("cold-run").addEventListener("click", () => { void runReference("cold"); });
element("reference-context").addEventListener("change", event => { wantedContext = Number((event.target as HTMLSelectElement).value); clearReferenceResult(); paintReference(); });
element("settings-use").addEventListener("click", () => { void chooseSettings("save"); });
element("remembered-forget").addEventListener("click", () => { void readRemembered(true); });
element("settings-copy").addEventListener("click", () => { void chooseSettings("copy"); });
element("settings-reload").addEventListener("click", () => {
  if (chosen && (chosen.stale || chosen.unreadable) && canReadSettings()) {
    void readRemembered(false, chosen);
  }
});
element("settings-context").addEventListener("change", event => {
  const picker = event.target as HTMLSelectElement;
  const requested = Number(picker.value);
  // Keep the displayed choice selected until a fresh native view arrives.
  if (chosen) picker.value = String(chosen.context);
  void chooseSettings("show", requested);
});
element("settings-undo").addEventListener("click", () => { void chooseSettings("undo"); });
element("settings-use-context").addEventListener("click", () => {
  const size = offeredContext();
  if (size === null || !canReadSettings() || !measures()) return;
  const input = element("reference-context") as HTMLSelectElement;
  wantedContext = size;
  input.value = String(size);
  clearReferenceResult();
  paintReference();
  input.focus();
});
element("reference-use-estimate").addEventListener("click", () => {
  const minutes = retryEstimate();
  if (minutes === null || !canReadSettings() || !measures()) return;
  (element("reference-limit") as HTMLSelectElement).value = "manual";
  const input = element("reference-minutes") as HTMLInputElement;
  input.value = String(minutes);
  clearRetryEstimate();
  input.focus();
});
element("reference-limit").addEventListener("change", () => { clearRetryEstimate(); paintReferenceLimits(); });
element("reference-minutes").addEventListener("input", clearRetryEstimate);
element("reference-check").addEventListener("click", () => { void refresh(); });
element("reference-cancel").addEventListener("click", () => { void cancelReference(); });
element("inspect-models").addEventListener("click", () => { void inspectModels(); });
element("inspect-service").addEventListener("click", () => { void inspectModels(true); });
element("learn-local").addEventListener("click",()=>{void analyzeLearning();});
element("learn-gguf").addEventListener("click",()=>{void analyzeLearning(true);});
element("learning-execution").addEventListener("change",()=>{localLearning=null;learningState="unknown";paintLearning();});
for (const id of ["now", "participation", "delete-dialog"]) for (const press of ["click", "keydown"] as const)
  element(id).addEventListener(press, onlyDeliberate, true);
element("research-stop").addEventListener("click", stopResearch);
element("now-stop").addEventListener("click", stopResearch);
element("now-action").addEventListener("click", () => {
  const unreadable = research?.records.attempt;
  if (nowAction === "start") { if (!researchWaiting) changeResearch("start_research_session"); }
  else if (nowAction === "retry") void readResearch();
  else if (nowAction === "reset") changeResearch("disallow_research_tests");
  else if (nowAction === "delete-everything") askDeletion({what: "everything"});
  else if (nowAction === "delete-attempt" && unreadable) askDeletion({what: "attempt", ...unreadable});
  else showView("participation");
});
element("now-delete-all").addEventListener("click", () => askDeletion({what: "everything"}));
element("now-last-limits").addEventListener("click", () => showView("participation"));
document.addEventListener("visibilitychange", () => { if (document.hidden) watchResearch(); else void readResearch(); });
element("choices-reset").addEventListener("click", () => changeResearch("disallow_research_tests"));
element("membership").addEventListener("click", () =>
  changeResearch("set_research_membership", {joined: research?.choices.joined !== true}));
for (const name of ["rules", "sample"]) element(name + "-toggle").addEventListener("click", () => {
  element(name).hidden = !element(name).hidden;
  paintResearch();
});
element("tests-allow").addEventListener("change", event => {
  if ((event.target as HTMLInputElement).checked) { chooseTests({}); return; }
  if (draft) draft = {open: false, tests: {...draft.tests, kinds: []}};
  refuseTests();
});
element("tests-kinds").addEventListener("change", () => chooseTests({kinds:
  Array.from(element("tests-kinds").querySelectorAll<HTMLInputElement>("input:checked"), box => box.value)}));
element("tests-levels").addEventListener("change", event => {
  const level = research?.levels?.find(({name}) => name === (event.target as HTMLInputElement).value);
  if (level) chooseTests(limitsOf(level));
});
for (const name of limitNames) {
  const input = element(name) as HTMLInputElement;
  input.addEventListener("change", () => {
    if (input.checkValidity()) chooseTests({[name]: Number(input.value) * limitUnits[name]});
    else { researchMessage = [{key: "research_limit_invalid"}]; paintResearch(); }
  });
  input.addEventListener("blur", paintResearch);
}
element("sharing-ways").addEventListener("change", event =>
  changeResearch("set_research_sharing", {sharing: (event.target as HTMLInputElement).value}));
element("records-delete-unread").addEventListener("click", () => {
  if (research?.records.attempt) askDeletion({what: "attempt", ...research.records.attempt});
});
element("records-delete-all").addEventListener("click", () => askDeletion({what: "everything"}));
element("records-more").addEventListener("click", () => { void loadRecords(true); });
element("records-json-toggle").addEventListener("click", () => { void toggleJson(); });
element("delete-keep").addEventListener("click", () => { (element("delete-dialog") as HTMLDialogElement).close(); });
element("delete-confirm").addEventListener("click", () => { void deleteRecords(); });
paintLanguageMenu();
void refresh();
void readResearch();
void loadNeeds();
export {};
