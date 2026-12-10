import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { boundedJson, canonical, bytes, LIMITS } from "../closed/contracts.mjs";
import { identity } from "./contract.mjs";
import { readUnverifiedPreview } from "./request-preview.mjs";

const data = JSON.parse(await readFile(new URL("./vectors.json", import.meta.url), "utf8"));
const vector = data.vectors[0];
const raw = canonical(vector.record);
const wire = bytes(raw);
const headers = extra => new Headers({"content-type": "application/json", ...extra});
const request = (body, extra = {}) => new Request("https://example.invalid/offline", {
  method: "POST", headers: headers(extra), body, duplex: "half",
});
const rejects = (req, code) => assert.rejects(readUnverifiedPreview(req), {code});

test("bounded ingress preserves canonical bytes and existing identity across chunks", async () => {
  for (const extra of [{}, {"content-length": String(wire.byteLength)},
    {"content-encoding": "identity"}]) {
    const body = new ReadableStream({
      start(c) {
        c.enqueue(wire.slice(0, 7)); c.enqueue(new Uint8Array());
        c.enqueue(wire.slice(7)); c.close();
      },
    });
    const parsed = await readUnverifiedPreview(request(body, extra));
    assert.deepEqual(parsed, vector.record);
    assert.deepEqual(await identity(parsed), vector.expected);
    assert.equal(body.locked, false);
  }
});

test("bounded ingress rejects invalid framing and media without granting authority", async () => {
  await rejects(request(wire, {"content-type": "text/plain"}), "json_required");
  await rejects(request(wire, {"content-encoding": "gzip"}), "unsupported_preview_encoding");
  await rejects(request(wire, {"content-length": "bad"}), "body_too_large");
  await rejects(request(wire, {"content-length": String(LIMITS.requestBytes + 1)}), "body_too_large");
  for (const length of [0, wire.byteLength - 1, wire.byteLength + 1]) {
    await rejects(request(wire, {"content-length": String(length)}), "preview_length_mismatch");
  }
  await rejects(request(null), "body_required");
  await rejects(request(new Uint8Array()), "invalid_preview_size");
});

test("byte boundary rejects ambiguous lexical forms and non-Autoference claims", async () => {
  for (const invalid of [
    " " + raw, raw + "\n",
    raw.replace('"workers":4', '"workers":4.0'),
    raw.replace('"workers":4', '"workers":4,"workers":4'),
  ]) {
    assert.notEqual(invalid, raw);
    await rejects(request(bytes(invalid)), "noncanonical_preview");
  }
  await rejects(request(bytes("\uFEFF" + raw)), "invalid_json");
  await rejects(request(new Uint8Array([0xff])), "invalid_json");
  await rejects(request(bytes("{")), "invalid_json");
  for (const source of ["predecessor", "generated_fixture", "external"]) {
    const row = structuredClone(vector.record);
    row.source = source;
    await assert.rejects(readUnverifiedPreview(request(bytes(canonical(row)))));
  }
});

test("oversized and failed streams release their readers without exposing data", async () => {
  let cancelled = false;
  const oversized = new ReadableStream({
    start(c) {
      c.enqueue(new Uint8Array(LIMITS.requestBytes));
      c.enqueue(new Uint8Array([1]));
    },
    cancel() { cancelled = true; },
  });
  // A direct fixture Request-like port makes reader ownership observable.
  await rejects({headers: headers(), body: oversized}, "body_too_large");
  assert.equal(cancelled, true);
  assert.equal(oversized.locked, false);
  const malformed = new ReadableStream({start(c) {c.enqueue("not bytes");}});
  await rejects({headers: headers(), body: malformed}, "invalid_body_chunk");
  assert.equal(malformed.locked, false);
  const broken = new ReadableStream({start(c) {c.error(new Error("synthetic private detail"));}});
  await assert.rejects(readUnverifiedPreview({headers: headers(), body: broken}), error => {
    assert.equal(error.code, "invalid_preview_body");
    assert.equal(error.message, "invalid_preview_body");
    return true;
  });
  assert.equal(broken.locked, false);
});

test("closed fixture JSON retains existing noncanonical decoding and byte limit", async () => {
  assert.deepEqual(await boundedJson(request(bytes('{"x": 1.0}'))), {x: 1});
  await assert.rejects(boundedJson(request(new Uint8Array(LIMITS.requestBytes + 1))),
    {code: "body_too_large"});
});
