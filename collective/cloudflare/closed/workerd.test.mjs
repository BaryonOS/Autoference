import test from "node:test";
import assert from "node:assert/strict";
import {Miniflare,convertV4MiniflareOptions} from "miniflare";
import {mkdtempSync,rmSync,readFileSync,writeFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {fileURLToPath} from "node:url";
import {fixtures,token,sha} from "./contracts.mjs";
import {Ledger} from "./ledger.mjs";
import {Orchestrator,advance,putImmutable,readArtifact} from "./orchestrator.mjs";
import {archiveObjectKey} from "../empirical/archive-reference.mjs";
import {LocalExecutor,LocalEvaluator,FixtureSigner} from "./test_ports.mjs";
import {FixtureClient} from "./client.mjs";
import {verifierFromSpki} from "./signature.mjs";

const descriptor=row=>{const {outcome,target,...rest}=row;return rest;};
test("local workerd bindings: real Worker HTTP, D1 batch, Queue consumption, R2 immutable publication", {timeout:90000}, async t=>{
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
    d1Databases:{RESEARCH_DB:"autoference-fixture-d1"},r2Buckets:{RESEARCH_ARCHIVE:"autoference-fixture-r2",PRODUCTION_ROLE_FIXTURE_ARCHIVE:"autoference-production-role-fixture-r2"},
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
  await t.test("prospective archive naming: isolated local R2, immutable bytes and domain separation", async ()=>{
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
  const ledger=new Ledger(db),executor=new LocalExecutor(dir),evaluator=new LocalEvaluator(executor);
  const orchestrator=new Orchestrator(ledger,archive,executor,evaluator,signer),clock=()=>Math.floor(Date.now()/1000);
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
  const first=await advance({ledger,orchestrator,queue,clock});
  assert.equal(first.trained,true);assert.equal(first.published,true);
  const id=first.status.active.manifest;assert.ok(id);
  const bundle=(await http("snapshots",{manifest:id})).json;
  let rec=null,requested=null;
  for(const row of fixtures([10,11])){
    const request=descriptor(row), local=[...request.x];
    const r=await http("recommendations",{descriptor:request});assert.equal(r.status,200);
    if(r.json.recommendation){rec=r.json.recommendation;requested=local;break;}
  }
  assert.ok(requested);
  assert.ok(rec);const verifier=await verifierFromSpki(spki);
  const client=new FixtureClient();await client.retain(rec,bundle,verifier);
  const same=await archive.get("manifests/"+id);assert.equal(await sha(await same.text()),id);
  await assert.rejects(putImmutable(archive,"manifests/"+id,"different"));
  assert.equal((await advance({ledger,orchestrator,queue,clock})).trained,false);
  // CI-only public fixtures. The pin and original local query originate in
  // the test harness, independently of the untrusted Worker response.
  // No credential, private key, real research data or network transport.
  const wire=process.env.AUTOFERENCE_FIXTURE_WIRE;
  if(wire){
    const options={flag:"wx",mode:0o600};
    writeFileSync(wire,JSON.stringify(rec),options);
    writeFileSync(wire+".bundle.json",JSON.stringify(bundle),options);
    writeFileSync(wire+".spki",spki,options);
    writeFileSync(wire+".request.json",JSON.stringify(requested),options);
  }
  await mf.setOptions(convert({...options,bindings:{...options.bindings,STAGING_MODE:"disabled"}}));
  assert.equal((await http("capabilities")).status,503);
});
