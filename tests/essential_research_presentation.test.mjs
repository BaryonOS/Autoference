import assert from "node:assert/strict";
import {readdirSync, readFileSync} from "node:fs";
import test from "node:test";
import {messages} from "../essential/frontend/messages.js";
import {allowedADay, deletedParts, deletionParts, deliberate, draftOf, endKey, joinNotes, kindKey, lastView, leftToday, levelOf, limitNames, limitsOf, linuxOnly, nextDay, recordDay, outcomeKey, parseRecords, parseResearchState,
  questionKey, refusalKey, sharingView, topLine, unavailableKey, unshared, whyKey, workView} from "../essential/frontend/research-presentation.js";

const read = path => readFileSync(new URL("../" + path, import.meta.url), "utf8").replaceAll("\r\n", "\n");
const page = read("essential/frontend/index.html");
const service = read("native/storage/src/research_service.rs").split("#[cfg(test)]")[0];
const store = read("native/storage/src/experiment_record.rs").split("#[cfg(test)]")[0];
const quoted = (source, pattern) => {
  const found = [...new Set([...source.matchAll(pattern)].map(match => match[1]))];
  assert.ok(found.length, `nothing matches ${pattern}`);
  return found;
};
const english = key => { assert.ok(messages.en[key], key); return key; };

const limits = {minutes_per_day: 10, memory_ceiling_bytes: 2 ** 28, memory_free_bytes: 2 ** 33};
/** The answer of a service that was never used, with changes per part. */
function answer({tests, choices, ...parts} = {}) {
  return {schema: "essential-research-state-v1", available: true, sharing_open: false,
    choices: {readable: true, tests: {kinds: [], ...limits, ...tests}, ...choices},
    limits: {minutes_per_day: [1, 1440], memory_ceiling_bytes: [2 ** 26, 2 ** 34], memory_free_bytes: [2 ** 33, 2 ** 40]},
    session: {state: "idle"}, today: {allowed_ms: 600000, used_ms: 0}, kinds: [{kind: "cpu-integer"}],
    records: {state: "ready", complete: 0, unmeasured: 0, failed: 0, stopped: 0, interrupted: 0}, ...parts};
}
const state = parts => { const parsed = parseResearchState(answer(parts)); assert.ok(parsed); return parsed; };
const allowed = {allowed: true, kinds: ["cpu-integer"]};
const running = {state: "running", stopping: false, max_tests: 64, test: 2, kind: "cpu-integer", reason: {key: "never-measured"}};

test("a level is chosen only when all its limits match, and incomplete levels are refused", () => {
  const level = (name, minutes_per_day) => ({name, minutes_per_day, memory_ceiling_bytes: 2 ** 28, memory_free_bytes: 2 ** 33});
  const levels = [level("light", 30), level("middle", 60), level("much", 180)], offered = state({levels});
  for (const {name, ...tests} of levels) {
    assert.equal(levelOf(offered, {kinds: ["cpu-integer"], ...tests}), name);
    assert.deepEqual(limitsOf({name, ...tests}), tests);
    for (const limit of limitNames) assert.equal(levelOf(offered, {...tests, [limit]: 7}), undefined);
    english(`research_level_${name}`);
    assert.match(page, new RegExp(`name="tests-level" value="${name}"`));
  }
  assert.equal(levelOf(state(), limits), undefined);
  for (const wrong of [[], levels.slice(1), [...levels].reverse(), [{...levels[0], memory_free_bytes: -1}, ...levels.slice(1)]]) {
    assert.equal(parseResearchState(answer({levels: wrong})), null);
  }
  assert.deepEqual(quoted(read("native/storage/src/research_choices.rs"), /\("(light|middle|much)", \d/g), levels.map(({name}) => name));
});

test("nothing is chosen beforehand", () => {
  const fresh = state();
  assert.deepEqual(draftOf(fresh, null), {open: false, tests: {kinds: [], ...limits}});
  assert.ok(sharingView(fresh).every(option => !option.chosen));
  assert.equal(workView(fresh, false).action, "choose");
  assert.doesNotMatch(page, /<input[^>]*\schecked/);
  // Kinds that are still stored from before the tests were switched off.
  assert.deepEqual(draftOf(state({tests: {allowed: false, kinds: ["cpu-integer"]}}), null).tests.kinds, []);
});
test("the three choices do not follow from each other", () => {
  const joined = state({choices: {joined: true}}), testing = state({tests: allowed});
  assert.equal(draftOf(joined, null).open, false);
  assert.equal(workView(joined, false).action, "choose");
  assert.equal(workView(testing, false).action, "start");
  assert.ok(sharingView(joined).every(option => !option.chosen));
  // Leaving clears only the way of sharing.
  const before = state({choices: {joined: true, sharing: "none"}, tests: allowed});
  const after = state({choices: {joined: false}, tests: allowed});
  for (const view of [s => draftOf(s, null), s => workView(s, false), s => topLine(s, false), s => s.records])
    assert.deepEqual(view(after), view(before));
  assert.match(messages.en.research_leave_note, /^Only sharing stops\./);
});
test("sharing is closed: three equal ways, and only nothing can be chosen", () => {
  for (const choices of [{}, {joined: true}, {joined: false}]) {
    assert.deepEqual(sharingView(state({choices})).map(option => [option.way, option.closed]),
      [["automatic", true], ["each-time", true], ["none", false]]);
  }
  assert.equal(parseResearchState({...answer(), sharing_open: true}), null);
  assert.deepEqual(sharingView(state({choices: {sharing: "none"}})).map(option => option.chosen), [false, false, true]);
  assert.match(page, /aria-describedby="sharing-closed sharing-unchosen"/);
});
test("a computer without tests gives its own reason", () => {
  assert.equal(unavailableKey(state({available: false})), english("research_unavailable_lead"));
  assert.equal(unavailableKey(state({available: false, unavailable: "memory"})), english("research_unavailable_memory"));
  assert.equal(parseResearchState(answer({unavailable: "weather"})), null);
  const elsewhere = state({available: false}), small = state({available: false, unavailable: "memory"});
  assert.deepEqual([null, state(), small, elsewhere].map(linuxOnly), [false, false, false, true]);
  assert.deepEqual(workView(elsewhere, false), {heading: english("research_linux_only"), lead: english("research_linux_only_lead")});
  assert.deepEqual(workView(small, false), {heading: english("research_state_unavailable"), lead: "research_unavailable_memory"});
  assert.equal(topLine(small, false).key, "research_state_unavailable");
  const windows = state({available: false, unavailable: "readings"});
  assert.deepEqual(workView(windows, false), {heading: english("research_state_unavailable"), lead: english("research_unavailable_lead")});
  for (const known of [null, state()]) assert.deepEqual(joinNotes(known), ["research_join_note"]);
  for (const without of [small, elsewhere]) assert.deepEqual(joinNotes(without), ["research_join_note", english("research_join_idle")]);
});
test("what is not known is not zero", () => {
  assert.equal(leftToday(state({today: {allowed_ms: 600000}})), undefined);
  assert.equal(leftToday(state({today: {used_ms: 5}})), undefined);
  assert.equal(leftToday(state({today: {allowed_ms: 5, used_ms: 9}})), 0);
  assert.equal(allowedADay(state({tests: allowed})), 600000);
  for (const off of [{}, {allowed: false, kinds: ["cpu-integer"]}, {allowed: true}]) assert.equal(allowedADay(state({tests: off})), 0);
  assert.equal(allowedADay(state({choices: {readable: false}, today: {}})), undefined);
  assert.equal(state({records: {state: "unavailable"}}).records.complete, undefined);
  assert.equal(parseResearchState(answer({today: {used_ms: null}})), null);
  assert.equal(lastView(state()), null);
  assert.equal(lastView(state({last: {end: "memory-reserve", tests: 0}})).unsaved, false);
  assert.equal(lastView(state({last: {end: "not-recorded", tests: 1, saved: false}})).unsaved, true);
  assert.equal(whyKey(state({session: {state: "running", stopping: false, max_tests: 64}})), "research_unknown_yet");
});
test("stop is on every place while a test runs, and the state says so", () => {
  assert.deepEqual(topLine(state({session: running}), false), {key: "research_state_running", stop: true});
  assert.deepEqual(topLine(state({session: {...running, stopping: true}}), false), {key: "research_state_stopping", stop: true});
  // Also when the last question to the service failed.
  assert.equal(topLine(state({session: running}), true).stop, true);
  for (const [parts, key] of [[{}, "off"], [{tests: allowed}, "resting"], [{available: false}, "linux_only"]])
    assert.deepEqual(topLine(state(parts), false), {key: "research_" + (key === "linux_only" ? "" : "state_") + key, stop: false});
  assert.deepEqual(topLine(null, false), {key: "research_state_loading", stop: false});
  // Tests can run while their state cannot be read.
  assert.deepEqual(topLine(null, true), {key: "research_state_unread", stop: true});
  assert.match(page.split('<div class="workspace">')[0], /<button id="research-stop"/);
});
test("each state offers what is possible, and a start only when nothing refuses it", () => {
  const action = (parts, failed = false) => workView(parts && state({tests: allowed, ...parts}), failed).action;
  assert.equal(action({}), "start");
  assert.equal(action({session: running}), undefined);
  assert.equal(action({available: false}), undefined);
  assert.equal(action({choices: {readable: false}}), "reset");
  // Starting can repair the records; deleting them comes second.
  const damaged = parts => { const {action, orDelete} = workView(state({records: {state: "unavailable"}, ...parts}), false); return [action, orDelete]; };
  assert.deepEqual(damaged({tests: allowed}), ["start", true]);
  assert.deepEqual(damaged({}), ["delete-everything", undefined]);
  assert.deepEqual(damaged({tests: allowed, today: {allowed_ms: 5, used_ms: 5}}), ["delete-everything", undefined]);
  // Of a newer version nothing is offered for deletion; readable data stays as usable as before.
  for (const parts of [{records: {state: "unavailable"}}, {choices: {readable: false}}])
    assert.deepEqual(workView(state({tests: allowed, ...parts}), false, true), {heading: "research_state_off", lead: english("newer_data")});
  assert.deepEqual(workView(state({tests: allowed}), false, true), workView(state({tests: allowed}), false));
  assert.equal(action({records: {state: "attempt-unreadable", attempt: {session: 1, number: 2}}}), "delete-attempt");
  assert.equal(action({today: {allowed_ms: 5, used_ms: 5}}), "limits");
  assert.equal(action(null, true), "retry");
  assert.equal(action(null), undefined);
  assert.equal(parseResearchState(answer({records: {state: "attempt-unreadable"}})), null);
});
test("Start needs a selected test that fits both processors and the memory ceiling", () => {
  const many = {kind: "many-threads", processor_limited: true};
  const whole = {kind: "whole-memory", memory_bytes: 777 * 2 ** 20};
  const kinds = [many, whole, {kind: "cpu-integer"}];
  const tests = {allowed: true, kinds: [many.kind, whole.kind]};
  const action = parts => workView(state({kinds, tests, ...parts}), false).action;
  assert.equal(action({}), "limits");
  assert.equal(action({tests: {...tests, memory_ceiling_bytes: whole.memory_bytes - 1}}), "limits");
  assert.equal(action({tests: {...tests, memory_ceiling_bytes: whole.memory_bytes}}), "start");
  assert.equal(action({tests: {...tests, kinds: [many.kind]}}), "choose");
  assert.equal(action({kinds: [{kind: many.kind}, whole]}), "start");
  assert.equal(action({tests: {...tests, kinds: [many.kind, "cpu-integer"]}}), "start");
  assert.equal(action({records: {state: "unavailable"}}), "limits");
  assert.equal(action({session: running}), undefined);
  assert.equal(parseResearchState(answer({kinds: [{...many, processor_limited: "yes"}]})), null);
});

test("only a deliberate press acts", () => {
  assert.equal(deliberate({detail: 1}, 1000), true);
  assert.equal(deliberate({detail: 0, repeat: false}, Infinity), true);
  for (const [press, since] of [[{detail: 1}, 999], [{detail: 2}, Infinity], [{detail: 0, repeat: true}, Infinity]])
    assert.equal(deliberate(press, since), false);
});
test("a new day starts at midnight UTC", () => {
  assert.equal(nextDay(Date.UTC(2026, 11, 23, 23, 59, 59, 999)), Date.UTC(2026, 11, 24));
  assert.equal(nextDay(Date.UTC(2026, 11, 24)), Date.UTC(2026, 11, 25));
  assert.equal(workView(state({tests: allowed, today: {allowed_ms: 5, used_ms: 5}}), false).note, english("research_new_day"));
});
test("no earlier choice of kinds comes back", () => {
  const before = {open: true, tests: {kinds: ["cpu-integer"], ...limits}}, off = {open: false, tests: {kinds: [], ...limits}};
  assert.deepEqual(draftOf(state({tests: {allowed: false, kinds: ["cpu-integer"]}}), before), off);
  assert.deepEqual(draftOf(state({choices: {readable: false}}), before), off);
  // The part that was just opened stays open until a kind is chosen.
  const empty = {open: true, tests: {kinds: [], ...limits}};
  assert.deepEqual(draftOf(state(), empty), empty);
  assert.deepEqual(draftOf(state({choices: {readable: false}}), empty), off);
});
test("unreadable choices count as off", () => {
  const damaged = state({choices: {readable: false, joined: true, sharing: "none"}, tests: allowed, today: {}});
  assert.equal(draftOf(damaged, null).open, false);
  assert.equal(topLine(damaged, false).key, "research_state_off");
  assert.ok(sharingView(damaged).every(option => option.closed && !option.chosen));
});
test("every refusal of the service has its own sentence", () => {
  const codes = quoted(service, /(?:Err\(|ok_or\(|\|_\| )"([a-z_]+)"/g);
  assert.ok(codes.length >= 11, codes.join());
  for (const code of [...codes, "measurement_running"]) assert.equal(english(refusalKey(code)), "research_refused_" + code);
  assert.equal(english(refusalKey(new Error("x"))), "research_refused_research_unavailable");
});
test("every end and every cause of the service has a sentence", () => {
  const keys = store.slice(store.indexOf("fn outcome_keys"), store.indexOf("fn known_keys"));
  const codes = [...quoted(keys, /=> "([a-z-]+)"/g), ...quoted(service, /=> \("([a-z-]+)", false\)/g)];
  assert.ok(codes.length >= 35, codes.join());
  for (const code of ["not-recorded", "failed"]) assert.ok(codes.includes(code), code);
  for (const code of codes) assert.notEqual(english(endKey(code)), "research_end_unknown", code);
  for (const code of ["later-version", "toString"]) assert.equal(english(endKey(code)), "research_end_unknown");
  const guards = quoted(store.slice(store.indexOf("fn guard_key"), store.indexOf("fn known_keys")), /=> "([a-z-]+)"/g);
  for (const code of guards.filter(code => code !== "invalid-policy"))
    assert.equal(lastView(state({last: {end: code, tests: 1, saved: true}})).protected, true, code);
  for (const [tests, cut] of [[0, false], [1, true]]) assert.equal(lastView(state({last: {end: "no-reading", tests}})).cut, cut);
  for (const code of ["person", "finished", "time-used"])
    assert.equal(lastView(state({last: {end: code, tests: 1, saved: true}})).protected, false, code);
  assert.equal(lastView(state({session: running, last: {end: "person", tests: 1}})), null);
});
test("every reason and every kind of work has words", () => {
  for (const [reason, key] of [[{key: "never-measured"}, "never-measured"], [{key: "high-spread", value: .4}, "high-spread"],
    [{key: "replication", value: 1}, "replication"], [{key: "replication", value: 0}, "retry"]])
    assert.equal(english(whyKey(state({session: {...running, reason}}))), "research_reason_" + key);
  const list = read("native/core/src/workload/reviewed.rs");
  const reviewed = list.match(/pub const KINDS[^=]*=\s*\[([^\]]+)\]/)[1];
  const ids = read("native/core/src/workload/identity.rs");
  const kinds = quoted(reviewed, /Workload::(\w+)/g).map(name => ids.match(`Workload::${name} => "([a-z-]+)"`)[1])
    .concat(quoted(list, /Self::\w+ => Some\("([a-z-]+)"\)/g));
  assert.equal(kinds.length, reviewed.match(/Kind::/g).length);
  for (const kind of kinds) {
    assert.equal(english(questionKey(kind)), "research_question_" + kind);
    assert.equal(english(kindKey(kind)), "research_kind_" + kind);
  }
  assert.equal(english(questionKey("later-kind")), "research_question_unknown");
});
test("history keeps the UTC calendar day and names the same record in the selected language", () => {
  assert.equal(recordDay("2024-02-29", "en"), "29 Feb 2024");
  assert.equal(recordDay("2024-02-29", "zz"), "29 Feb 2024");
  assert.equal(recordDay("2024-02-29", "nl"), "29 feb 2024");
  for (const invalid of ["2023-02-29", "2024-04-31", "2024-00-01", "2024-3-9", "", "2024-01-01T22:00:00Z"])
    assert.deepEqual(recordDay(invalid, "de"), {key: english("unknown")});
  const target = Object.freeze({what: "attempt", session: 12345, number: 6789});
  assert.deepEqual(deletionParts(target, "nl"), [{key: "research_session"}, "12.345", {key: "research_test"}, "6.789"]);
  assert.deepEqual(deletionParts(target, "en"), [{key: "research_session"}, "12,345", {key: "research_test"}, "6,789"]);
  assert.deepEqual(deletedParts(target, 12345, "de"), [{key: "research_deleted"}, "12.345"]);
});

test("records keep their outcome, and a deletion names what goes", () => {
  const attempt = {session: 3, number: 2, day: "2026-12-23", outcome: "stopped", cause: "person", readable: true, phases: [{workload: "cpu-integer"}],
  contribution: {refused: "no-result"}};
  assert.equal(parseRecords({schema: "essential-research-records-v1", records: [attempt]}).records.length, 1);
  assert.equal(parseRecords({schema: "essential-research-records-v1", records: [{...attempt, session: "3"}]}), null);
  const shared = contribution => parseRecords({schema: "essential-research-records-v1", records: [{...attempt, contribution}]});
  assert.equal(shared({text: "{}"}).records[0].contribution.text, "{}");
  for (const wrong of [undefined, null, {}, {text: 1}, {refused: "new"}, {text: "{}", refused: "unclear"}]) assert.equal(shared(wrong), null);
  const running = {...attempt, outcome: "running", contribution: undefined};
  const listed = item => parseRecords({schema: "essential-research-records-v1", records: [item]});
  assert.equal(listed(running).records.length, 1);
  assert.equal(listed({...running, contribution: {refused: "no-result"}}), null);
  for (const outcome of ["complete", "unmeasured", "failed", "stopped", "interrupted", "running"])
    assert.equal(english(outcomeKey({...attempt, outcome})), "research_outcome_" + outcome);
  assert.equal(english(outcomeKey({...attempt, readable: false})), "research_outcome_unreadable");
  assert.deepEqual(deletionParts({what: "attempt", session: 3, number: 2}),
    [{key: "research_session"}, "3", {key: "research_test"}, "2"]);
  assert.deepEqual(deletionParts({what: "session", session: 3}), [{key: "research_session"}, "3"]);
  assert.deepEqual(deletionParts({what: "everything"}), [{key: "research_delete_everything"}]);
  assert.match(messages.en.research_delete_note, /cannot be undone/);
  assert.deepEqual(deletedParts({what: "session", session: 3}, 2), [{key: english("research_deleted")}, "2"]);
  assert.deepEqual(deletedParts({what: "everything"}, 0), [{key: english("research_deleted_all")}]);
});

test("every symbol in the page has a rule and a plain drawing, and none is unused", () => {
  const folder = "essential/frontend/assets/signs/";
  const rules = new Map([...read("essential/frontend/style.css")
    .matchAll(/\[data-sign="([a-z-]+)"\] \{ --sign: url\("assets\/signs\/([a-z-]+\.svg)"\); \}/g)].map(([, sign, file]) => [sign, file]));
  const kinds = [...read("native/core/src/workload/reviewed.rs").match(/pub const KINDS[^=]*=\s*\[([^\]]+)\]/)[1].matchAll(/Workload::(\w+)/g)]
    .map(([, name]) => "kind" + name.replace(/[A-Z]/g, letter => "-" + letter.toLowerCase()));
  assert.equal(kinds.length, 7, "kinds of one workload; the others have no symbol of their own");
  const used = new Set([...page.matchAll(/data-sign="([^"]+)"/g)].map(([, sign]) => sign).concat(kinds));
  assert.deepEqual([...rules.keys()].sort(), [...used].sort());
  const files = readdirSync(new URL("../" + folder, import.meta.url));
  assert.deepEqual(files.sort(), [...new Set(rules.values())].sort());
  for (const file of files) assert.match(read(folder + file),
    /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 24 24"[^<>]*>\s*(<(path|circle|rect|ellipse|line)( [a-z0-9-]+="[^"<>&]*")+\s*\/>\s*)+<\/svg>\s*$/, file);
  assert.match(read("essential/frontend/style.css"), /^\[data-sign\]::before \{[^}]*mask: var\(--sign\)/m);
  assert.match(read("essential/frontend-src/app.ts"), /label\.dataset\.sign = "kind-" \+ kind;/);
});

test("Now is the first place and keeps the guide and the limits of this build", () => {
  const first = page.match(/<button type="button" data-view="([a-z]+)" aria-current="page"/)[1];
  assert.equal(first, "now");
  assert.match(read("essential/frontend-src/app.ts"), /let view: View = "now";/);
  assert.deepEqual([...page.matchAll(/<section id="([a-z]+)" data-panel (?!hidden)/g)].map(([, id]) => id), ["now"]);
  const now = page.slice(page.indexOf('<section id="now"'), page.indexOf('<section id="participation"'));
  for (const kept of ['id="guide-next"', 'id="guide-goal-state"', 'id="guide-device-state"', 'id="guide-ai-state"',
    'data-i18n="boundary"', 'data-i18n="research_purpose"']) assert.ok(now.includes(kept), kept);
});
test("the page knows every reason why nothing would be shared", () => {
  const reasons = read("native/storage/src/contribution.rs").match(/pub fn key\(self\)[^]*?\n    }\n/)[0];
  assert.deepEqual(quoted(reasons, /=> "([^"]+)"/g).sort(), [...unshared].sort());
  for (const reason of unshared) english("research_contribution_" + reason);
});
test("the version in a contribution is the version of the app", () => {
  const version = path => read(path).match(/^version = "([^"]+)"/m)[1];
  assert.equal(version("native/core/Cargo.toml"), version("essential/src-tauri/Cargo.toml"));
  assert.equal(version("native/core/Cargo.toml"), JSON.parse(read("essential/src-tauri/tauri.conf.json")).version);
});
