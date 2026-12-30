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
