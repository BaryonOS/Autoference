/** The last comparison, with what is saved for its model, AI software and context. */
export interface Chosen {
  context: number; better: number | null; saving: number; saved: string | null;
  /** Whether the saved setting is the one this comparison found. */
  current: boolean; unreadable: boolean;
  /** Other programs used the processor meanwhile. */
  busy: boolean;
}
const record = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

export function parseChosen(value: unknown): Chosen | null {
  if (!record(value) || value.schema !== "essential-chosen-settings-v1" || !record(value.comparison)) return null;
  const {better, context, settings} = value.comparison;
  const {chosen, flags, unreadable} = value;
  if (typeof context !== "number" || !Array.isArray(settings) || !(flags === null || typeof flags === "string") || typeof unreadable !== "boolean") return null;
  const busy = value.comparison.busy === true;
  if (better === null) return {context, busy, better: null, saving: 0, saved: flags, current: false, unreadable};
  if (!record(better) || typeof better.setting !== "number" || typeof better.least_saving !== "number") return null;
  const found: unknown = settings[better.setting];
  if (!record(found)) return null;
  return {context, busy, better: better.setting, saving: better.least_saving, saved: flags,
    current: flags !== null && JSON.stringify(found.threads) === JSON.stringify(chosen), unreadable};
}

/** What was found, and what is saved. An earlier saved setting is never called the faster one. */
export function chosenKeys(chosen: Chosen, failure: string | null): {found: string; saved: string | null} {
  return {found: chosen.better === null ? "compare_same" : "compare_better",
    saved: failure ?? (chosen.unreadable ? "settings_unreadable" : chosen.saved === null ? "settings_standard"
      : chosen.current ? "settings_saved" : null)};
}

/** The saved options, each with its own value. */
export function optionParts(flags: string | null): string[] {
  return flags === null ? [] : flags.split(/ (?=--)/);
}
