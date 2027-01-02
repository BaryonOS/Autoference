// What the places Now and Participation show for each answer of the research
// service. No page, no command and no words here: only message keys. What the
// service leaves out stays unknown and never becomes a zero.
export interface Tests {
  kinds: string[]; minutes_per_day: number; memory_ceiling_bytes: number; memory_free_bytes: number;
}
type Limit = Exclude<keyof Tests, "kinds">;
type Limits = Omit<Tests, "kinds">;
export interface AttemptId { session: number; number: number }
export const outcomes = ["complete", "unmeasured", "failed", "stopped", "interrupted"] as const;
export interface ResearchState {
  available: boolean;
  /** Why not, when it is not the system. */
  unavailable?: "memory" | "readings";
  sharing_open: false;
  choices: {readable: boolean; newer?: boolean; joined?: boolean; sharing?: string; tests: Tests & {allowed?: boolean}};
  limits: Record<Limit, [number, number]>;
  levels?: ({name: string} & Limits)[];
  session: {state: "idle"} | {state: "running"; stopping: boolean; max_tests: number;
    test?: number; kind?: string; reason?: {key: string; value?: number}};
  today: {allowed_ms?: number; used_ms?: number};
  kinds: {kind: string; memory_bytes?: number; processor_limited?: boolean}[];
  records: {state: "ready" | "unavailable" | "attempt-unreadable"; newer?: boolean; attempt?: AttemptId}
    & Partial<Record<typeof outcomes[number], number>>;
  last?: {end: string; tests: number; saved?: boolean};
}
export interface Attempt extends AttemptId {
  day: string; outcome: string; cause?: string; readable: boolean; kind?: string | null; phases: {workload: string}[];
  /** Not there while the test runs. */
  contribution?: {text?: string; refused?: string};
}

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}
const count = (value: unknown): value is number => Number.isSafeInteger(value) && Number(value) >= 0;
const maybe = (value: unknown, valid: (value: unknown) => boolean): boolean => value === undefined || valid(value);
const text = (value: unknown): value is string => typeof value === "string";
const flag = (value: unknown): value is boolean => typeof value === "boolean";
const attemptId = (value: unknown): boolean => record(value) && count(value.session) && count(value.number);
export const limitNames: Limit[] = ["minutes_per_day", "memory_ceiling_bytes", "memory_free_bytes"];

export const levelNames = ["light", "middle", "much"];
export const limitsOf = ({minutes_per_day, memory_ceiling_bytes, memory_free_bytes}: Limits): Limits =>
  ({minutes_per_day, memory_ceiling_bytes, memory_free_bytes});
/** The level with exactly these limits; none when the person set own ones. */
export const levelOf = ({levels}: ResearchState, tests: Limits): string | undefined =>
  levels?.find(level => limitNames.every(name => level[name] === tests[name]))?.name;

export function parseResearchState(value: unknown): ResearchState | null {
  if (!record(value) || value.schema !== "essential-research-state-v1" || !flag(value.available) ||
      !maybe(value.unavailable, why => why === "memory" || why === "readings") ||
      value.sharing_open !== false) return null;
  const {choices, limits, levels, session, today, kinds, records, last} = value;
  if (!record(choices) || !flag(choices.readable) || !maybe(choices.newer, flag) || !maybe(choices.joined, flag) ||
      !maybe(choices.sharing, way => sharingWays.includes(way as SharingWay))) return null;
  const tests = choices.tests;
  if (!record(tests) || !maybe(tests.allowed, flag) || !Array.isArray(tests.kinds) || !tests.kinds.every(text) ||
      !record(limits)) return null;
  for (const name of limitNames) {
    const range = limits[name];
    if (!count(tests[name]) || !Array.isArray(range) || range.length !== 2 || !range.every(count)) return null;
  }
  if (!maybe(levels, known => Array.isArray(known) && known.length === levelNames.length && known.every((level, index) =>
      record(level) && level.name === levelNames[index] && limitNames.every(name => count(level[name]))))) return null;
  if (!record(session) || session.state !== "idle" && !(session.state === "running" && flag(session.stopping) &&
      count(session.max_tests) && maybe(session.test, count) && maybe(session.kind, text) &&
      maybe(session.reason, reason => record(reason) && text(reason.key)))) return null;
  if (!record(today) || !maybe(today.allowed_ms, count) || !maybe(today.used_ms, count) ||
      !Array.isArray(kinds) || !kinds.every(kind => record(kind) && text(kind.kind) &&
        maybe(kind.memory_bytes, count) && maybe(kind.processor_limited, flag))) return null;
  if (!record(records) || !maybe(records.newer, flag) || !["ready", "unavailable", "attempt-unreadable"].includes(String(records.state)) ||
      !outcomes.every(name => maybe(records[name], count)) ||
      records.state === "attempt-unreadable" && !attemptId(records.attempt)) return null;
  if (!maybe(last, end => record(end) && text(end.end) && count(end.tests) && maybe(end.saved, flag))) return null;
  return value as unknown as ResearchState;
}

/** Why nothing from a test would be shared. */
export const unshared = ["no-result", "own-limit", "other-version", "not-reviewed", "unclear"];
export function parseRecords(value: unknown): {records: Attempt[]; next?: AttemptId} | null {
  if (!record(value) || value.schema !== "essential-research-records-v1" || !Array.isArray(value.records) ||
      !maybe(value.next, attemptId)) return null;
  return value.records.every(item => attemptId(item) && text(item.day) && text(item.outcome) &&
    maybe(item.cause, text) && flag(item.readable) && Array.isArray(item.phases) &&
    item.phases.every((phase: unknown) => record(phase) && text(phase.workload)) &&
    (item.outcome === "running" ? item.contribution === undefined
      : record(item.contribution) && (text(item.contribution.text)
        ? item.contribution.refused === undefined : unshared.includes(String(item.contribution.refused)))))
    ? value as unknown as {records: Attempt[]; next?: AttemptId} : null;
}

// Several codes can have the same meaning for a person.
const same: Record<string, string> = {
  "invalid-candidates": "setup", "invalid-policy": "setup", plan: "setup", overlap: "setup", repetitions: "setup",
  "stale-or-future-reading": "no-reading", "missing-memory": "memory-reading", "invalid-memory": "memory-reading",
  "missing-cpu-temperature": "temperature-reading", "invalid-cpu-temperature": "temperature-reading",
  "missing-pressure": "pressure-reading", "invalid-pressure": "pressure-reading",
  "missing-swap": "swap-reading", "swap-counter-regression": "swap-reading",
};
const protections = ["no-reading", "memory-reading", "temperature-reading", "pressure-reading", "swap-reading",
  "memory-reserve", "cpu-temperature", "memory-pressure", "io-pressure", "swap-activity", "accelerator-unverified"];
const ends = ["finished", "runs-used", "time-used", "person", "cancelled", "not-recorded", "failed", "setup",
  ...protections, "controller-lost", "deadline", "protocol-fault", "unsupported", "over-ceiling", "allocation",
  "incorrect-output"];
const refusals = ["tests_unsupported", "session_running", "measurement_running", "session_unavailable", "tests_off",
  "no_time_left", "choice_invalid", "choices_unavailable", "records_unavailable", "record_unreadable",
  "records_empty", "sharing_closed", "research_unavailable"];
const kinds = ["cpu-integer", "cache-access", "memory-access", "office-layout", "browser-layout",
  "browser-image-decode", "development-compile-link", "everyday-beside-memory",
  "many-threads", "whole-memory"];
const own = (table: Record<string, string>, key: string): string =>
  Object.prototype.hasOwnProperty.call(table, key) ? table[key] : key;

/** Why a session or one test ended. */
export function endKey(code: string): string {
  const end = own(same, code);
  return "research_end_" + (ends.includes(end) ? end : "unknown");
}
export function refusalKey(reason: unknown): string {
  return "research_refused_" + (refusals.includes(reason as string) ? reason : "research_unavailable");
}
export const questionKey = (kind?: string): string =>
  "research_question_" + (kinds.includes(kind ?? "") ? kind : "unknown");
export const kindKey = (kind: string): string => kinds.includes(kind) ? "research_kind_" + kind : questionKey();
export function outcomeKey(attempt: Attempt): string {
  const known = [...outcomes, "running"].includes(attempt.outcome);
  return "research_outcome_" + (attempt.readable && known ? attempt.outcome : "unreadable");
}

const testsOn = (state: ResearchState): boolean =>
  state.choices.readable && state.choices.tests.allowed === true && state.choices.tests.kinds.length > 0;

/** With a reason this app can measure here, only not run tests. Without one it cannot measure on this system. */
export const linuxOnly = (state: ResearchState | null): boolean =>
  state?.available === false && state.unavailable === undefined;
const unavailableHeading = (state: ResearchState): string => linuxOnly(state) ? "linux_only" : "state_unavailable";
export const joinNotes = (state: ResearchState | null): string[] =>
  ["research_join_note", ...(state?.available === false ? ["research_join_idle"] : [])];
export const unavailableKey = (state: ResearchState): string =>
  state.unavailable === "memory" ? "research_unavailable_memory" : "research_unavailable_lead";

/** The line at the top of every place. Stop is there while a test runs, and when that is not known. */
export function topLine(state: ResearchState | null, failed: boolean): {key: string; stop: boolean} {
  const line = (name: string, stop = false) => ({key: "research_state_" + name, stop});
  if (!state) return line(failed ? "unread" : "loading", failed);
  if (state.session.state === "running") return line(state.session.stopping ? "stopping" : "running", true);
  if (!state.available) return {key: "research_" + unavailableHeading(state), stop: false};
  return line(testsOn(state) ? "resting" : "off");
}

export type Action = "start" | "choose" | "reset" | "limits" | "retry" | "delete-attempt" | "delete-everything";
export interface Work { heading: string; lead: string; note?: string; action?: Action; orDelete?: true }
/** The first block of Now: the test that runs, or what a person can do instead. Data of a newer version is not offered for deletion. */
export function workView(state: ResearchState | null, failed: boolean): Work {
  const key = (name: string) => "research_" + name;
  if (!state) return failed ? {heading: key("state_unread"), lead: key("unread_lead"), action: "retry"}
    : {heading: key("next"), lead: key("state_loading")};
  if (state.session.state === "running") return {heading: key("testing_now"),
    lead: state.session.test === undefined ? key("state_loading") : questionKey(state.session.kind)};
  if (!state.available) return {heading: key(unavailableHeading(state)),
    lead: linuxOnly(state) ? key("linux_only_lead") : unavailableKey(state)};
  if (state.choices.newer) return {heading: key("state_off"), lead: "newer_data"};
  if (!state.choices.readable) return {heading: key("state_off"), lead: key("choices_unread"), action: "reset"};
  const tests = state.choices.tests;
  const selected = state.kinds.filter(kind => tests.kinds.includes(kind.kind) && !kind.processor_limited);
  const action = !selected.length ? "choose" :
    selected.some(kind => (kind.memory_bytes ?? 0) <= tests.memory_ceiling_bytes) ? "start" : "limits";
  if (state.records.newer) return {heading: key("next"), lead: "newer_data"};
  if (state.records.state === "unavailable")
    return {heading: key("next"), lead: key("records_repair"),
      ...(testsOn(state) && leftToday(state) !== 0 ? {action, orDelete: true} : {action: "delete-everything"})};
  if (state.records.state === "attempt-unreadable")
    return {heading: key("next"), lead: key("record_unread"), action: "delete-attempt"};
  if (!testsOn(state)) return {heading: key("state_off"), lead: key("off_lead"), action: "choose"};
  if (leftToday(state) === 0) return {heading: key("next"), lead: refusalKey("no_time_left"), note: key("new_day"), action: "limits"};
  if (action !== "start") return {heading: key("next"), lead: key("state_unavailable"), action};
  return {heading: key("next"), lead: key("next_lead"), note: key("next_note"), action: "start"};
}

/** The service counts days in UTC. */
export const nextDay = (now: number): number => (Math.floor(now / 86400000) + 1) * 86400000;

/** Whether a press may start, join, leave, allow or delete. Stop never asks this. */
export const deliberate = (press: {detail: number; repeat?: boolean}, sinceChange: number): boolean =>
  press.detail <= 1 && !press.repeat && sinceChange >= 1000;

/** Nothing is allowed while tests are off, whatever level is on offer. */
export const allowedADay = (state: ResearchState): number | undefined =>
  state.choices.readable && !testsOn(state) ? 0 : state.today.allowed_ms;

/** Milliseconds, or undefined while either side is not known. */
export function leftToday({today}: ResearchState): number | undefined {
  return today.allowed_ms === undefined || today.used_ms === undefined ? undefined
    : Math.max(0, today.allowed_ms - today.used_ms);
}

export function whyKey(state: ResearchState): string {
  const reason = state.session.state === "running" ? state.session.reason : undefined;
  if (!reason || !["never-measured", "high-spread", "replication"].includes(reason.key)) return "research_unknown_yet";
  return "research_reason_" + (reason.key === "replication" && reason.value === 0 ? "retry" : reason.key);
}

/** How the latest session ended; null while one runs or when this is not known. */
export function lastView(state: ResearchState | null): {protected: boolean; cut: boolean; end: string; tests: number; unsaved: boolean} | null {
  if (!state?.last || state.session.state === "running") return null;
  const {end, tests, saved} = state.last;
  const safety = protections.includes(own(same, end));
  return {protected: safety, cut: safety && tests > 0, end: endKey(end), tests, unsaved: saved === false};
}

/** What the person is choosing. Nothing can be stored without a kind of test. */
export interface Draft { open: boolean; tests: Tests }
export function draftOf({choices}: ResearchState, before: Draft | null): Draft {
  const {allowed, ...stored} = choices.tests;
  if (choices.readable && allowed === true) return {open: true, tests: stored};
  // Only a part that is open without a kind stays; kinds from before are not chosen again by the app.
  if (choices.readable && before?.open && !before.tests.kinds.length) return before;
  return {open: false, tests: {...stored, kinds: []}};
}

const sharingWays = ["automatic", "each-time", "none"] as const;
export type SharingWay = typeof sharingWays[number];
/** Three equal ways. Only keeping everything here can be chosen while sharing is closed. */
export function sharingView(state: ResearchState | null): {way: SharingWay; chosen: boolean; closed: boolean}[] {
  return sharingWays.map(way => ({way, chosen: state?.choices.readable === true && state.choices.sharing === way,
    closed: state?.choices.readable !== true || way !== "none"}));
}

export type Deletion = {what: "attempt"; session: number; number: number} | {what: "session"; session: number} | {what: "everything"};
type Named = string | {key: string};

// Some WebViews lack locale data for a listed language. Prefer the source
// language over the computer's default in that case.
export const researchLocales = (language: string): string[] => language === "en" ? ["en-GB"] : [language, "en-GB"];

/** A record stores a UTC calendar day. Invalid dates must not roll into a different day. */
export function utcDay(day: string): Date | null {
  const utc = new Date(day + "T00:00:00Z");
  return Number.isFinite(utc.getTime()) && utc.toISOString().slice(0, 10) === day ? utc : null;
}

export function recordDay(day: string, language: string): Named {
  const utc = utcDay(day);
  if (!utc) return {key: "unknown"};
  return utc.toLocaleDateString(researchLocales(language), {dateStyle: "medium", timeZone: "UTC"});
}

/** Names what is deleted. */
export function deletionParts(what: Deletion, language = "en"): Named[] {
  if (what.what === "everything") return [{key: "research_delete_everything"}];
  return [{key: "research_session"}, what.session.toLocaleString(researchLocales(language)),
    ...(what.what === "attempt" ? [{key: "research_test"}, what.number.toLocaleString(researchLocales(language))] : [])];
}
/** The service answers 0 when it replaced a file that it could not read. */
export const deletedParts = (what: Deletion, removed: number, language = "en"): Named[] =>
  what.what === "everything" && !removed ? [{key: "research_deleted_all"}] : [{key: "research_deleted"}, removed.toLocaleString(researchLocales(language))];
