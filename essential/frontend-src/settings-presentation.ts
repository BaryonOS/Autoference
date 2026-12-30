import {researchLocales} from "./research-presentation.js";

/** The last comparison, with what is saved for its model, AI software and context. */
export interface Chosen {
  context: number; better: number | null; saving: number; saved: string | null;
  viewId: number | null;
  stale?: boolean;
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
  const {chosen, flags, unreadable, view_id} = value;
  const viewId = typeof view_id === "number" && Number.isInteger(view_id) && view_id > 0 && view_id <= 0xffffffff ? view_id : null;
  if (typeof context !== "number" || !Array.isArray(settings) || !(flags === null || typeof flags === "string" && flags.trim().length > 0) || typeof unreadable !== "boolean") return null;
  const {model_sha256, runtime_identity} = value.comparison;
  const digest = (id: unknown) => typeof id === "string" && /^[0-9a-f]{64}$/i.test(id);
  // Model and runtime are exact SQLite keys, including case.
  const copyIdentity = digest(model_sha256) && digest(runtime_identity) && value.hardware_changed === false &&
    Array.isArray(chosen) && chosen.length === 2 && chosen.every(n => Number.isSafeInteger(n) && n > 0) &&
    typeof value.chosen_card === "boolean" && !unreadable && flags !== null
    ? JSON.stringify([model_sha256, runtime_identity, context, chosen, value.chosen_card]) : null;
  const busy = value.comparison.busy === true;
  const cardRefused = typeof value.comparison.card_refused === "string";
  const hardwareChanged = value.hardware_changed === true;
  const recalled = value.comparison.recalled === true;
  const undoSkipped = value.undo_skipped === true;
  if (better === null) return {context, viewId, copyIdentity, undoSkipped, busy, card: false, cardRefused, better: null, saving: 0, saved: flags,
    hardwareChanged, current: !hardwareChanged && recalled && flags !== null, canSave: false, unreadable, recalled};
  if (!record(better) || typeof better.setting !== "number" || typeof better.least_saving !== "number") return null;
  const found: unknown = settings[better.setting];
  if (!record(found)) return null;
  const card = found.card === true;
  const current = !hardwareChanged && flags !== null && JSON.stringify(found.threads) === JSON.stringify(chosen) && card === (value.chosen_card === true);
  return {context, viewId, copyIdentity, undoSkipped, busy, card, cardRefused, recalled, better: better.setting, saving: better.least_saving, saved: flags,
    current, hardwareChanged, canSave: viewId !== null && !hardwareChanged && value.can_save === true && !unreadable && !current && !recalled, unreadable};
}

/** A re-read must establish a new, readable native view before enabling changes. */
export function reloadedChoice(before: Chosen, value: unknown): Chosen | null {
  const next = parseChosen(value);
  return next && !next.unreadable && next.viewId !== null && next.viewId !== before.viewId ? next : null;
}

/** A refused save or copy leaves the prior choice available for native undo validation. */
export function changedChoice(before: Chosen, action: "copy" | "save" | "undo" | "invalid"): Chosen {
  return {...before, viewId: action === "save" || action === "copy" ? before.viewId : null, stale: true, canSave: false, current: false};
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
  if (chosen.recalled) return {found: chosen.saved ? "settings_recalled" : "settings_standard", saved: failure};
  return {found: chosen.better === null ? "compare_same" : "compare_better",
    saved: failure ?? (chosen.unreadable ? "settings_unreadable" : chosen.saved === null ? "settings_standard"
      : chosen.current ? "settings_saved" : "settings_recalled")};
}

/** What to know beside the result. */
export function chosenNotes(chosen: Chosen | null): string[] {
  if (chosen?.stale) return [];
  return [...(chosen?.undoSkipped ? ["settings_undo_skipped"] : []), ...(chosen?.hardwareChanged ? ["reference_changed"] : []), ...(chosen?.card ? ["compare_card"] : []), ...(chosen?.cardRefused ? ["compare_card_refused"] : []), ...(chosen?.busy ? ["compare_busy"] : [])];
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
