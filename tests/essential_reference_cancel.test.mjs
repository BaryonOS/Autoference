import assert from "node:assert/strict";
import test from "node:test";
import {ReferenceCancel} from "../essential/frontend/reference-cancel.js";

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

test("publication refusal does not warrant another stop", async () => {
  let calls = 0;
  const run = new ReferenceCancel(async () => {
    calls++;
    return {running: true, cancel_requested: false};
  });
  run.request();
  await Promise.resolve();
  run.started();
  assert.equal(run.poll(), true);
  await run.finish();
  assert.equal(calls, 1);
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
  let calls = 0;
  const run = new ReferenceCancel(() => {
    calls++;
    return new Promise(() => {});
  });
  run.request();
  const finished = run.finish();
  t.mock.timers.tick(1000);
  const settled = await Promise.race([finished.then(() => true), new Promise(resolve => setImmediate(() => resolve(false)))]);
  assert.equal(settled, true);
  run.started();
  run.request();
  assert.equal(run.poll(), true);
  assert.equal(calls, 1);
});
