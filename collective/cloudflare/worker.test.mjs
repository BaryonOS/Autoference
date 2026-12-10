import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import worker from "./worker.mjs";
import {canonical, fixtures, token} from "./closed/contracts.mjs";
import {Ledger} from "./closed/ledger.mjs";
import {closedService} from "./closed/service.mjs";
import {LocalD1, TestQueue} from "./closed/test_ports.mjs";
import {readOfflineScalarCpuFixture} from "./empirical/request-preview.mjs";
import {projectScalarCpuFixture} from "./empirical/scalar-cpu-fixture.mjs";

test("every method and route is disabled without reading input or touching bindings", async () => {
  const forbidden = new Proxy({}, {
    get() { throw new Error("Unexpected request or binding access"); }
  });
  const result = await worker.fetch(forbidden, forbidden, forbidden);
  assert.equal(result.status, 503);
  assert.equal(result.headers.get("cache-control"), "no-store");
  assert.deepEqual(await result.json(), {status:"disabled", research_collection:false});
  for (const method of ["GET","HEAD","POST","PUT","PATCH","DELETE","OPTIONS"]) {
    for (const path of ["/","/healthz","/v1/contributions","/v1/claims","/v1/profiles","/v1/archive","/v1/models","/unknown"]) {
      const options = {method};
      if (!["GET","HEAD"].includes(method)) options.body = "synthetic input";
      const r = await worker.fetch(new Request("https://example.invalid"+path, options), forbidden);
      assert.equal(r.status, 503);
      assert.equal(r.headers.get("access-control-allow-origin"), null);
      assert.deepEqual(await r.json(), {status:"disabled", research_collection:false});
    }
  }
});

test("the approved offline scalar definition cannot become a closed contribution or receipt", async t => {
  const definition = await projectScalarCpuFixture();
  const credential = token();
  const request = (path, body) => new Request("https://example.invalid/v1/" + path, {
    method: "POST",
    headers: {"content-type": "application/json", authorization: "Bearer " + credential},
    body: canonical(body),
  });

  assert.deepEqual(await readOfflineScalarCpuFixture(request("contributions", definition)), definition);
  const deployed = await worker.fetch(request("contributions", definition));
  assert.equal(deployed.status, 503);
  assert.deepEqual(await deployed.json(), {status: "disabled", research_collection: false});

  const db = new LocalD1(":memory:");
  t.after(() => db.close());
  const ledger = new Ledger(db);
  const queue = new TestQueue();
  const service = closedService({ledger, queue, credential, now: () => 1000});
  const [contribution] = fixtures([0]);
  const {outcome, target, ...descriptor} = contribution;
  const claim = await service.fetch(request("claims", {descriptor}));
  assert.equal(claim.status, 200);
  const {attempt, lease} = (await claim.json()).reservation;

  const response = await service.fetch(request("contributions", {contribution: definition, attempt, lease}));
  assert.equal(response.status, 400);
  assert.equal(response.headers.get("cache-control"), "no-store");
  assert.deepEqual(await response.json(), {error: "unknown_or_missing_field"});
  const lookup = await service.fetch(request("receipts", {attempt, lease}));
  assert.equal(lookup.status, 200);
  assert.deepEqual(await lookup.json(), {receipt: null});
  assert.equal(queue.sends, 0);

  const allowed = await service.fetch(request("contributions", {contribution, attempt, lease}));
  assert.equal(allowed.status, 200);
  const receipt = await allowed.json();
  assert.equal(receipt.production_eligible, false);
  assert.equal(queue.sends, 1);
});

test("deployment contract has no public ingress or scheduled execution", async () => {
  const cfg = JSON.parse(await readFile(new URL("./deployment-contract.json", import.meta.url), "utf8"));
  for (const key of ["workers_dev","previews_enabled","logpush","observability_enabled","research_collection_enabled"]) {
    assert.equal(cfg.worker[key], false);
  }
  for (const key of ["routes","custom_domains","schedules"]) assert.deepEqual(cfg.worker[key], []);
  assert.equal(cfg.bindings.RESEARCH_DB.jurisdiction,"eu");
  assert.equal(cfg.bindings.RESEARCH_DB.read_replication,"disabled");
  assert.equal(cfg.bindings.RESEARCH_QUEUE.jurisdiction,"eu");
  assert.equal(cfg.bindings.RESEARCH_QUEUE.consumer_enabled,false);
  assert.equal(cfg.empirical_ingestion_enabled,false);
  assert.equal(cfg.spending.paid_upgrade_authorized,false);
  assert.deepEqual(cfg.bindings.RESEARCH_ARCHIVE, {
    type: "r2_bucket", bucket_name: "autoference-collective-dev", jurisdiction: "eu"
  });
  assert.equal(cfg.archive.name,cfg.bindings.RESEARCH_ARCHIVE.bucket_name);
  assert.equal(cfg.archive.jurisdiction,"eu");
  assert.equal(cfg.archive.storage_class,"Standard");
  assert.equal(cfg.archive.public_access,false);
  assert.equal(cfg.archive.provisioned,true);
  assert.equal(cfg.archive.binding_verified,true);
  assert.equal(cfg.archive.bucket_settings_verified,false);
  assert.equal(cfg.spending.account_billing_verified,false);
});

// Exercise the separate offline preview without importing it into the live Worker.
import "./empirical/contract.test.mjs";
import "./empirical/request-preview.test.mjs";
