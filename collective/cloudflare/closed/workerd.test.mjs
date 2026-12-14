import test from "node:test";
import assert from "node:assert/strict";
import {Miniflare,convertV4MiniflareOptions} from "miniflare";
import {mkdtempSync,rmSync,readFileSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {fileURLToPath} from "node:url";
import {fixtures,token,sha,canonical,SCHEMA} from "./contracts.mjs";
import {Ledger} from "./ledger.mjs";
import {Orchestrator,advance,putImmutable,readArtifact,predictFixture} from "./orchestrator.mjs";
import {archiveObjectKey} from "../empirical/archive-reference.mjs";
import {LocalExecutor,LocalEvaluator,FixtureSigner} from "./test_ports.mjs";
import {FixtureClient} from "./client.mjs";
import {verifierFromSpki,verifyBundle,manifestCurrent,TIMED_MANIFEST_SCHEMA} from "./signature.mjs";

const descriptor=row=>{const {outcome,target,...rest}=row;return rest;};
async function runFixture(t,timed=false){
  const dir=mkdtempSync(join(tmpdir(),"autoference-workerd-"));
  const signer=new FixtureSigner(),credential=token();
  const spki=signer.pair.publicKey.export({format:"der",type:"spki"}).toString("base64url");
  // Miniflare v5 requires its converted configuration and an explicit
  // module graph. Keep all fixture resources isolated and local.
  const modulesRoot=fileURLToPath(new URL(".",import.meta.url));
  const moduleNames=["staging-worker.mjs","service.mjs","ledger.mjs","orchestrator.mjs","signature.mjs","contracts.mjs"];
  const options={modulesRoot,modules:moduleNames.map(name=>({type:"ESModule",path:join(modulesRoot,name)})),
    compatibilityDate:"2026-07-30",cf:false,host:"127.0.0.1",
    bindings:{RESEARCH_COLLECTION_ENABLED:"false",STAGING_MODE:"fixture-only",STAGING_CREDENTIAL:credential,STAGING_VERIFY_KEY:spki},
    d1Databases:{RESEARCH_DB:"autoference-fixture-d1",...(!timed?{WAKE_TEST_DB:"autoference-wake-fixture-d1"}:{})},r2Buckets:{RESEARCH_ARCHIVE:"autoference-fixture-r2",PRODUCTION_ROLE_FIXTURE_ARCHIVE:"autoference-production-role-fixture-r2"},
    queueProducers:{RESEARCH_QUEUE:{queueName:"autoference-fixture-queue"}},
    queueConsumers:{"autoference-fixture-queue":{maxBatchSize:32,maxBatchTimeout:1,maxRetries:2}},
    resourcePersistencePath:join(dir,"state")};
  let mf;
  t.after(async()=>{try{await mf?.dispose();}finally{rmSync(dir,{recursive:true,force:true});}});
  const convert=opts=>({...convertV4MiniflareOptions(opts),enableDevRegistry:false});
  mf=new Miniflare(convert(options));
  await mf.ready;
  const db=await mf.getD1Database("RESEARCH_DB");
  const sql=readFileSync(new URL("./schema.sql",import.meta.url),"utf8").replace(/^--.*$/gm,"").split(";").map(x=>x.trim()).filter(Boolean);
  await db.batch(sql.map(x=>db.prepare(x)));
  const archive=await mf.getR2Bucket("RESEARCH_ARCHIVE"),queue=await mf.getQueueProducer("RESEARCH_QUEUE");
  if(!timed)await t.test("prospective archive naming: isolated local R2, immutable bytes and domain separation", async ()=>{
    const isolated=await mf.getR2Bucket("PRODUCTION_ROLE_FIXTURE_ARCHIVE");
    const body=JSON.stringify({source:"generated_fixture",production_eligible:false,label:"archive-fixture"});
    const digest=await sha(body);
    const key=archiveObjectKey("evidence",digest);
    assert.equal(key,"empirical-v1/evidence/"+digest);
    const keys=["evidence","dataset","model","manifest"].map(kind=>archiveObjectKey(kind,digest));
    assert.equal(new Set(keys).size,4);
    for(const kind of ["../evidence","__proto__","Evidence","evidence/extra",null]) {
      assert.throws(()=>archiveObjectKey(kind,digest));
    }
    for(const invalid of ["../"+digest,digest.toUpperCase(),digest.slice(1),digest+"\n",null]) {
      assert.throws(()=>archiveObjectKey("evidence",invalid));
    }
    // Concurrent identical writes may race but must resolve to identical bytes.
    await Promise.all([putImmutable(isolated,key,body),putImmutable(isolated,key,body)]);
    assert.equal(await readArtifact(isolated,key,digest),body);
    await assert.rejects(putImmutable(isolated,key,"different"),{code:"archive_collision"});
    assert.equal(await readArtifact(isolated,key,digest),body);
    assert.equal(await archive.get(key),null);
    assert.equal(await isolated.get(keys[1]),null);
    const corruptKey=keys[2];
    await isolated.put(corruptKey,"corrupt fixture");
    await assert.rejects(readArtifact(isolated,corruptKey,digest),{code:"artifact_integrity_failure"});
    await assert.rejects(putImmutable(isolated,keys[3],"oversized",4),{code:"archive_budget"});
    assert.equal(await isolated.get(keys[3]),null);
  });
  if(!timed)await t.test("actual D1 conditional wake reservation and early consumer acknowledgement",async ()=>{
    const isolated=await mf.getD1Database("WAKE_TEST_DB");
    await isolated.batch(sql.map(x=>isolated.prepare(x)));
    const ledger=new Ledger(isolated),other=new Ledger(isolated),now=1000;
    async function add(row){
      const r=await ledger.claim(descriptor(row),now);
      assert.ok(r);
      await ledger.submit(row,r.attempt,r.lease,now);
    }
    const rows=fixtures([0]);
    await add(rows[0]);
    let sends=0;
    const early={send:async m=>{sends++;await other.acknowledgeWake(m.sequence);}};
    assert.equal(await ledger.flush(early,now),true);
    let signal=await ledger.one("SELECT * FROM staging_signal");
    assert.equal(signal.last_sent,signal.last_consumed);
    assert.equal(await ledger.flush(early,now),false);
    await add(rows[1]);
    let unblock,entered;
    const held=new Promise(resolve=>{unblock=resolve;});
    const started=new Promise(resolve=>{entered=resolve;});
    const slow={send:async m=>{sends++;entered();await held;await other.acknowledgeWake(m.sequence);}};
    const pending=ledger.flush(slow,now);
    await started;
    try{assert.equal(await other.flush(slow,now),false);assert.equal(sends,2);}
    finally{unblock();}
    assert.equal(await pending,true);
    await add(rows[2]);
    await assert.rejects(ledger.flush({send:async()=>{throw Error("fixture queue unavailable");}},now));
    assert.equal(await other.flush(early,now),true);
    signal=await ledger.one("SELECT * FROM staging_signal");
    assert.equal(signal.last_sent,signal.last_consumed);
    assert.equal((await ledger.status()).eligible,3);
  });
  const ledger=new Ledger(db),executor=new LocalExecutor(dir),evaluator=new LocalEvaluator(executor);
  const lifetime=600;
  const orchestrator=new Orchestrator(ledger,archive,executor,evaluator,signer,timed?lifetime:null),
    clock=()=>Math.floor(Date.now()/1000);
  async function http(path,body,auth=true){
    const res=await mf.dispatchFetch("http://fixture.invalid/v1/"+path,{method:body===undefined?"GET":"POST",
      headers:{"Content-Type":"application/json",...(auth?{Authorization:"Bearer "+credential}:{})},
      ...(body===undefined?{}:{body:JSON.stringify(body)})});
    return {status:res.status,json:await res.json()};
  }
  assert.equal((await http("capabilities",undefined,false)).status,401);
  assert.equal((await http("capabilities")).json.mode,"closed_fixture");
  const rows=fixtures(Array.from({length:12},(_,i)=>i));
  for(const row of rows){
    const c=await http("claims",{descriptor:descriptor(row)});assert.equal(c.status,200);assert.ok(c.json.reservation);
    const r=c.json.reservation;
    const out=await http("contributions",{contribution:row,attempt:r.attempt,lease:r.lease});
    assert.equal(out.status,200,JSON.stringify(out.json));
  }
  // Await a bounded actual local Queue delivery, not a simulated acknowledgement.
  let acknowledged=false;
  for(let i=0;i<30;i++){
    if((await ledger.one("SELECT last_consumed FROM staging_signal")).last_consumed>0){acknowledged=true;break;}
    await new Promise(resolve=>setTimeout(resolve,200));
  }
  assert.equal(acknowledged,true,"workerd queue consumer did not acknowledge a wake");
  // Select the independent test clock before the issuer runs, never from the
  // returned manifest. No simulated clock is installed in the Worker.
  const issue=clock(),expiry=issue+lifetime;
  const first=await advance({ledger,orchestrator,queue,clock:timed?()=>issue:clock});
  assert.equal(first.trained,true);assert.equal(first.published,true);
  const id=first.status.active.manifest;assert.ok(id);
  const bundle=(await http("snapshots",{manifest:id})).json;
  let rec=null,requested=null,requestedDescriptor=null;
  for(const row of fixtures([10,11])){
    const request=descriptor(row), local=[...request.x];
    const r=await http("recommendations",{descriptor:request});assert.equal(r.status,200);
    if(r.json.recommendation){rec=r.json.recommendation;requested=local;requestedDescriptor=request;break;}
  }
  assert.ok(requested);
  assert.ok(rec);const verifier=await verifierFromSpki(spki);
  const client=new FixtureClient();
  if(!timed){
    await client.retain(rec,bundle,verifier);
    assert.equal(JSON.parse(bundle.envelope).manifest.schema,SCHEMA);
    assert.equal(manifestCurrent(JSON.parse(bundle.envelope).manifest,issue),false);
  }else{
    const {manifest,model}=await verifyBundle(bundle,verifier);
    assert.equal(manifest.schema,TIMED_MANIFEST_SCHEMA);
    assert.equal(manifest.issued_at,issue);
    assert.equal(manifest.expires_at,expiry);
    assert.equal(rec.manifest,id);assert.equal(rec.artifact,manifest.artifact);
    assert.deepEqual(rec.configuration,requested);
    const expected=predictFixture(model,requested);assert.ok(expected);
    for(const k of ["prediction","lower","upper","distance"])
      assert.ok(Math.abs(rec[k]-expected[k])<=1e-10);
    for(const [now,current] of [[issue-1,false],[issue,true],[expiry-1,true],[expiry,false]]){
      assert.equal(manifestCurrent(manifest,now),current);
      if(current){
        assert.equal((await orchestrator.snapshot(id,()=>now)).manifest_id,id);
        assert.equal((await orchestrator.recommendation(requestedDescriptor,()=>now)).manifest,id);
      }else{
        await assert.rejects(orchestrator.snapshot(id,()=>now),{code:"fixture_manifest_not_current"});
        assert.equal(await orchestrator.recommendation(requestedDescriptor,()=>now),null);
      }
    }
    await assert.rejects(orchestrator.snapshot(id),{code:"fixture_manifest_not_current"});
    assert.equal(await orchestrator.recommendation(requestedDescriptor),null);
    await assert.rejects(client.retain(rec,bundle,verifier),{code:"timed_fixture_requires_freshness"});
    const wrongSigner=new FixtureSigner();
    const wrongPin=wrongSigner.pair.publicKey.export({format:"der",type:"spki"}).toString("base64url");
    await assert.rejects(verifyBundle(bundle,await verifierFromSpki(wrongPin)),{code:"untrusted_manifest"});
    const changed=JSON.parse(bundle.envelope);changed.manifest.expires_at++;
    const envelope=canonical(changed);
    await assert.rejects(verifyBundle({...bundle,envelope,manifest_id:await sha(envelope)},verifier),
      {code:"untrusted_manifest"});
    // A correctly signed but invalid interval is still refused.
    const malformedIntervals=[
      {...manifest,issued_at:-1},
      {...manifest,expires_at:issue},
      {...manifest,expires_at:issue+3601},
      {...manifest,expires_at:Number.MAX_SAFE_INTEGER+1},
      {...manifest,issued_at:issue+0.5},
    ];
    const missingExpiry={...manifest};delete missingExpiry.expires_at;
    malformedIntervals.push(missingExpiry);
    for(const bad of malformedIntervals){
      const signed=canonical({manifest:bad,signature:await signer.sign(canonical(bad))});
      await assert.rejects(verifyBundle({...bundle,envelope:signed,manifest_id:await sha(signed)},verifier));
      assert.equal(manifestCurrent(bad,issue),false);
    }
    const legacyWithTimes={...manifest,schema:SCHEMA};
    const invalidLegacy=canonical({manifest:legacyWithTimes,signature:await signer.sign(canonical(legacyWithTimes))});
    await assert.rejects(verifyBundle({...bundle,envelope:invalidLegacy,manifest_id:await sha(invalidLegacy)},verifier));
    // A rehashed alternate lexical form cannot bypass the signed canonical wire.
    const ambiguous=bundle.envelope.replace('"issued_at":'+issue,'"issued_at":'+issue+'.0');
    assert.notEqual(ambiguous,bundle.envelope);
    await assert.rejects(verifyBundle({...bundle,envelope:ambiguous,manifest_id:await sha(ambiguous)},verifier),
      {code:"invalid_timed_manifest"});
  }
  const same=await archive.get("manifests/"+id);assert.equal(await sha(await same.text()),id);
  await assert.rejects(putImmutable(archive,"manifests/"+id,"different"));
  assert.equal((await advance({ledger,orchestrator,queue,clock})).trained,false);
  // CI-only public fixtures. The pin and original local query originate in
  // the test harness, independently of the untrusted Worker response.
  // No credential, private key, real research data or network transport.
  const prefix=process.env.AUTOFERENCE_FIXTURE_WIRE;
  const wire=prefix?(timed?prefix+".timed":prefix):null;
  if(wire){
    const options={flag:"wx",mode:0o600};
    writeFileSync(wire,JSON.stringify(rec),options);
    writeFileSync(wire+".bundle.json",JSON.stringify(bundle),options);
    writeFileSync(wire+".spki",spki,options);
    writeFileSync(wire+".request.json",JSON.stringify(requested),options);
    if(timed)writeFileSync(wire+".clock.json",JSON.stringify({issued_at:issue,expires_at:expiry}),options);
  }
  await mf.setOptions(convert({...options,bindings:{...options.bindings,STAGING_MODE:"disabled"}}));
  assert.equal((await http("capabilities")).status,503);
}

test("local workerd bindings: real Worker HTTP, D1 batch, Queue consumption, R2 immutable publication",
  {timeout:90000},t=>runFixture(t));
test("local workerd bindings: opt-in timed signed fixture issuance, current delivery and exact export",
  {timeout:90000},t=>runFixture(t,true));
