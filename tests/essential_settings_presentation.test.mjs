import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import test from "node:test";
import {messages} from "../essential/frontend/messages.js";
import {changedChoice, chosenKeys, chosenNotes, completedComparison, formatMinutes, formatRemaining, matchingOptions, fittingContext, measuredRates, parseSpeeds, measurementContext, parseTrusted, readSelection, selectionName, minimumSaving, optionParts, parseChosen, reloadedChoice, remainingSeconds, retryMinutes} from "../essential/frontend/settings-presentation.js";

const settings = [[14, 28], [14, 14], [7, 28]].map(threads => ({threads, seconds: []}));
const answer = (better, chosen, extra = {}) => ({schema: "essential-chosen-settings-v1", comparison: {context: 8192, better, settings},
  view_id: 1, chosen, chosen_card: false, flags: chosen && "--threads", unreadable: false, ...extra});
const keys = (value, failure = null) => {
  const {found, saved} = chosenKeys(parseChosen(value), failure);
  for (const key of [found, saved]) assert.ok(key === null || messages.en[key], key);
  return [found, saved];
};
const faster = {setting: 1, least_saving: 0.12};

test("the panel calls a setting the faster one only when this comparison found it", () => {
  assert.deepEqual(keys(answer(faster, null)), ["compare_better", "settings_standard"]);
  assert.deepEqual(keys(answer(faster, [14, 14])), ["compare_better", "settings_saved"]);
  assert.deepEqual(keys(answer(faster, [7, 28])), ["compare_better", "settings_recalled"]);
  assert.deepEqual(keys(answer(null, [7, 28])), ["compare_same", "settings_recalled"]);
  assert.equal(parseChosen(answer(faster, [7, 28])).current, false);
});

test("only an eligible replacement can be saved, even when the standard was slower", () => {
  const prior = [7, 28];
  for (const can_save of [undefined, false, "true", 1]) {
    assert.equal(parseChosen(answer(faster, prior, {can_save})).canSave, false);
  }
  assert.equal(parseChosen(answer(faster, prior, {can_save: true})).canSave, true);
  assert.equal(parseChosen(answer(faster, null, {can_save: true})).canSave, true);
  assert.equal(parseChosen(answer(null, prior, {can_save: true})).canSave, false);
  assert.equal(parseChosen(answer(faster, null, {can_save: true, unreadable: true})).canSave, false);
  assert.equal(parseChosen(answer(faster, [14, 14], {can_save: true})).canSave, false);
});

test("only positive native u32 view IDs enable changes", () => {
  for (const view_id of [undefined, null, false, "1", 0, -1, 1.5, 0x100000000]) {
    const view = parseChosen(answer(faster, [7, 28], {can_save: true, view_id}));
    assert.equal(view.viewId, null);
    assert.equal(view.canSave, false);
  }
  assert.equal(parseChosen(answer(null, [7, 28], {view_id: 0xffffffff})).viewId, 0xffffffff);
});

test("show saved and faster thread counts by phase and device, without duplicate or stale profiles", () => {
  const prior = {label: "settings_saved_profile", generation: 7, prompt: 28, card: true};
  const winner = {label: "settings_faster_profile", generation: 14, prompt: 14, card: false};
  const view = parseChosen(answer(faster, [7, 28], {chosen_card: true}));
  assert.deepEqual(view.profiles, [prior, winner]);
  assert.deepEqual(changedChoice(view, "undo").profiles, []);
  assert.deepEqual(parseChosen(answer(faster, null)).profiles, [winner]);
  assert.deepEqual(parseChosen(answer(null, [7, 28], {chosen_card: true})).profiles, [prior]);
  assert.deepEqual(parseChosen(answer(faster, [14, 14])).profiles, [{...winner, label: prior.label}]);
  assert.equal(parseChosen(answer(faster, [14, 14], {chosen_card: true})).profiles.length, 2);
  assert.deepEqual(parseChosen(answer(null, null)).profiles, []);
});

test("unreadable storage preserves the measurement but never exposes residual options", () => {
  const dto = answer(faster, [14, 14], {unreadable: true, can_save: true, hardware_changed: false});
  Object.assign(dto.comparison, {model_sha256: "a".repeat(64), runtime_identity: "b".repeat(64)});
  const view = parseChosen(dto);
  assert.deepEqual(keys(dto), ["compare_better", "settings_unreadable"]);
  assert.deepEqual(view.profiles.map(row => row.label), ["settings_faster_profile"]);
  assert.equal(view.saved, null);
  assert.equal(view.copyIdentity, null);
  assert.equal(view.current, false);
  assert.equal(view.canSave, false);
  const recalled = answer(null, [14, 14], {unreadable: true});
  recalled.comparison.recalled = true;
  assert.deepEqual(keys(recalled), ["settings_unreadable", null]);
  assert.deepEqual(parseChosen(recalled).profiles, []);
});

test("profile data cannot come from command text or malformed native thread counts", () => {
  for (const pair of [[0, 2], [4], [-1, 3], [3, 5.2], [4, 2 ** 32], ["4", 2], [4, 2, 1]]) {
    assert.equal(parseChosen(answer(faster, pair)), null);
    const dto = answer(faster, null);
    dto.comparison.settings = [settings[0], {threads: pair}];
    assert.equal(parseChosen(dto), null);
  }
  assert.equal(parseChosen(answer(faster, null, {flags: "--threads 8"})), null);
  assert.equal(parseChosen(answer(faster, [4, 2], {chosen_card: "true"})), null);
});

test("only an eligible replacement has a separate saving against the saved profile", () => {
  const prior = [7, 28];
  const offer = {can_save: true, saved_least_saving: 0.075};
  const shown = parseChosen(answer(faster, prior, offer));
  assert.equal(shown.saving, 0.12);
  assert.equal(shown.savedSaving, 0.075);
  assert.equal(changedChoice(shown, "save").savedSaving, undefined);
  for (const fields of [{can_save: false}, {hardware_changed: true}, {unreadable: true}, {view_id: null}]) {
    assert.equal(parseChosen(answer(faster, prior, {...offer, ...fields})).savedSaving, undefined);
  }
  for (const chosen of [null, [14, 14]]) {
    assert.equal(parseChosen(answer(faster, chosen, offer)).savedSaving, undefined);
  }
  for (const gain of [-1, 0, "0.5", NaN, Infinity, 1.01]) {
    assert.equal(parseChosen(answer(faster, prior, {...offer, saved_least_saving: gain})).savedSaving, undefined);
    assert.equal(parseChosen(answer({...faster, least_saving: gain}, prior)), null);
  }
  const refused = parseChosen(answer(faster, prior, {can_save: false}));
  assert.deepEqual(chosenNotes(refused), ["settings_keep_saved"]);
  assert.deepEqual(chosenNotes(changedChoice(refused, "undo")), []);
  assert.deepEqual(chosenNotes(parseChosen(answer(faster, [14, 14], {can_save: false}))), []);
});

test("a hardware change keeps the saved choice available for undo but blocks promotion and copying", () => {
  const view = answer(faster, [14, 14], {hardware_changed: true, can_save: true});
  const chosen = parseChosen(view);
  assert.equal(chosen.canSave, false);
  assert.equal(chosen.saved, "--threads");
  assert.equal(chosen.current, false);
  assert.deepEqual(chosenNotes(chosen), ["reference_changed"]);
  assert.ok(messages.en.reference_changed);
  assert.equal(parseChosen({...view, chosen: null, flags: null}).canSave, false);
});

test("reload requires a readable fresh revision and replaces the previous choice", () => {
  const before = changedChoice(parseChosen(answer(faster, [14, 14])), "save");
  for (const value of [null, answer(faster, null), answer(faster, null, {view_id: 0}),
    answer(faster, null, {view_id: 2, unreadable: true})]) {
    assert.equal(reloadedChoice(before, value), null);
  }
  const fresh = reloadedChoice(before, answer(faster, null, {view_id: 2, can_save: true}));
  assert.equal(fresh.saved, null);
  assert.equal(fresh.canSave, true);
  assert.equal(fresh.viewId, 2);
});

test("skipped undo is explicit even when the new choice looks identical", () => {
  for (const better of [null, faster]) {
    const view = answer(better, [14, 14], {view_id: 2});
    const refreshed = parseChosen({...view, undo_skipped: true});
    assert.deepEqual(chosenNotes(refreshed), ["settings_undo_skipped"]);
    assert.equal(refreshed.saved, "--threads");
    assert.equal(refreshed.viewId, 2);
    assert.deepEqual(chosenNotes(parseChosen(view)), []);
    assert.deepEqual(chosenNotes(parseChosen({...view, undo_skipped: "true"})), []);
  }
});

test("a stale choice makes no claim about hardware, savings or the saved setting", () => {
  for (const recalled of [true, false]) {
    const view = answer(faster, [14, 14], {hardware_changed: false});
    view.comparison.recalled = recalled;
    const stale = changedChoice(parseChosen(view), "undo");
    assert.deepEqual(chosenKeys(stale, null), {found: "settings_stale", saved: null});
    assert.deepEqual(chosenNotes(stale), []);
    assert.equal(chosenKeys(stale, "settings_unreadable").saved, "settings_unreadable");
    assert.equal(stale.canSave, false);
    assert.equal(stale.current, false);
    assert.equal(stale.viewId, null);
  }
});

test("copy needs the same current options for the same model, runtime and context", () => {
  const view = answer(faster, [14, 14], {hardware_changed: false, chosen_card: false});
  Object.assign(view.comparison, {model_sha256: "a".repeat(64), runtime_identity: "b".repeat(64)});
  const before = parseChosen(view);
  const refused = changedChoice(before, "copy");
  assert.deepEqual(changedChoice(before, "save"), refused);
  assert.equal(refused.current, false);
  assert.equal(refused.canSave, false);
  assert.equal(refused.viewId, 1);
  assert.equal(refused.saved, before.saved);
  for (const action of ["undo", "invalid"]) assert.equal(changedChoice(before, action).viewId, null);
  const checked = structuredClone(view);
  delete checked.view_id;
  assert.ok(matchingOptions(before, checked));
  for (const fields of [{model_sha256: "c".repeat(64)}, {runtime_identity: "d".repeat(64)},
    {context: 4096}, {better: null}, {runtime_identity: null}]) {
    assert.equal(matchingOptions(before, {...view, comparison: {...view.comparison, ...fields}}), false);
  }
  for (const fields of [{hardware_changed: true}, {hardware_changed: undefined}, {unreadable: true},
    {flags: "--other"}, {chosen_card: true}, {chosen: [7, 28]}]) {
    assert.equal(matchingOptions(before, {...view, ...fields}), false);
  }
  const recalled = {...view, comparison: {...view.comparison, better: null, settings: [], recalled: true}};
  assert.equal(matchingOptions(before, recalled), false);
  assert.equal(matchingOptions(parseChosen(recalled), view), false);
  assert.equal(parseChosen({...view, flags: ""}), null);
  const upper = {...view, comparison: {...view.comparison, model_sha256: "A".repeat(64)}};
  assert.ok(matchingOptions(parseChosen(upper), upper));
  assert.equal(matchingOptions(before, upper), false);
  assert.ok(matchingOptions(parseChosen(recalled), recalled));
  assert.equal(matchingOptions(parseChosen(recalled), {...recalled, chosen_card: true}), false);
  assert.equal(matchingOptions(parseChosen({...view, hardware_changed: true}), view), false);
  assert.equal(matchingOptions(before, null), false);
});

test("a setting that could not be read or saved is not called the standard", () => {
  assert.deepEqual(keys(answer(faster, null, {unreadable: true})), ["compare_better", "settings_unreadable"]);
  assert.deepEqual(keys(answer(faster, null), "settings_not_saved"), ["compare_better", "settings_not_saved"]);
});

test("a malformed answer is refused", () => {
  for (const value of [null, {}, answer({setting: 9, least_saving: 1}, null), answer(faster, null, {unreadable: null}),
    {...answer(faster, null), schema: "other"}]) assert.equal(parseChosen(value), null);
});

test("the saved options are split between options only", () => {
  const flags = "--ctx-size 8192 --batch-size 256 --cache-type-v q8_0 --no-kv-offload";
  assert.deepEqual(optionParts(flags), ["--ctx-size 8192", "--batch-size 256", "--cache-type-v q8_0", "--no-kv-offload"]);
  assert.equal(optionParts(flags).join(" "), flags);
  assert.deepEqual(optionParts(null), []);
});

test("a result says which context it is for", () => {
  assert.equal(parseChosen(answer(null, null)).context, 8192);
  assert.equal(parseChosen({...answer(null, null), comparison: {better: null, settings}}), null);
});

test("a comparison on a busy computer says so", () => {
  const busy = value => parseChosen({...answer(null, null), comparison: {context: 8192, better: null, settings, busy: value}}).busy;
  assert.deepEqual([busy(true), busy(false), busy(undefined)], [true, false, false]);
  assert.ok(messages.en.compare_busy);
});

test("the graphics card is named when it won and when it could not be used", () => {
  const rows = [...settings, {threads: [14, 28], card: true, seconds: []}];
  const value = (better, refused, chosen_card) => ({...answer(better, [14, 28], {chosen_card}),
    comparison: {context: 8192, better, settings: rows, card_refused: refused}});
  const card = {setting: 3, least_saving: 0.5};
  assert.deepEqual(chosenNotes(parseChosen(value(card, null, true))), ["compare_card"]);
  assert.deepEqual(chosenNotes(parseChosen(value(null, "reference_card_unusable", false))), ["compare_card_refused"]);
  for (const key of ["compare_card", "compare_card_refused"]) assert.ok(messages.en[key], key);
  // The same thread counts without the card are another setting.
  assert.equal(parseChosen(value(card, null, true)).current, true);
  assert.equal(parseChosen(value(card, null, false)).current, false);
});

test("the main button is readable in every palette", () => {
  const css = readFileSync(new URL("../essential/frontend/style.css", import.meta.url), "utf8");
  const colours = name => [...css.matchAll(new RegExp(`--${name}: #([0-9A-F]+);`, "g"))].map(([, hex]) => hex.length === 3 ? hex.replace(/./g, "$&$&") : hex);
  const light = hex => [.2126, .7152, .0722].reduce((sum, part, i) => {
    const c = parseInt(hex.slice(2 * i, 2 * i + 2), 16) / 255;
    return sum + part * (c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4);
  }, 0);
  const panels = colours("panel");
  for (const role of ["accent", "text"]) {
    assert.equal(colours(role).length, 3);
    colours(role).forEach((hex, i) => {
      const [low, high] = [light(hex), light(panels[i])].sort((a, b) => a - b);
      assert.ok((high + .05) / (low + .05) >= 4.5, `${role} ${hex}`);
    });
  }
});

test("a setting saved earlier is shown without claiming a new result", () => {
  const recalled = (chosen, card = false) => answer(null, chosen, {chosen_card: card, comparison: {context: 8192, better: null, settings: [], recalled: true}});
  assert.deepEqual(keys(recalled([14, 14])), ["settings_recalled", null]);
  assert.equal(parseChosen(recalled([14, 14])).current, true);
  assert.deepEqual(keys(recalled(null)), ["settings_standard", null]);
  assert.deepEqual(chosenNotes(parseChosen(recalled([14, 28], true))), []);
  const changed = parseChosen({...recalled([14, 28], true), hardware_changed: true});
  assert.equal(changed.current, false);
  assert.equal(changed.saved, "--threads");
  assert.deepEqual(chosenNotes(changed), ["reference_changed"]);
});

test("comparison estimates require observed progress and fit the selected budget", () => {
  assert.equal(remainingSeconds(2, 9, 60_000, 5), 210);
  assert.equal(remainingSeconds(3, 9, 60_000, 3), 120);
  assert.equal(remainingSeconds(3, 9, 60_001, 3), null);
  for (const n of [-1, 0, 1, 2.5, 9, 10, NaN]) assert.equal(remainingSeconds(n, 9, 30_000, 10), null);
  for (const ms of [NaN, Infinity, 0, -1]) assert.equal(remainingSeconds(2, 9, ms, 10), null);
  for (const catalogue of Object.values(messages)) assert.ok(catalogue.compare_remaining);
});

test("rounded estimates use one localized minute across the unit boundary", () => {
  assert.equal(formatRemaining(50, "en"), "50 seconds");
  for (const seconds of [50.1, 59, 60]) assert.equal(formatRemaining(seconds, "nl"), "1 minuut");
  assert.equal(formatRemaining(61, "en"), "2 minutes");
});

test("retry advice uses observed progress and suggests only a longer allowed limit", () => {
  assert.equal(retryMinutes(2, 9, 60_000, 5, 7), 7);
  assert.equal(retryMinutes(2, 9, 60_000, 5, 6), null);
  assert.equal(retryMinutes(2, 9, 60_000, 7, 9), null);
  assert.equal(retryMinutes(1, 1, 60_000.5, 1, 2), 2);
  assert.equal(retryMinutes(3, 2, 60_000, 1, 5), null);
  for (const bad of [false, null, "1", 0, -1, 1.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1]) {
    for (const index of [0, 1, 3, 4]) {
      const args = [1, 1, 60_000, 1, 2];
      args[index] = bad;
      assert.equal(retryMinutes(...args), null);
    }
  }
  for (const ms of [NaN, Infinity, 0, -1, Number.MAX_VALUE]) assert.equal(retryMinutes(1, 1, ms, 1, 2), null);
});

test("retry advice localizes the whole duration with the research fallback", () => {
  assert.equal(formatMinutes(1, "nl"), "1 minuut");
  assert.equal(formatMinutes(2, "nl"), "2 minuten");
  assert.equal(formatMinutes(2, "pl"), "2 minuty");
  assert.equal(formatMinutes(5, "pl"), "5 minut");
  assert.equal(formatMinutes(2, "zz"), "2 minutes");
  assert.equal(formatRemaining(10, "zz"), "10 seconds");
});

test("minimum saving keeps whole percentages after paired division and truncates partial ones", () => {
  for (let percent = 1; percent <= 100; percent++) {
    assert.equal(minimumSaving(1 - (100 - percent) / 100), percent / 100);
    assert.equal(minimumSaving(percent / 100), percent / 100);
    assert.equal(minimumSaving((percent - 0.01) / 100), (percent - 1) / 100);
  }
});

test("undo preview belongs to an actionable saved setting and disappears on a stale view", () => {
  const prior = {threads: [4, 8], card: true};
  const shown = (undo_preview, extra = {}) => parseChosen(answer(null, [7, 28], {undo_preview, ...extra}));
  const view = shown(prior);
  assert.deepEqual(view.profiles[1], {label: "settings_undo_profile", generation: 4, prompt: 8, card: true});
  assert.equal(view.saved, "--threads");
  assert.deepEqual(changedChoice(view, "undo").profiles, []);
  const standard = shown("standard");
  assert.deepEqual(chosenNotes(standard), ["settings_undo_standard"]);
  assert.deepEqual(chosenNotes(changedChoice(standard, "copy")), []);
  for (const invalid of [undefined, null, {}, {...prior, threads: [0, 8]}, {...prior, card: 1}]) {
    assert.equal(shown(invalid).profiles.length, 1);
    assert.deepEqual(chosenNotes(shown(invalid)), []);
  }
  assert.equal(shown(prior, {view_id: null}).profiles.length, 1);
  assert.deepEqual(chosenNotes(parseChosen(answer(null, null, {undo_preview: "standard"}))), []);
});

test("only recalled undo can show a different context after restoring this one to standard", () => {
  const view = (context, recalled) => {
    const response = answer(null, [4, 8], {undo_preview: {threads: [7, 14], card: true, context}});
    response.comparison.recalled = recalled;
    return parseChosen(response);
  };
  const switched = view(4096, true);
  assert.deepEqual(chosenNotes(switched), ["settings_undo_standard"]);
  assert.deepEqual(switched.profiles[1], {label: "settings_undo_profile", context: 4096,
    generation: 7, prompt: 14, card: true});
  for (const invalid of [view(4096, false), view(8192, true), view(0, true), view("4096", true)]) {
    assert.equal(invalid.profiles.length, 1);
    assert.deepEqual(chosenNotes(invalid), []);
  }
});

test("browse only saved or measured contexts offered by a readable native view", () => {
  const view = (available_contexts, extra = {}) => parseChosen(answer(null, [4, 8],
    {available_contexts, measured_context: 32768, ...extra}));
  const sizes = [4096, 8192, 32768];
  const shown = view(sizes);
  assert.deepEqual(shown.contexts, sizes);
  assert.equal(shown.measuredContext, 32768);
  for (const action of ["invalid", "save", "copy"]) {
    const stale = changedChoice(shown, action);
    assert.deepEqual(stale.contexts, []);
    assert.equal(stale.measuredContext, undefined);
  }
  assert.deepEqual(view(sizes, {view_id: null}).contexts, []);
  assert.equal(view([4096]).measuredContext, undefined);
  for (const bad of [null, [8192, 4096], [4096, 4096], [0], [1.5], ["4096"], [2 ** 32]]) {
    assert.deepEqual(view(bad).contexts, []);
  }
});

test("only complete replayed rounds show paired medians and the exact saved device", () => {
  const view = answer(faster, [14, 28], {measured_rounds: 3, chosen_card: true});
  const rows = [...settings, {threads: [14, 28], card: true}].map((row, i) => ({
    ...row, seconds: [[10 + i, 1], [20 + i, 2], [30 + i, 3]],
  }));
  view.comparison = {...view.comparison, settings: rows};
  const shown = parseChosen(view);
  assert.deepEqual(shown.timings.map(row => row.saved), [false, false, false, true]);
  assert.deepEqual(shown.timings[3].seconds, [[13, 1], [23, 2], [33, 3]]);
  assert.equal(shown.timings[0].prompt, 28);
  assert.equal(shown.timings[0].generation, 14);
  assert.deepEqual(changedChoice(shown, "undo").timings, []);
  const tied = {...view, comparison: {...view.comparison, better: null}};
  assert.equal(parseChosen(tied).timings.length, 4);
  assert.ok(parseChosen({...tied, chosen: [5, 6]}).timings.every(row => !row.saved));
  for (const bad of [{measured_rounds: undefined}, {measured_rounds: 2}, {unreadable: true},
    {comparison: {...tied.comparison, recalled: true}}]) {
    assert.deepEqual(parseChosen({...tied, ...bad}).timings, []);
  }
  for (const bad of [null, [1], [1, 0], ["2", 1], [Infinity, 1], [1, NaN]]) {
    rows[2].seconds[1] = bad;
    assert.deepEqual(parseChosen(view).timings, []);
  }
});

test("prepare only a different supported and readable context without changing the saved choice", () => {
  const offered = [4096, 8192];
  const saved = parseChosen(answer(null, [4, 8]));
  assert.equal(measurementContext(saved, offered, 4096), 8192);
  assert.equal(measurementContext(saved, offered, 8192), null);
  assert.equal(measurementContext(saved, [4096], 4096), null);
  for (const bad of [null, changedChoice(saved, "copy"), {...saved, viewId: null}, {...saved, unreadable: true}]) {
    assert.equal(measurementContext(bad, offered, 4096), null);
  }
  assert.equal(saved.context, 8192);
  assert.deepEqual(offered, [4096, 8192]);
});

test("a completed comparison must match the requested size and cannot be a recalled choice", () => {
  const result = answer(faster, null);
  assert.equal(completedComparison(result, 8192).better, 1);
  assert.equal(completedComparison(result, 4096), null);
  const old = answer(null, [4, 8]);
  old.comparison.recalled = true;
  assert.equal(completedComparison(old, 8192), null);
});

test("current selection keeps plain filenames and hides paths and directional overrides", () => {
  for (const name of ["sample.gguf", "llama-server.exe", "ملف.gguf", "two · parts.gguf"]) {
    assert.equal(selectionName(name), name);
  }
  for (const name of ["", "  ", "/private/model.gguf", "C:\\folder\\model.gguf", "a\nb", "abc\u202egguF"]) {
    assert.equal(selectionName(name), null);
  }
});

test("a model is measured at a context it declares", () => {
  const offered = [4096, 8192, 32768];
  assert.equal(fittingContext(offered, 8192, null), 8192);
  assert.equal(fittingContext(offered, 8192, 131072), 8192);
  assert.equal(fittingContext(offered, 32768, 10000), 8192);
  assert.equal(fittingContext(offered, 8192, 4096), 4096);
  assert.equal(fittingContext(offered, 8192, 2048), 4096);  // None fits; the native check refuses it.
});

test("one measurement yields the speeds of its rounds, or nothing", () => {
  const measurement = (gen, prefill) => ({results: {cold: {metrics: {gen: {spread: gen}, prefill: {spread: prefill}}}}});
  assert.deepEqual(measuredRates(measurement([10, 12], [100, 110])), {generation: [10, 12], prefill: [100, 110]});
  for (const bad of [null, {}, measurement([12, 10], [1, 2]), measurement([0, 1], [1, 2]), measurement([1, 2])]) assert.equal(measuredRates(bad), null);
});

test("kept speeds are shown only when every part is usable", () => {
  const kept = {context: 8192, isolation_weaker: false, generation: [10, 12], prefill: [100, 110]};
  assert.deepEqual(parseSpeeds(kept), {context: 8192, weaker: false, rates: {generation: [10, 12], prefill: [100, 110]}});
  for (const bad of [undefined, null, {...kept, context: "8192"}, {...kept, isolation_weaker: null}, {...kept, generation: null}, {...kept, prefill: [2, 1]}]) {
    assert.equal(parseSpeeds(bad), null);
  }
});

test("every trusted copy is listed, and a damaged answer is refused as a whole", () => {
  const good = ["a".repeat(64), "cpu", "b13069", "2026-12-30"];
  const answer = (...copies) => ({schema: "essential-trusted-runtimes-v1", copies});
  assert.deepEqual(parseTrusted(answer()), []);
  assert.deepEqual(parseTrusted(answer(good)), [{identity: good[0], backend: "cpu", revision: "b13069", day: "2026-12-30"}]);
  const dated = day => [...good.slice(0, 3), day];
  assert.equal(parseTrusted(answer(dated("2024-02-29")))[0].day, "2024-02-29");
  for (const invalid of ["2025-02-29", "2024-04-31", "2024-02", "2024-02-29T23:00:00-03:00", "03/04/2024"]) {
    assert.throws(() => parseTrusted(answer(good, dated(invalid))), /trusted copies/);
  }
  for (const bad of [null, {copies: [good]}, answer(good, ["x", "cpu", "b1", "2026-12-30"]), answer(good.slice(0, 3)), answer([...good.slice(0, 3), "soon"])]) {
    assert.throws(() => parseTrusted(bad));
  }
});

test("an unrestored choice can be forgotten without exposing a missing filename", () => {
  const empty = {schema: "essential-remembered-choice-v1", names: []};
  assert.equal(readSelection(empty, false).incomplete, false);
  assert.equal(readSelection({...empty, incomplete: false}, true).incomplete, false);
  for (const names of [[], ["llama-server"]]) {
    const saved = {...empty, names, incomplete: true};
    assert.equal(readSelection(saved, false).incomplete, true);
    assert.deepEqual(readSelection(saved, false).names, names);
    assert.equal(readSelection(saved, true), null);
  }
  assert.equal(readSelection({...empty, names: ["model.gguf"]}, true), null);
  for (const incomplete of ["true", null, 0, {}]) {
    assert.equal(readSelection({...empty, incomplete}, false), null);
  }
});
