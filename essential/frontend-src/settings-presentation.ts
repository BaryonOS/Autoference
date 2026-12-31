import {researchLocales} from "./research-presentation.js";

interface Profile extends Setting {
  label: "settings_saved_profile" | "settings_faster_profile" | "settings_undo_profile";
  context?: number;
}
interface Setting {
  generation: number;
  prompt: number;
  card: boolean;
}

// Native Threads are ordered as generation, prompt. Never parse command-line flags for display.
function setting(threads: unknown, card: unknown): Setting | null {
  if (typeof card !== "boolean" || !Array.isArray(threads) || threads.length !== 2 ||
      !threads.every(n => Number.isInteger(n) && n > 0 && n <= 0xffffffff)) return null;
  return {generation: threads[0], prompt: threads[1], card};
}

function profile(label: Profile["label"], threads: unknown, card: unknown): Profile | null {
  const values = setting(threads, card);
  return values && {label, ...values};
}

function sameSetting(a: Setting | null, b: Setting): boolean {
  return a?.generation === b.generation && a.prompt === b.prompt && a.card === b.card;
}

interface Measured extends Setting {
  saved: boolean;
  seconds: [number, number][];
}

// Only the native replay can attest that all rounds belong to this comparison.
// Display the original pairs in order, never infer a winner from rounded times.
function measuredTimes(settings: unknown[], rounds: unknown, saved: Profile | null): Measured[] {
  if (!positiveInteger(rounds)) return [];
  const rows: Measured[] = [];
  for (const row of settings) {
    if (!record(row) || !Array.isArray(row.seconds) || row.seconds.length !== rounds) return [];
    const values = setting(row.threads, row.card === undefined ? false : row.card);
    if (!values) return [];
    const seconds: [number, number][] = [];
    for (const pair of row.seconds) {
      if (!Array.isArray(pair) || pair.length !== 2 || !pair.every(n => Number.isFinite(n) && n > 0)) return [];
      seconds.push([pair[0], pair[1]]);
    }
    rows.push({...values, saved: sameSetting(saved, values), seconds});
  }
  return rows;
}

/** The last comparison, with what is saved for its model, AI software and context. */
export interface Chosen {
  context: number; better: number | null; saving: number; saved: string | null;
  viewId: number | null;
  contexts: number[];
  measuredContext?: number;
  profiles: Profile[];
  timings: Measured[];
  stale?: boolean;
  savedSaving?: number;
  keepSaved?: boolean;
  undoStandard?: boolean;
  undoSkipped: boolean;
  copyIdentity: string | null;
  /** Whether the saved setting is the one this comparison found, or was recalled. */
  current: boolean; hardwareChanged: boolean; canSave: boolean; unreadable: boolean;
  /** Other programs used the processor meanwhile. */
  busy: boolean;
  /** Whether the faster setting uses the graphics card, and whether a card was found but could not be used. */
  card: boolean; cardRefused: boolean;
  /** Saved earlier; its comparison is no longer held. */
  recalled: boolean;
}
const record = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

export function parseChosen(value: unknown): Chosen | null {
  if (!record(value) || value.schema !== "essential-chosen-settings-v1" || !record(value.comparison)) return null;
  const {better, context, settings} = value.comparison;
  const {unreadable, view_id} = value;
  // A failed read cannot establish a saved profile, even if an old payload remains.
  const flags = unreadable ? null : value.flags;
  const chosen = unreadable ? null : value.chosen;
  const viewId = typeof view_id === "number" && Number.isInteger(view_id) && view_id > 0 && view_id <= 0xffffffff ? view_id : null;
  if (typeof context !== "number" || !Array.isArray(settings) || !(flags === null || typeof flags === "string" && flags.trim().length > 0) || typeof unreadable !== "boolean") return null;
  const {model_sha256, runtime_identity} = value.comparison;
  const digest = (id: unknown) => typeof id === "string" && /^[0-9a-f]{64}$/i.test(id);
  const saved = flags !== null ? profile("settings_saved_profile", chosen, value.chosen_card) : null;
  if (flags !== null ? !saved : chosen != null) return null;
  const available = value.available_contexts;
  const contexts: number[] = !unreadable && viewId !== null && Array.isArray(available) &&
    available.every((n, i) => positiveInteger(n) && n <= 0xffffffff && (!i || n > available[i - 1])) ? available : [];
  const measuredContext = typeof value.measured_context === "number" && contexts.includes(value.measured_context)
    ? value.measured_context : undefined;
  const profiles = saved ? [saved] : [];
  const preview = saved && viewId !== null ? value.undo_preview : null;
  let undoStandard = preview === "standard";
  if (record(preview)) {
    const previous = profile("settings_undo_profile", preview.threads, preview.card);
    if (previous && preview.context === undefined) profiles.push(previous);
    else if (previous && value.comparison.recalled === true && better === null &&
        positiveInteger(preview.context) && preview.context <= 0xffffffff && preview.context !== context) {
      undoStandard = true;
      profiles.push({...previous, context: preview.context});
    }
  }
  // Model and runtime are exact SQLite keys, including case.
  const copyIdentity = digest(model_sha256) && digest(runtime_identity) && value.hardware_changed === false &&
    saved !== null
    ? JSON.stringify([model_sha256, runtime_identity, context, chosen, value.chosen_card]) : null;
  const busy = value.comparison.busy === true;
  const cardRefused = typeof value.comparison.card_refused === "string";
  const hardwareChanged = value.hardware_changed === true;
  const recalled = value.comparison.recalled === true;
  const undoSkipped = value.undo_skipped === true;
  const timings = recalled || unreadable ? [] : measuredTimes(settings, value.measured_rounds, saved);
  if (better === null) return {context, contexts, measuredContext, viewId, profiles, timings, undoStandard, copyIdentity, undoSkipped, busy, card: false, cardRefused, better: null, saving: 0, saved: flags,
    hardwareChanged, current: !hardwareChanged && recalled && flags !== null, canSave: false, unreadable, recalled};
  if (!record(better) || typeof better.setting !== "number" || typeof better.least_saving !== "number" ||
      !(better.least_saving > 0 && better.least_saving <= 1)) return null;
  const found: unknown = settings[better.setting];
  if (!record(found)) return null;
  // Earlier CPU-only comparisons omitted the card field.
  const faster = profile("settings_faster_profile", found.threads, found.card === undefined ? false : found.card);
  if (!faster) return null;
  const {card} = faster;
  const same = sameSetting(saved, faster);
  if (!same) profiles.push(faster);
  const current = !hardwareChanged && same;
  const eligible = viewId !== null && !hardwareChanged && !unreadable && !current && !recalled;
  const canSave = eligible && value.can_save === true;
  const gain = value.saved_least_saving;
  const savedSaving = saved && canSave && typeof gain === "number" && gain > 0 && gain <= 1 ? gain : undefined;
  const keepSaved = saved !== null && eligible && value.can_save === false;
  return {context, contexts, measuredContext, viewId, profiles, timings, undoStandard, copyIdentity, undoSkipped, busy, card, cardRefused, recalled, better: better.setting, saving: better.least_saving, saved: flags,
    current, hardwareChanged, canSave, savedSaving, keepSaved, unreadable};
}

/** A re-read must establish a new, readable native view before enabling changes. */
export function reloadedChoice(before: Chosen, value: unknown): Chosen | null {
  const next = parseChosen(value);
  return next && !next.unreadable && next.viewId !== null && next.viewId !== before.viewId ? next : null;
}

/** A refused save or copy leaves the prior choice available for native undo validation. */
export function changedChoice(before: Chosen, action: "copy" | "save" | "undo" | "invalid"): Chosen {
  return {...before, contexts: [], measuredContext: undefined, profiles: [], timings: [], savedSaving: undefined, keepSaved: false, viewId: action === "save" || action === "copy" ? before.viewId : null, stale: true, canSave: false, current: false};
}

/** A new native check must still describe the options the person asked to copy. */
export function matchingOptions(before: Chosen, value: unknown): boolean {
  const fresh = parseChosen(value);
  return before.current && before.copyIdentity !== null && fresh?.current === true &&
    fresh.recalled === before.recalled && fresh.copyIdentity === before.copyIdentity && fresh.saved === before.saved;
}

/** What was found, and what is saved. An earlier saved setting is never called the faster one. */
export function chosenKeys(chosen: Chosen, failure: string | null): {found: string; saved: string | null} {
  if (chosen.stale) return {found: "settings_stale", saved: failure};
  if (chosen.recalled && chosen.unreadable) return {found: "settings_unreadable", saved: failure};
  if (chosen.recalled) return {found: chosen.saved ? "settings_recalled" : "settings_standard", saved: failure};
  return {found: chosen.better === null ? "compare_same" : "compare_better",
    saved: failure ?? (chosen.unreadable ? "settings_unreadable" : chosen.saved === null ? "settings_standard"
      : chosen.current ? "settings_saved" : "settings_recalled")};
}

/** What to know beside the result. */
export function chosenNotes(chosen: Chosen | null): string[] {
  if (chosen?.stale) return [];
  return [...(chosen?.undoSkipped ? ["settings_undo_skipped"] : []), ...(chosen?.undoStandard ? ["settings_undo_standard"] : []), ...(chosen?.keepSaved ? ["settings_keep_saved"] : []), ...(chosen?.hardwareChanged ? ["reference_changed"] : []), ...(chosen?.card ? ["compare_card"] : []), ...(chosen?.cardRefused ? ["compare_card_refused"] : []), ...(chosen?.busy ? ["compare_busy"] : [])];
}

/** The saved options, each with its own value. */
export function optionParts(flags: string | null): string[] {
  return flags === null ? [] : flags.split(/ (?=--)/);
}

const positiveInteger = (value: unknown): value is number =>
  typeof value === "number" && Number.isSafeInteger(value) && value > 0;

/** Approximate only a comparison with observed throughput, never extend its budget. */
export function remainingSeconds(done: number, planned: number, elapsedMs: number, limitMinutes: number): number | null {
  if (!positiveInteger(done) || !positiveInteger(planned) || done < 2 || done >= planned ||
      !Number.isFinite(elapsedMs) || elapsedMs <= 0 || !positiveInteger(limitMinutes)) return null;
  const remainingMs = elapsedMs / done * (planned - done);
  return elapsedMs + remainingMs <= limitMinutes * 60_000 ? Math.ceil(remainingMs / 1000) : null;
}

export function retryMinutes(done: unknown, planned: unknown, elapsedMs: number, limitMinutes: number, maxMinutes: number): number | null {
  if (!positiveInteger(done) || !positiveInteger(planned) || done > planned || !Number.isFinite(elapsedMs) ||
      elapsedMs <= 0 || !positiveInteger(limitMinutes) || !positiveInteger(maxMinutes)) return null;
  // Allow half as much again because the completed runs may have been the fastest.
  const needed = Math.ceil(elapsedMs * (planned / done) * 1.5 / 60_000);
  return needed > limitMinutes && needed <= maxMinutes ? needed : null;
}

function duration(value: number, unit: "second" | "minute", language: string): string {
  return new Intl.NumberFormat(researchLocales(language), {style: "unit", unit, unitDisplay: "long"}).format(value);
}

export function formatMinutes(minutes: number, language: string): string {
  return duration(minutes, "minute", language);
}

export function formatRemaining(seconds: number, language: string): string {
  const rounded = Math.ceil(seconds / 10) * 10;
  return rounded < 60 ? duration(rounded, "second", language) : formatMinutes(Math.ceil(rounded / 60), language);
}

// Allow for rounding in 1 - measured / baseline before truncating to whole percent.
export function minimumSaving(fraction: number): number {
  return Math.floor((fraction + Number.EPSILON) * 100) / 100;
}

/** Browsing never changes measurement inputs. Only offer an explicit, supported transfer. */
export function measurementContext(choice: Chosen | null, offered: number[], selected: number): number | null {
  return choice && !choice.stale && !choice.unreadable && choice.viewId !== null &&
    positiveInteger(choice.context) && choice.context !== selected && offered.includes(choice.context)
    ? choice.context : null;
}

/** Never present an older saved result as the comparison that just finished. */
export function completedComparison(value: unknown, context: number): Chosen | null {
  const result = parseChosen(value);
  return result && result.context === context && !result.recalled ? result : null;
}

// The native selection contains basenames only. An unusable label must
// not expose a path or prevent the user from forgetting the selection.
export function selectionName(name: string): string | null {
  return !name.trim() || /[\/\\\p{Cc}\p{Bidi_Control}]/u.test(name) ? null : name;
}

// The chosen size, or the largest offered one that the model declares. Unknown stays as chosen: the native check decides.
export function fittingContext(offered: number[], selected: number, declared: number | null): number {
  if (declared === null || selected <= declared) return selected;
  return Math.max(...offered.filter(size => size <= declared), offered[0] ?? selected);
}

const rateRange = (value: unknown): value is [number, number] => Array.isArray(value) && value.length === 2 &&
  value.every(rate => typeof rate === "number" && Number.isFinite(rate) && rate > 0) && value[0] <= value[1];
export type Rates = {generation: [number, number]; prefill: [number, number]};
export function parseRates(value: unknown): value is Rates {
  return record(value) && Object.keys(value).length === 2 && rateRange(value.generation) && rateRange(value.prefill);
}
// Tokens per second with an empty cache, from the lowest to the highest round of one measurement.
export function measuredRates(measurement: unknown): Rates | null {
  const spread = (key: string) => ["results", "cold", "metrics", key, "spread"]
    .reduce<unknown>((part, name) => record(part) ? part[name] : undefined, measurement);
  const rates = {generation: spread("gen"), prefill: spread("prefill")};
  return parseRates(rates) ? rates : null;
}

export type Speeds = {context: number; weaker: boolean; rates: Rates};
// The last single measurement as the app kept it. An older app keeps none.
export function parseSpeeds(value: unknown): Speeds | null {
  if (!record(value) || !Number.isSafeInteger(value.context) || typeof value.isolation_weaker !== "boolean") return null;
  const rates = {generation: value.generation, prefill: value.prefill};
  return parseRates(rates) ? {context: value.context as number, weaker: value.isolation_weaker, rates} : null;
}

export type TrustedCopy = {identity: string; backend: string; revision: string; day: string};
// A copy that cannot be shown must not hide that trust exists, so one bad row refuses the whole answer.
export function parseTrusted(value: unknown): TrustedCopy[] {
  if (!record(value) || value.schema !== "essential-trusted-runtimes-v1" || !Array.isArray(value.copies)) throw new Error("trusted copies");
  return value.copies.map((row: unknown) => {
    if (!Array.isArray(row) || row.length !== 4 || !row.every((cell): cell is string => typeof cell === "string") ||
        !/^[0-9a-f]{64}$/.test(row[0]!) || Number.isNaN(Date.parse(row[3]!))) throw new Error("trusted copies");
    return {identity: row[0]!, backend: row[1]!, revision: row[2]!, day: row[3]!};
  });
}

// Earlier v1 replies omit incomplete. A failed restore still has a saved
// selection to forget, even when it yielded no displayable files.
export function readSelection(value: unknown, forget: boolean) {
  if (!record(value) || value.schema !== "essential-remembered-choice-v1" || !Array.isArray(value.names) ||
      !value.names.every((name): name is string => typeof name === "string") ||
      ("incomplete" in value && typeof value.incomplete !== "boolean")) return null;
  const incomplete = value.incomplete === true;
  if (forget && (incomplete || value.names.length !== 0)) return null;
  return {names: value.names.map(selectionName), incomplete, settings: value.settings, trusted: value.trusted, speeds: value.speeds};
}
