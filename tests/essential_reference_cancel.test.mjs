import {messages} from "../essential/frontend/messages.js";
import assert from "node:assert/strict";
import test from "node:test";
import {ggufFailure, ReferenceCancel, measurementStep, missingInputControl, parseRunId, recoveryState} from "../essential/frontend/reference-cancel.js";

const early = {running: false, cancel_requested: false};

test("an early stop waits for a running measurement and retries at most once", async () => {
  for (const reply of [early, {running: true, cancel_requested: true}, {running: true, cancel_requested: false}]) {
    let calls = 0;
    const run = new ReferenceCancel(async () => ++calls === 1 ? early : reply);
    assert.equal(run.poll(), false);
    run.request();
    run.request();
    assert.equal(run.poll(), true);
    await Promise.resolve();
    assert.equal(run.requested, true);
    assert.equal(run.poll(), false);
    assert.equal(run.poll(), false);
    assert.equal(calls, 1);
    run.started();
    await Promise.resolve();
    run.started();
    run.request();
    assert.equal(run.poll(), true);
    assert.equal(calls, 2);
    await run.finish();
  }
});

test("publication refusal does not warrant another stop", async t => {
  t.mock.timers.enable({apis: ["setTimeout"]});
  let calls = 0;
  const notices = [];
  const run = new ReferenceCancel(async () => {
    calls++;
    return {running: true, cancel_requested: false};
  }, status => notices.push(status));
  run.request();
  await Promise.resolve();
  t.mock.timers.tick(3000);
  run.started();
  run.request();
  assert.equal(run.poll(), true);
  assert.equal(run.requested, true);
  await run.finish();
  assert.equal(calls, 1);
  assert.deepEqual(notices, ["refused"]);
});

test("a timed out stop permits only explicit retry and a late reply cannot settle it", async t => {
  t.mock.timers.enable({apis: ["setTimeout"]});
  const notices = [], replies = [];
  const run = new ReferenceCancel(() => new Promise(resolve => replies.push(resolve)),
    status => notices.push(status));
  run.request();
  t.mock.timers.tick(2999);
  assert.equal(run.requested, true);
  assert.deepEqual(notices, []);
  t.mock.timers.tick(1);
  await Promise.resolve();
  assert.equal(run.requested, false);
  assert.equal(run.poll(), false);
  run.started();
  t.mock.timers.tick(3000);
  assert.deepEqual(notices, ["unconfirmed"]);
  assert.equal(replies.length, 1);
  run.request();
  assert.equal(replies.length, 2);
  replies[0]({running: true, cancel_requested: false});
  await Promise.resolve();
  assert.deepEqual(notices, ["unconfirmed"]);
  assert.equal(run.requested, true);
  t.mock.timers.tick(3000);
  await Promise.resolve();
  assert.equal(run.requested, false);
  assert.deepEqual(notices, ["unconfirmed", "unconfirmed"]);
  assert.equal(replies.length, 2);
  await run.finish();
});

test("malformed and rejected replies release the stop button and notify once", async t => {
  t.mock.timers.enable({apis: ["setTimeout"]});
  for (const reply of [null, {running: true}, {running: false, cancel_requested: "false"}, new Error()]) {
    const notices = [];
    let calls = 0;
    const run = new ReferenceCancel(async () => {
      calls++;
      if (reply instanceof Error) throw reply;
      return reply;
    }, status => notices.push(status));
    run.request();
    await Promise.resolve();
    assert.equal(run.requested, false);
    run.started();
    t.mock.timers.tick(3000);
    assert.deepEqual(notices, ["unconfirmed"]);
    assert.equal(calls, 1);
    await run.finish();
  }
});

test("a failed stop permits progress and an explicit retry", async () => {
  let calls = 0;
  const run = new ReferenceCancel(async () => {
    if (++calls === 1) throw new Error("IPC unavailable");
    return {running: true, cancel_requested: true};
  });
  run.request();
  await Promise.resolve();
  assert.equal(run.poll(), false);
  assert.equal(calls, 1);
  run.request();
  await run.finish();
  assert.equal(calls, 2);
});

test("finish drains a late stop without sending another one to the next run", async () => {
  let calls = 0, release;
  const send = () => new Promise(resolve => { calls++; release = resolve; });
  const first = new ReferenceCancel(send);
  first.request();
  let finished = false;
  const done = first.finish().then(() => { finished = true; });
  await Promise.resolve();
  assert.equal(finished, false);
  release(early);
  await done;
  const next = new ReferenceCancel(send);
  assert.equal(first.poll(), true);
  assert.equal(next.poll(), false);
  assert.equal(calls, 1);
  await next.finish();
});

test("an unresponsive stop cannot block completion for more than one second", async t => {
  t.mock.timers.enable({apis: ["setTimeout"]});
  let calls = 0, release;
  const notices = [];
  const run = new ReferenceCancel(() => {
    calls++;
    return new Promise(resolve => { release = resolve; });
  }, status => notices.push(status));
  run.request();
  const finished = run.finish();
  t.mock.timers.tick(1000);
  const settled = await Promise.race([finished.then(() => true), new Promise(resolve => setImmediate(() => resolve(false)))]);
  assert.equal(settled, true);
  t.mock.timers.tick(2000);
  release({running: true, cancel_requested: false});
  await Promise.resolve();
  assert.deepEqual(notices, []);
  run.started();
  run.request();
  assert.equal(run.poll(), true);
  assert.equal(calls, 1);
});

test("an early stop without startup confirmation times out without an automatic retry", async t => {
  t.mock.timers.enable({apis: ["setTimeout"]});
  let calls = 0;
  const notices = [];
  const run = new ReferenceCancel(async () => { calls++; return early; }, result => notices.push(result));
  run.request();
  await Promise.resolve();
  t.mock.timers.tick(3000);
  run.started();
  assert.equal(calls, 1);
  assert.equal(run.requested, false);
  assert.deepEqual(notices, ["unconfirmed"]);
  await run.finish();
});

test("reload accepts only a transient pair of unsigned 32-bit numbers", () => {
  assert.deepEqual(parseRunId("[4294967295,4294967295]"), [4294967295,4294967295]);
  assert.deepEqual(parseRunId("[0,1]"), [0,1]);
  for (const raw of [null, "", "not json", "false", "{}", "[0]", "[0,1,2]", "[-1,0]", '[1,"0"]', "[1,2.1]", "[1,4294967296]"]) {
    assert.equal(parseRunId(raw), null);
  }
});

test("only a matching native measurement can regain stop control", () => {
  const running = {schema: "essential-reference-progress-v1", running: true,
    matches_run: true, can_stop: true, cancel_requested: false};
  const locked = {...running, can_stop: false};
  const other = {...locked, matches_run: false};
  assert.equal(recoveryState(running), "measuring");
  assert.equal(recoveryState(locked), "finishing");
  assert.equal(recoveryState({...locked, cancel_requested: true}), "stopping");
  assert.equal(recoveryState(other), "other");
  assert.equal(recoveryState({...other, running: false}), "ended");
  for (const invalid of [null, {}, {...running, running: false}, {...running, matches_run: false},
    {...running, cancel_requested: true}, {...running, schema: "old"}, {...running, can_stop: 1}]) {
    assert.equal(recoveryState(invalid), "unknown");
  }
});

test("only explicit missing inputs point to a chooser", () => {
  assert.equal(missingInputControl("reference_model_not_selected"), "inspect-gguf");
  assert.equal(missingInputControl("reference_runtime_not_selected"), "trust-runtime");
  for (const reason of ["reference_runtime_not_ready", "reference_cancelled", "reference_busy",
    "reference_scope_unavailable", "reference_failed", null, {key: "reference_model_not_selected"}]) {
    assert.equal(missingInputControl(reason), null);
  }
});

test("a refused storage folder takes priority over runtime setup and measurement settings", () => {
  for (const trusted of [true, false]) {
    assert.equal(measurementStep(true, trusted).control, "runtime-folder-choose");
  }
  assert.equal(measurementStep(false, false).control, "trust-runtime");
  assert.equal(measurementStep(false, true).control, "reference-limit");
});

test("a native copy result does not become an inspection cancellation", () => {
  assert.equal(ggufFailure("copy_result_shown"), "");
  assert.equal(ggufFailure("cancelled"), "gguf_cancelled");
  assert.equal(ggufFailure("timeout"), "gguf_timeout");
  assert.equal(ggufFailure("inspection_busy"), "inspection_busy");
  assert.equal(ggufFailure({message: "copy_result_shown"}), "unavailable");
});

test("a missing result window preserves only known copy outcomes", () => {
  for (const key of ["native_deleted_message", "native_not_deleted_message", "native_reselect_message",
      "native_records_message", "native_copy_io_message", "native_finish_done", "native_finish_failed"]) {
    assert.equal(ggufFailure(key), key);
    assert.ok(messages.en[key]);
  }
  assert.notEqual(messages.en.native_finish_done, messages.en.native_finish_failed);
  assert.notEqual(messages.en.native_deleted_message, messages.en.native_not_deleted_message);
  for (const other of ["native_finish_prompt", "native_unknown", "gguf_done", "toString"]) {
    assert.equal(ggufFailure(other), "unavailable");
  }
});
