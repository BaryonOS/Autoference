import test from "node:test";
import assert from "node:assert/strict";
import {mkdtempSync,rmSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {SCHEMA,LIMITS,identity,fixtures,token,sha} from "./contracts.mjs";
import {Ledger} from "./ledger.mjs";
import {Orchestrator,advance,promotion} from "./orchestrator.mjs";
import {closedService} from "./service.mjs";
import {FixtureClient} from "./client.mjs";
import {LocalD1,FileArchive,LocalExecutor,LocalEvaluator,FixtureSigner,LocalClientStore} from "./test_ports.mjs";

const descriptor=row=>{const {outcome,target,...rest}=row;return rest;};
function setup(t,fixtureValiditySeconds=null){
  const dir=mkdtempSync(join(tmpdir(),"autoference-closed-")),path=join(dir,"closed.sqlite");
  let db=new LocalD1(path),ledger=new Ledger(db);
  const archive=new FileArchive(join(dir,"archive")),executor=new LocalExecutor(dir),
    evaluator=new LocalEvaluator(executor),signer=new FixtureSigner(),credential=token();
  let time=1000;
  const clock=()=>time;
  let orchestrator,service;
  function configure(){orchestrator=new Orchestrator(ledger,ledger.metered(archive,clock),executor,evaluator,signer,fixtureValiditySeconds);
    service=closedService({ledger,orchestrator,credential,now:clock});}
  configure();
  // Test headroom: loop tests exceed the production day bound; guard tests set their counters explicitly.
  db.db.exec("UPDATE staging_free_tier SET requests_day=-1000000,class_b_day=-1000000");
  t.after(()=>{db.close();rmSync(dir,{recursive:true,force:true});});
  return {dir,path,archive,executor,evaluator,signer,clock,
    get ledger(){return ledger;},get orchestrator(){return orchestrator;},setTime:n=>time=n,
    restart(){db.close();db=new LocalD1(path);ledger=new Ledger(db);configure();},
    async http(path,body,auth=true){
      const res=await service.fetch(new Request("https://fixture.invalid/v1/"+path,
        {method:body===undefined?"GET":"POST",headers:{"Content-Type":"application/json",...(auth?{Authorization:"Bearer "+credential}:{})},
          ...(body===undefined?{}:{body:JSON.stringify(body)})}));
      return {status:res.status,json:await res.json()};
    },
    async ingest(row,purpose){
      const c=await this.http("claims",{descriptor:descriptor(row),...(purpose?{purpose}:{})});
      assert.equal(c.status,200);assert.ok(c.json.reservation);
      const r=c.json.reservation;
      const response=await this.http("contributions",{contribution:row,attempt:r.attempt,lease:r.lease});
      assert.equal(response.status,200);
      return {r,receipt:response.json};
    },
    async drive(){return advance({ledger,orchestrator,clock});}
  };
}

test("closed API: default deny, exact fields, canonical cells, atomic competing claims, expiry and receipts",async t=>{
  const h=setup(t),row=fixtures([0])[0],d=descriptor(row);
  assert.equal((await h.http("capabilities",undefined,false)).status,401);
  assert.equal((await h.http("claims",{descriptor:{...d,device_id:"disallowed"}})).status,400);
  assert.equal((await h.http("claims",{descriptor:{...d,source:"empirical"}})).status,403);
  assert.equal((await h.http("claims",{descriptor:{...d,inactive_gpu_cache:1}})).status,400);
  assert.equal((await identity(d)).cell,(await identity({...d,inactive_gpu_cache:0})).cell);
  assert.notEqual((await identity(d)).cell,(await identity(descriptor(fixtures([0])[1]))).cell);
  const second=new LocalD1(h.path);t.after(()=>second.close());
  const other=new Ledger(second);
  const claims=await Promise.all([h.ledger.claim(d,1000),other.claim(d,1000)]);
  assert.equal(claims.filter(Boolean).length,1);
  const old=claims.find(Boolean);h.setTime(old.expires);
  const fresh=(await h.http("claims",{descriptor:d})).json.reservation;
  assert.ok(fresh);assert.notEqual(fresh.attempt,old.attempt);
  assert.equal((await h.http("contributions",{contribution:row,attempt:old.attempt,lease:old.lease})).status,409);
  const req={contribution:row,attempt:fresh.attempt,lease:fresh.lease};
  const first=await h.http("contributions",req);assert.equal(first.status,200);
  const replay=await h.http("contributions",req);assert.equal(replay.json.receipt,first.json.receipt);
  assert.equal((await h.http("contributions",{...req,contribution:{...row,target:row.target+1}})).status,400);
  assert.equal((await h.http("claims",{descriptor:d})).json.reservation,null);
  assert.equal((await h.http("receipts",{attempt:fresh.attempt,lease:fresh.lease})).json.receipt.receipt,first.json.receipt);
  const repeat=await h.ingest(row,"validation");assert.equal(repeat.receipt.eligibility,"repeat");
  const counts=await h.ledger.status();assert.equal(counts.cells,1);assert.equal(counts.eligible,1);
});

test("complete autonomous loop: repeated evidence updates, training, rejection, signed publication, recovery and rollback",async t=>{
  const h=setup(t);
  const data=fixtures(Array.from({length:12},(_,i)=>i));
  for(const row of data)await h.ingest(row);
  assert.equal((await h.ledger.status()).eligible,216);
  const rejected=await h.ledger.one("SELECT COUNT(*) AS n FROM staging_results WHERE outcome='rejected'");
  assert.ok(rejected.n>0);
  const first=await h.drive();assert.equal(first.trained,true);assert.equal(first.published,true);
  const active1=first.status.active.manifest;assert.ok(active1);
  assert.equal(h.executor.calls,1);assert.equal(h.evaluator.calls,1);
  const m1=await h.orchestrator.verifyManifest(active1);assert.equal(m1.production_eligible,false);
  const initial=await h.ledger.one("SELECT * FROM staging_snapshots");assert.equal(await sha(initial.body),initial.dataset);
  // Same data cannot trigger a second fit.
  assert.equal((await h.drive()).trained,false);
  h.restart();assert.equal((await h.ledger.active()).manifest,active1);
  assert.equal((await h.drive()).trained,false);
  const suggestion=(await h.http("suggestions",{groups:[16]})).json.suggestion;assert.ok(suggestion.requires_local_authorization);
  // A second snapshot gives a controlled improvement in this artificial surface.
  h.setTime(1100);
  for(const row of fixtures([16]))await h.ingest(row);
  h.executor.failNext=true;
  const failed=await h.drive();assert.equal(failed.trained,false);assert.equal(failed.status.active.manifest,active1);
  h.restart();
  assert.equal((await h.drive()).trained,false);
  h.setTime(h.clock()+5);
  const second=await h.drive();assert.equal(second.trained,true);assert.equal(second.published,true);
  const active2=second.status.active.manifest;assert.notEqual(active2,active1);
  assert.equal((await h.orchestrator.verifyManifest(active2)).previous,active1);
  // The evaluator's signed publication inputs are not the trainer's reported metrics.
  const history=await h.ledger.all("SELECT * FROM staging_history ORDER BY generation");
  assert.equal(history.length,2);
  const cohort=await h.ledger.all("SELECT DISTINCT holdout FROM staging_snapshots");assert.equal(cohort.length,1);
  const evaluations=await h.ledger.all("SELECT report FROM staging_models");
  assert.ok(evaluations.length===2);
  // Explicitly test poorer candidate rejection without pretending to have real evidence.
  const old=JSON.parse(second.status.active.report);
  assert.equal(promotion({...old,fallback_mae:old.fallback_mae+1},old),false);
  // A subsequent data update is evaluated; archive failure cannot change the active pointer.
  h.setTime(1200);
  for(const row of fixtures([17]))await h.ingest(row);
  h.archive.failNext=true;
  const interrupted=await h.drive();assert.equal(interrupted.published,false);
  assert.equal((await h.ledger.active()).manifest,active2);
  assert.equal((await h.drive()).trained,false);
  h.setTime(h.clock()+5);
  const retried=await h.drive();assert.equal(retried.trained,true);
  assert.equal(retried.published,false);
  assert.equal((await h.ledger.active()).manifest,active2);
  assert.equal((await h.ledger.one("SELECT state FROM staging_jobs ORDER BY created DESC LIMIT 1")).state,"rejected");
  // A fourth distinct snapshot can improve; the fifth is blocked by the daily budget.
  h.setTime(1300);
  for(const row of fixtures([18]))await h.ingest(row);
  const fourth=await h.drive();assert.equal(fourth.trained,true);assert.equal(fourth.published,true);
  const active4=fourth.status.active.manifest;assert.notEqual(active4,active2);
  h.setTime(1400);for(const row of fixtures([19]))await h.ingest(row);
  assert.equal((await h.drive()).trained,false);
  assert.equal((await h.ledger.status()).jobs,LIMITS.jobsPerDay);
  assert.equal((await h.ledger.active()).manifest,active4);
  // Invalidating a training observation quarantines every dependent model,
  // restores an unaffected predecessor and retains the original result.
  const source=await h.ledger.one("SELECT receipt,payload FROM staging_results WHERE json_extract(payload,'$.group')=16 AND outcome='ok' LIMIT 1");
  await h.orchestrator.invalidateEvidence(source.receipt,"fixture_integrity");
  assert.equal((await h.ledger.active()).manifest,active1);
  assert.equal((await h.ledger.one("SELECT state FROM staging_models WHERE manifest=?",active4)).state,"quarantined");
  assert.equal((await h.ledger.one("SELECT payload FROM staging_results WHERE receipt=?",source.receipt)).payload,source.payload);
  assert.equal((await h.ledger.status()).invalidated,1);
  h.setTime(86400+1);
  const recovered=await h.drive();assert.equal(recovered.trained,true);
  const latest=await h.ledger.one("SELECT body FROM staging_snapshots ORDER BY revision DESC LIMIT 1");
  assert.ok(!JSON.parse(latest.body).rows.some(x=>JSON.stringify(x)===JSON.stringify(JSON.parse(source.payload))));
  const rows=await h.ledger.all("SELECT payload FROM staging_results WHERE eligibility='fixture'");
  assert.equal(rows.length,288);assert.ok(rows.every(r=>JSON.parse(r.payload).source==="generated_fixture"));
});

test("timed fixture restoration requires a current authenticated predecessor",async t=>{
  for(const operation of ["rollback","invalidate evidence"]){
    for(const [label,now] of [["not yet issued",999],["last valid second",1199],["at expiry",1200],["no clock",null]]){
      await t.test(operation+": "+label,async t=>{
        const h=setup(t,200);
        for(const row of fixtures(Array.from({length:12},(_,i)=>i)))await h.ingest(row);
        const first=await h.drive();assert.equal(first.published,true);
        const previous=first.status.active.manifest;
        h.setTime(1100);
        const [row,...remaining]=fixtures([16]);
        const {receipt}=await h.ingest(row);
        for(const row of remaining)await h.ingest(row);
        const second=await h.drive();assert.equal(second.published,true);
        const current=second.status.active.manifest;
        assert.notEqual(current,previous);
        h.restart();
        if(now!==null)h.setTime(now);
        const clock=now===null?undefined:h.clock;
        if(operation==="rollback")assert.equal(await h.orchestrator.rollback(clock),true);
        else await h.orchestrator.invalidateEvidence(receipt.receipt,"fixture_integrity",clock);
        assert.equal((await h.ledger.active()).manifest,now===1199?previous:null);
        assert.equal((await h.ledger.one("SELECT state FROM staging_models WHERE manifest=?",current)).state,"quarantined");
        assert.equal((await h.orchestrator.verifyManifest(previous)).expires_at,1200);
      });
    }
  }
});

test("publication interruption, tampered archive, bounded participation and offline fallback",async t=>{
  const h=setup(t);
  for(const row of fixtures(Array.from({length:12},(_,i)=>i)))await h.ingest(row);
  await h.ledger.reconcile(h.clock());
  assert.equal(await h.orchestrator.train(h.clock),true);
  h.archive.failNext=true;
  await assert.rejects(h.orchestrator.publish(h.clock));
  assert.equal((await h.ledger.active()).manifest,null);
  h.restart();
  assert.equal(await h.orchestrator.publish(h.clock),false);
  h.setTime(h.clock()+LIMITS.publicationBackoff);
  assert.equal(await h.orchestrator.publish(h.clock),true);
  const active=await h.ledger.active(),m=await h.orchestrator.verifyManifest(active.manifest);
  let rec=null;
  for(const row of fixtures([10,11])){const r=await h.http("recommendations",{descriptor:descriptor(row)});assert.equal(r.status,200);if(r.json.recommendation){rec=r.json.recommendation;break;}}
  assert.ok(rec&&rec.manifest===active.manifest&&rec.requires_local_authorization);
  const bundle=(await h.http("snapshots",{manifest:active.manifest})).json;
  const storage=new LocalClientStore(join(h.dir,"client.json"));
  const client=new FixtureClient(storage);await client.retain(rec,bundle,h.signer);
  await assert.rejects(client.retain({...rec,prediction:rec.prediction+1},bundle,h.signer));
  await assert.rejects(client.retain(rec,{...bundle,model:"tampered"},h.signer));
  const item={contribution:fixtures([16])[0],attempt:token(),lease:token()};
  assert.throws(()=>client.enqueue(item,h.clock()));
  client.authorize(h.clock(),30);client.enqueue(item,h.clock());
  assert.equal(await client.flush(async()=>{throw Error("offline");},h.clock),0);
  assert.equal(client.pending.length,1);
  const reopened=new FixtureClient(storage);await reopened.restore(h.signer,h.clock);
  assert.equal(reopened.pending.length,1);assert.deepEqual(reopened.cached,rec);
  reopened.withdraw();
  const afterWithdrawal=new FixtureClient(storage);await afterWithdrawal.restore(h.signer,h.clock);
  assert.equal(afterWithdrawal.pending.length,0);
  assert.equal(await afterWithdrawal.flush(async()=>assert.fail("withdrawn transmission"),h.clock),0);
  assert.deepEqual(afterWithdrawal.cached,rec);
  client.withdraw();
  assert.deepEqual(client.cached,rec);
  client.authorize(h.clock(),1);client.enqueue(item,h.clock());h.setTime(h.clock()+1);
  assert.equal(await client.flush(async()=>assert.fail("expired transmission"),h.clock),0);
  writeFileSync(h.archive.file("models/"+m.artifact),"tampered");
  assert.equal((await h.http("recommendations",{descriptor:descriptor(fixtures([10])[0])})).status,503);
  assert.deepEqual(client.cached,rec);
  assert.equal(await h.orchestrator.rollback(),true);
  assert.equal((await h.ledger.active()).manifest,null);
});

test("expired executor recovery, bounded daily jobs, pause and negative evidence",async t=>{
  const h=setup(t);const row=fixtures([0])[0];
  const failed=await h.ingest({...row,outcome:"failed",target:null});assert.equal(failed.receipt.eligibility,"review");
  assert.equal((await h.http("claims",{descriptor:descriptor(row)})).json.reservation,null);
  for(const r of fixtures(Array.from({length:12},(_,i)=>i)).slice(1))await h.ingest(r);
  await h.ledger.pause({ingestion:true,training:true,publication:true});
  assert.equal(await h.ledger.reconcile(h.clock()),null);
  assert.equal((await h.http("claims",{descriptor:descriptor(fixtures([16])[0])})).json.reservation,null);
  await h.ledger.pause({ingestion:false,training:false,publication:false});
  await h.ledger.reconcile(h.clock());const job=await h.ledger.claimJob(h.clock());assert.ok(job);
  h.setTime(h.clock()+LIMITS.trainingLease);
  await h.ledger.reconcile(h.clock());const again=await h.ledger.claimJob(h.clock());assert.equal(again.job,job.job);assert.equal(again.tries,2);
  h.setTime(h.clock()+LIMITS.trainingLease);
  await h.ledger.reconcile(h.clock());assert.equal((await h.ledger.one("SELECT state FROM staging_jobs WHERE job=?",job.job)).state,"failed");
  assert.equal(await h.ledger.claimJob(h.clock()),null);
  assert.equal((await h.ledger.status()).review,1);
});

test("stale fixture training stops before the next role or artifact write",async t=>{
  for(const [boundary,expected] of [
    ["claim",[0,0,0]], ["executor",[1,0,0]], ["evaluator",[1,1,0]],
    ["archive lookup",[1,1,0]], ["lease expiry",[1,1,0]], ["write in progress",[1,1,1]]
  ])await t.test(boundary,async t=>{
    const h=setup(t),rows=fixtures(Array.from({length:12},(_,i)=>i));
    const accepted=await h.ingest(rows[0]);
    for(const row of rows.slice(1))await h.ingest(row);
    const job=await h.ledger.reconcile(h.clock());
    assert.ok(job);
    const invalidate=()=>h.orchestrator.invalidateEvidence(accepted.receipt.receipt,"fixture_integrity",h.clock);
    const claim=h.ledger.claimJob.bind(h.ledger),train=h.executor.train.bind(h.executor);
    const evaluate=h.evaluator.evaluate.bind(h.evaluator),get=h.archive.get.bind(h.archive);
    const put=h.archive.put.bind(h.archive);
    let writes=0;
    h.ledger.claimJob=async (...args)=>{
      const result=await claim(...args);
      if(boundary==="claim")await invalidate();
      return result;
    };
    h.executor.train=async (...args)=>{
      const candidate=await train(...args);
      if(boundary==="executor")await invalidate();
      return candidate;
    };
    h.evaluator.evaluate=async (...args)=>{
      const report=await evaluate(...args);
      if(boundary==="evaluator")await invalidate();
      if(boundary==="lease expiry")h.setTime(h.clock()+LIMITS.trainingLease);
      return report;
    };
    h.archive.get=async (...args)=>{
      const artifact=await get(...args);
      if(boundary==="archive lookup")await invalidate();
      return artifact;
    };
    h.archive.put=async (...args)=>{
      writes++;
      if(boundary==="write in progress")await invalidate();
      return put(...args);
    };

    assert.equal(await h.orchestrator.train(h.clock),false);
    assert.deepEqual([h.executor.calls,h.evaluator.calls,writes],expected);
    assert.equal(await h.orchestrator.publish(h.clock),false);
    assert.deepEqual(await h.http("recommendations",{descriptor:descriptor(rows[0])}),
      {status:200,json:{recommendation:null}});
    if(boundary==="lease expiry"){
      assert.equal(await h.ledger.reconcile(h.clock()),job);
      assert.equal((await h.ledger.one("SELECT state FROM staging_jobs WHERE job=?",job)).state,"pending");
      return;
    }

    assert.deepEqual({...await h.ledger.one("SELECT state,reason,artifact FROM staging_jobs WHERE job=?",job)},
      {state:"failed",reason:"evidence_invalidated",artifact:null});
    if(boundary==="archive lookup"){
      const {attempt,lease}=accepted.r;
      const replay=await h.http("contributions",{contribution:rows[0],attempt,lease});
      assert.equal(replay.status,200);
      assert.equal(replay.json.receipt,accepted.receipt.receipt);
      assert.equal((await h.http("claims",{descriptor:descriptor(rows[0])})).json.reservation,null);
      const counts=await h.ledger.status();
      assert.equal(counts.eligible,rows.length-1);
      assert.equal(counts.invalidated,1);
      h.restart();
      const replacement=await h.ledger.reconcile(h.clock());
      assert.ok(replacement&&replacement!==job);
      assert.equal(await h.ledger.one(`SELECT 1 FROM staging_snapshot_members m
        JOIN staging_jobs j ON j.dataset=m.dataset WHERE j.job=? AND m.receipt=?`,
        replacement,accepted.receipt.receipt),null);
    }
  });
});

test("exact known profile dominates inferior observations and survives evidence invalidation",async t=>{
  const h=setup(t),rows=fixtures([16]).filter(r=>r.outcome==="ok").sort((a,b)=>a.target-b.target);
  const first=await h.ingest(rows[0]),best=await h.ingest(rows.at(-1)),worse=await h.ingest(rows[1]);
  const d=descriptor(rows[0]);
  const current=(await h.http("profiles",{descriptor:d})).json.profile;
  assert.equal(current.profile,best.receipt.receipt);assert.equal(current.qualification_scope,"deterministic_fixture_only");
  assert.equal((await h.http("availability",{descriptor:d})).json.available,false);
  h.restart();assert.equal((await h.ledger.profile(d)).profile,current.profile);
  await h.orchestrator.invalidateEvidence(best.receipt.receipt,"fixture_drift");
  assert.equal((await h.ledger.profile(d)).profile,worse.receipt.receipt);
  assert.equal((await h.ledger.one("SELECT COUNT(*) AS n FROM staging_profile_history")).n,3);
  assert.equal((await h.ledger.status()).eligible,2);
});

// Counts D1 statements and archive calls so "before any work" is observed, not inferred.
function meter(h){
  const seen={statements:0,gets:[],puts:[]},db=h.ledger.db,prepare=db.prepare.bind(db);
  db.prepare=sql=>{seen.statements++;return prepare(sql);};
  const get=h.archive.get.bind(h.archive),put=h.archive.put.bind(h.archive);
  h.archive.get=async key=>{seen.gets.push(key);return get(key);};
  h.archive.put=async(key,body,o)=>{seen.puts.push(body.length);return put(key,body,o);};
  return seen;
}
const freeTier=h=>h.ledger.one("SELECT * FROM staging_free_tier");
const DENY={status:503,json:{status:"disabled",research_collection:false}};
const KILL="UPDATE staging_free_tier SET disabled=1 WHERE singleton=1";
const RESUME="UPDATE staging_free_tier SET disabled=0 WHERE singleton=1";

test("free-tier guard trips before D1/R2 work, stays tripped, and the kill switch gates reads",async t=>{
  const h=setup(t),seen=meter(h),month=1970*12;
  assert.equal((await h.http("capabilities",undefined,false)).status,401);
  assert.equal(seen.statements,0,"unauthenticated requests touch no storage");
  await h.ledger.run("UPDATE staging_free_tier SET day=0,month=?,requests_day=?",month,LIMITS.requestsPerDay-1);
  assert.equal((await h.http("capabilities")).status,200);
  assert.deepEqual(await h.http("capabilities"),DENY);
  assert.equal((await freeTier(h)).disabled,1);
  h.setTime(h.clock()+86400*40); // later day and month: counters would reset, the switch does not
  for(const [path,body] of [["status"],["recommendations",{descriptor:descriptor(fixtures([0])[0])}],["claims",{descriptor:descriptor(fixtures([0])[0])}]]){
    seen.statements=0;
    assert.deepEqual(await h.http(path,body),DENY);
    assert.equal(seen.statements,1,path);
  }
  assert.deepEqual([seen.gets,seen.puts],[[],[]]);
  await h.ledger.run(RESUME);
  assert.equal((await h.http("status")).status,200);
  await h.ledger.run(KILL);
  assert.deepEqual(await h.http("status"),DENY);
  assert.deepEqual(await h.http("profiles",{descriptor:descriptor(fixtures([0])[0])}),DENY);
});

test("free-tier counters roll over per UTC day and month and bound every class",async t=>{
  const h=setup(t),at=(m,d,s=0)=>Date.UTC(2026,m,d)/1000+s;
  await h.ledger.spend({requests:1,a:1,b:2,bytes:10},at(0,31,86399));
  await h.ledger.spend({requests:1,b:1},at(0,31,86399));
  let r=await freeTier(h);
  assert.deepEqual([r.requests_day,r.requests_month,r.class_a_day,r.class_b_day,r.class_b_month,r.stored_bytes],[2,2,1,3,3,10]);
  await h.ledger.spend({requests:1},at(1,1)); // new day and new month
  r=await freeTier(h);
  assert.deepEqual([r.requests_day,r.requests_month,r.class_a_month,r.class_b_month,r.stored_bytes],[1,1,0,0,10]);
  await h.ledger.spend({requests:1},at(1,2)); // new day, same month
  r=await freeTier(h);
  assert.deepEqual([r.requests_day,r.requests_month],[1,2]);
  await h.ledger.spend({requests:1},at(1,1)); // a skewed earlier clock accumulates, never resets
  r=await freeTier(h);
  assert.deepEqual([r.day,r.requests_day,r.requests_month],[at(1,2)/86400,2,3]);
  for(const [column,spend,limit] of [["requests_month",{requests:1},LIMITS.requestsPerMonth],
    ["class_a_day",{a:1},LIMITS.r2ClassAPerDay],["class_a_month",{a:1},LIMITS.r2ClassAPerMonth],
    ["class_b_day",{b:1},LIMITS.r2ClassBPerDay],["class_b_month",{b:1},LIMITS.r2ClassBPerMonth],
    ["stored_bytes",{bytes:1},LIMITS.r2StoredBytes]]){
    await h.ledger.run(`UPDATE staging_free_tier SET disabled=0,requests_day=0,requests_month=0,class_a_day=0,
      class_a_month=0,class_b_day=0,class_b_month=0,stored_bytes=0`);
    await h.ledger.run(`UPDATE staging_free_tier SET ${column}=?`,limit-1);
    await h.ledger.spend(spend,at(1,2));
    await assert.rejects(h.ledger.spend(spend,at(1,2)),{code:"free_tier_disabled"},column);
    assert.equal((await freeTier(h)).disabled,1,column);
    await assert.rejects(h.ledger.spend({},at(2,1)),{code:"free_tier_disabled"},column);
  }
});

test("R2 operations are metered per call and a recommendation or snapshot reads each object once",async t=>{
  const h=setup(t);
  for(const row of fixtures(Array.from({length:12},(_,i)=>i)))await h.ingest(row);
  const before=await freeTier(h),seen=meter(h);
  const run=await h.drive();assert.equal(run.published,true);
  let r=await freeTier(h);
  assert.ok(seen.puts.length>0&&seen.gets.length>0);
  assert.equal(r.class_a_day-before.class_a_day,seen.puts.length);
  assert.equal(r.class_b_day-before.class_b_day,seen.gets.length);
  assert.equal(r.stored_bytes-before.stored_bytes,seen.puts.reduce((a,b)=>a+b,0));
  const id=run.status.active.manifest;
  for(const [path,body] of [["recommendations",{descriptor:descriptor(fixtures([11])[0])}],["snapshots",{manifest:id}]]){
    seen.gets=[];const b=(await freeTier(h)).class_b_day;
    assert.equal((await h.http(path,body)).status,200,path);
    assert.equal(seen.gets.filter(k=>k.startsWith("models/")).length,1,path);
    assert.equal(seen.gets.length,2,path);
    assert.equal((await freeTier(h)).class_b_day-b,2,path);
  }
  // The R2 bound trips at the archive port, before the get it would pay for.
  await h.ledger.run("UPDATE staging_free_tier SET class_b_day=?",LIMITS.r2ClassBPerDay);
  seen.gets=[];
  assert.deepEqual(await h.http("recommendations",{descriptor:descriptor(fixtures([11])[0])}),DENY);
  assert.deepEqual(seen.gets,[]);
  assert.equal((await freeTier(h)).disabled,1);
});

test("publication retry ceiling fails closed",async t=>{
  const h=setup(t);
  for(const row of fixtures(Array.from({length:12},(_,i)=>i)))await h.ingest(row);
  await h.ledger.reconcile(h.clock());
  assert.equal(await h.orchestrator.train(h.clock),true);
  for(let i=0;i<LIMITS.publicationTries;i++){
    h.archive.failNext=true;
    await assert.rejects(h.orchestrator.publish(h.clock));
    assert.equal((await h.ledger.active()).manifest,null);
    h.setTime(h.clock()+LIMITS.publicationBackoff*(i+1));
  }
  assert.equal(await h.orchestrator.publish(h.clock),false);
  assert.equal((await h.ledger.one("SELECT state FROM staging_jobs")).state,"failed");
  assert.equal((await h.drive()).trained,false);
});

test("expired fixture suggestions recover bounded retries without repeating reviewed cells",async t=>{
  const h=setup(t),rows=fixtures([12]),d=descriptor(rows[0]),firstCell=(await identity(d)).cell;
  const suggest=async()=>{
    const r=await h.http("suggestions",{groups:[12]});
    assert.equal(r.status,200);return r.json.suggestion;
  };
  assert.equal((await suggest()).cell,firstCell);
  const old=await h.ledger.claim(d,h.clock());
  assert.ok(old);
  assert.notEqual((await suggest()).cell,firstCell);
  h.setTime(old.expires-1);
  assert.notEqual((await suggest()).cell,firstCell);
  h.setTime(old.expires);
  h.restart();
  assert.equal((await suggest()).cell,firstCell);
  const second=new LocalD1(h.path);t.after(()=>second.close());
  const other=new Ledger(second);
  const grants=await Promise.all([h.ledger.claim(d,h.clock()),other.claim(d,h.clock())]);
  assert.equal(grants.filter(Boolean).length,1);
  const fresh=grants.find(Boolean);
  assert.notEqual(fresh.attempt,old.attempt);
  assert.notEqual((await suggest()).cell,firstCell);
  h.setTime(fresh.expires);
  assert.equal(await h.ledger.claim(d,h.clock()),null);
  const next=await suggest();
  assert.equal(next.cell,(await identity(descriptor(rows[1]))).cell);
  assert.equal(next.requires_local_authorization,true);
  assert.equal(next.production_eligible,false);
  await h.ingest({...rows[1],outcome:"failed",target:null});
  const afterFailure=await suggest();
  assert.equal(afterFailure.cell,(await identity(descriptor(rows[2]))).cell);
  assert.equal((await h.http("availability",{descriptor:next.descriptor})).json.available,false);
  await h.ledger.pause({ingestion:true,training:false,publication:false});
  assert.equal(await suggest(),null);
});

test("the coordinator obeys the kill switch and a mid-turn trip does not fail the job",async t=>{
  const h=setup(t);
  for(const row of fixtures(Array.from({length:12},(_,i)=>i)))await h.ingest(row);
  const jobs=()=>h.ledger.all("SELECT * FROM staging_jobs");
  const before=await jobs();
  await h.ledger.run(KILL);
  await assert.rejects(h.drive(),{code:"free_tier_disabled"});
  assert.deepEqual(await jobs(),before,"a stopped coordinator writes nothing");
  await h.ledger.run(RESUME);
  // The artifact put is the first Class A call of the turn; it now crosses the daily bound.
  // claimJob has already counted one training try; the trip must not also fail the job.
  await h.ledger.run("UPDATE staging_free_tier SET day=0,month=?,class_a_day=?",1970*12,LIMITS.r2ClassAPerDay);
  await assert.rejects(h.drive(),{code:"free_tier_disabled"});
  assert.equal((await freeTier(h)).disabled,1);
  for(const job of await jobs())assert.notEqual(job.state,"failed",JSON.stringify(job));
});
