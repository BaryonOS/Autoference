import assert from "node:assert/strict";
import test from "node:test";
import {ReferenceCancel} from "../essential/frontend/reference-cancel.js";

const early = {running: false, cancel_requested: false};

test("a stop ahead of startup retries on the existing tick until accepted or publishing", async () => {
  for (const accepted of [true, false]) {
    let calls = 0;
    const run = new ReferenceCancel(async () =>
      ++calls === 1 ? early : {running: true, cancel_requested: accepted});
    assert.equal(run.poll(), false);
    run.request();
    run.request();
    assert.equal(run.poll(), true);
    assert.equal(calls, 1);
    await Promise.resolve();
    assert.equal(run.poll(), true);
    await Promise.resolve();
    assert.equal(run.poll(), true);
    assert.equal(calls, 2);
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
