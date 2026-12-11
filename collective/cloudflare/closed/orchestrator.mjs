import {SCHEMA,MODEL_SPEC,LIMITS,need,canonical,bytes,sha,isDigest} from "./contracts.mjs";
import {verifyBundle,TIMED_MANIFEST_SCHEMA,MAX_FIXTURE_VALIDITY_SECONDS,manifestCurrent} from "./signature.mjs";

// Archive is an R2-compatible port. Conditional creation prevents overwrites.
export async function putImmutable(archive,key,body,limit=LIMITS.artifactBytes,beforePut) {
  need(typeof body==="string"&&bytes(body).length<=limit,"archive_budget");
  const existing=await archive.get(key);
  if(existing){need(existing.size<=limit&&await existing.text()===body,"archive_collision",503);return;}
  if(beforePut)await beforePut();
  await archive.put(key,body,{onlyIf:{etagDoesNotMatch:"*"},httpMetadata:{contentType:"application/json"}});
  const stored=await archive.get(key);
  need(stored&&stored.size<=limit&&await stored.text()===body,"archive_integrity_failure",503);
}
export async function readArtifact(archive,key,digest) {
  need(isDigest(digest),"invalid_digest");
  const object=await archive.get(key);
  need(object&&object.size<=LIMITS.artifactBytes,"artifact_unavailable",503);
  const content=await object.text();
  need(bytes(content).length<=LIMITS.artifactBytes&&await sha(content)===digest,"artifact_integrity_failure",503);
  return content;
}
function reportValid(r) {
  return r&&r.source==="generated_fixture"&&r.production_eligible===false&&
    Number.isInteger(r.evaluated)&&r.evaluated>0&&Number.isInteger(r.accepted)&&r.accepted>=0&&r.accepted<=r.evaluated&&
    r.abstained===r.evaluated-r.accepted&&Number.isFinite(r.fallback_mae)&&r.fallback_mae>=0&&
    Number.isFinite(r.median_mae_all)&&r.median_mae_all>=0&&
    Number.isFinite(r.empirical_interval_coverage_accepted)&&r.empirical_interval_coverage_accepted>=0&&r.empirical_interval_coverage_accepted<=1;
}
export function promotion(candidate,old) {
  if(!reportValid(candidate)||candidate.accepted===0||candidate.fallback_mae>=candidate.median_mae_all||
    candidate.empirical_interval_coverage_accepted<.5)return false;
  if(!old)return true;
  // Same frozen evaluation cohort. Conservative fixture-only comparison.
  return reportValid(old)&&candidate.evaluated===old.evaluated&&candidate.accepted>=old.accepted&&
    candidate.empirical_interval_coverage_accepted+1e-12>=old.empirical_interval_coverage_accepted&&
    candidate.fallback_mae<old.fallback_mae-1e-6;
}
export class Orchestrator {
  constructor(ledger,archive,executor,evaluator,publisher,fixtureValiditySeconds=null) {
    // Opt-in closed test issuer; the read-only Workerd adapter has no signing key.
    need(fixtureValiditySeconds===null||(Number.isSafeInteger(fixtureValiditySeconds)
      &&fixtureValiditySeconds>0&&fixtureValiditySeconds<=MAX_FIXTURE_VALIDITY_SECONDS),"invalid_fixture_validity");
    this.ledger=ledger;this.archive=archive;this.executor=executor;this.evaluator=evaluator;this.publisher=publisher;
    this.fixtureValiditySeconds=fixtureValiditySeconds;
  }
  async train(clock){
    const l=this.ledger;
    const job=await l.claimJob(clock());if(!job)return false;
    const checkLease=()=>l.requireTrainingLease(job.job,job.lease,clock);
    try {
      // Provider-independent role ports. CI executes two distinct subprocesses.
      await checkLease();
      const candidate=await this.executor.train(job.body,job.dataset);
      need(typeof candidate==="string"&&bytes(candidate).length<=LIMITS.artifactBytes,"invalid_candidate");
      const artifact=await sha(candidate);
      await checkLease();
      const report=await this.evaluator.evaluate(job.body,job.dataset,candidate);
      need(reportValid(report)||report?.accepted===0&&report?.production_eligible===false,"invalid_evaluation");
      // The archive lookup can yield. Recheck at the write boundary, then
      // use the existing lease CAS before making any artifact publishable.
      await putImmutable(this.archive,"models/"+artifact,candidate,LIMITS.artifactBytes,checkLease);
      await l.evaluated(job.job,job.lease,clock(),artifact,report);
      return true;
    } catch(e) {await l.fail(job.job,job.lease,clock());return false;}
  }
  async verifyManifest(id) {
    const envelope=await readArtifact(this.archive,"manifests/"+id,id);
    const parsed=JSON.parse(envelope);
    need(isDigest(parsed.manifest?.artifact),"untrusted_manifest",503);
    const model=await readArtifact(this.archive,"models/"+parsed.manifest.artifact,parsed.manifest.artifact);
    return (await verifyBundle({schema:SCHEMA,manifest_id:id,envelope,model},this.publisher)).manifest;
  }
  async publish(clock){
    const l=this.ledger;
    const job=await l.startPublication(clock());if(!job)return false;
    const attempt=job.publication_tries;
    try{
      const old=await l.active(), report=JSON.parse(job.report);
      let previous=null;
      if(old.manifest)previous=await this.verifyManifest(old.manifest);
      if(!promotion(report,old.report?JSON.parse(old.report):null)){
        await l.reject(job.job,"fixture_promotion_gate",attempt);return false;
      }
      await readArtifact(this.archive,"models/"+job.artifact,job.artifact);
      const snapshot=await l.one("SELECT holdout FROM staging_snapshots WHERE dataset=?",job.dataset);
      if(previous)need(previous.holdout===snapshot.holdout,"evaluation_cohort_changed",503);
      const manifest={schema:SCHEMA,spec:MODEL_SPEC,source:"generated_fixture",production_eligible:false,
        dataset:job.dataset,artifact:job.artifact,holdout:snapshot.holdout,evaluation:report,previous:old.manifest,
        requires_local_authorization:true};
      if(this.fixtureValiditySeconds!==null){
        const issued=clock();
        Object.assign(manifest,{schema:TIMED_MANIFEST_SCHEMA,issued_at:issued,
          expires_at:issued+this.fixtureValiditySeconds});
        need(manifestCurrent(manifest,issued),"invalid_fixture_validity");
      }
      const content=canonical(manifest),signature=await this.publisher.sign(content);
      need(await this.publisher.verify(content,signature),"signature_failure",503);
      const envelope=canonical({manifest,signature}),id=await sha(envelope);
      await putImmutable(this.archive,"manifests/"+id,envelope);
      await this.verifyManifest(id);
      if(manifest.schema===TIMED_MANIFEST_SCHEMA)
        need(manifestCurrent(manifest,clock()),"fixture_manifest_not_current",409);
      const published=await l.promote(job.job,id,old,attempt);
      if(!published)await l.publicationFailure(job.job,attempt);
      return published;
    }catch(error){await l.publicationFailure(job.job,attempt);throw error;}
  }
  async #canRestore(id,clock){
    try {
      const manifest=await this.verifyManifest(id);
      return manifest.schema!==TIMED_MANIFEST_SCHEMA||
        (typeof clock==="function"&&manifestCurrent(manifest,clock()));
    } catch {return false;}
  }
  async rollback(clock){
    const old=await this.ledger.active();if(!old.manifest)return false;
    const candidates=await this.ledger.all(`SELECT h.current AS manifest FROM staging_history h JOIN staging_models m
      ON h.current=m.manifest WHERE h.current<>? AND m.state='eligible' ORDER BY h.generation DESC`,old.manifest);
    let previous=null;
    for(const r of candidates){
      if(await this.#canRestore(r.manifest,clock)){previous=r.manifest;break;}
    }
    return this.ledger.invalidate(old.manifest,previous,old);
  }
  async invalidateEvidence(receipt,reason,clock){
    await this.ledger.invalidateEvidence(receipt,reason);
    const old=await this.ledger.active();
    if(old.manifest)return;
    const candidates=await this.ledger.all(`SELECT h.current AS manifest FROM staging_history h JOIN staging_models m
      ON h.current=m.manifest WHERE m.state='eligible' ORDER BY h.generation DESC`);
    for(const r of candidates){
      if(!await this.#canRestore(r.manifest,clock))continue;
      if(await this.ledger.restore(r.manifest,old))break;
    }
  }
  async snapshot(id,clock){
    need(isDigest(id),"invalid_manifest");
    const r=await this.ledger.one("SELECT state FROM staging_models WHERE manifest=?",id);
    need(r?.state==="eligible","model_not_eligible",404);
    const m=await this.verifyManifest(id);
    const bundle={schema:SCHEMA,manifest_id:id,
      envelope:await readArtifact(this.archive,"manifests/"+id,id),
      model:await readArtifact(this.archive,"models/"+m.artifact,m.artifact)};
    const latest=await this.ledger.one("SELECT state FROM staging_models WHERE manifest=?",id);
    need(latest?.state==="eligible","model_not_eligible",404);
    // Historical verification is separate from current delivery. Check the
    // trusted clock after the last asynchronous read, immediately before return.
    if(m.schema===TIMED_MANIFEST_SCHEMA)
      need(typeof clock==="function"&&manifestCurrent(m,clock()),"fixture_manifest_not_current",409);
    return bundle;
  }
  async recommendation(raw,clock) {
    const current=await this.ledger.active();
    if(!current.manifest||current.state!=="eligible")return null;
    const m=await this.verifyManifest(current.manifest);
    const model=JSON.parse(await readArtifact(this.archive,"models/"+m.artifact,m.artifact));
    const prediction=predictFixture(model,raw.x);
    if(!prediction)return null;
    // Re-read the authoritative pointer; never knowingly deliver an invalidated
    // or superseded model after asynchronous archive verification.
    const latest=await this.ledger.active();
    if(latest.generation!==current.generation||latest.manifest!==current.manifest||latest.state!=="eligible")return null;
    if(m.schema===TIMED_MANIFEST_SCHEMA&&
      (typeof clock!=="function"||!manifestCurrent(m,clock())))return null;
    return {schema:SCHEMA,source:"generated_fixture",production_eligible:false,
      manifest:current.manifest,artifact:m.artifact,configuration:[...raw.x],...prediction,
      requires_local_authorization:true};
  }
}
export function predictFixture(model,x){
  need(Array.isArray(x)&&x.length===6&&x.every(v=>Number.isFinite(v)&&v>=0&&v<=10000),"invalid_fixture_vector");
  need(model.source==="generated_fixture"&&model.production_eligible===false&&model.k===8&&
    Array.isArray(model.scale)&&model.scale.length===6&&Array.isArray(model.training)&&
    model.training.length>=8&&model.training.length<=LIMITS.cells,"invalid_model");
  const ns=model.training.map(r=>({d:Math.sqrt(x.reduce((s,v,i)=>s+((v-r.x[i])/Math.max(1,model.scale[i][1]-model.scale[i][0]))**2,0)/6),y:r.y}))
    .sort((a,b)=>a.d-b.d||a.y-b.y).slice(0,8);
  const d=ns[0].d,cal=model.calibration;
  if(!Number.isFinite(d)||!cal||d>cal.max_nearest_distance)return null;
  const ws=ns.map(n=>Math.exp(-(n.d-d)/.23));
  const score=ns.reduce((s,n,i)=>s+ws[i]*n.y,0)/ws.reduce((a,b)=>a+b,0);
  if(!Number.isFinite(score)||!Number.isFinite(cal.absolute_error_radius))return null;

  return {prediction:score,lower:Math.max(0,score-cal.absolute_error_radius),upper:score+cal.absolute_error_radius,distance:d};
}
export async function consume(batch,ledger,now){
  // At-least-once delivery: queue messages contain a wake-up pointer only.
  // Durable results are always authoritative, even if a notification is lost.
  need(batch.messages.length<=LIMITS.maxQueueBatch,"queue_batch_budget");
  for(const message of batch.messages){
    const m=message.body;
    if(!m||m.schema!==SCHEMA||m.kind!=="evidence-changed"||!Number.isSafeInteger(m.sequence)||m.sequence<=0){message.ack();continue;}
    try{await ledger.reconcile(now);await ledger.acknowledgeWake(m.sequence);await ledger.recoverQueueFailures();message.ack();}
    catch{if((message.attempts??1)>=3){await ledger.recordQueueFailure(m.sequence,message.attempts);message.ack();}
      else message.retry({delaySeconds:Math.min(60,2**(message.attempts??1))});}
  }
}

/** One bounded coordinator turn. The executor can run outside the Worker.
 * Reconciliation is independent of the queue, so losing a wake cannot lose work.
 * No infinite polling loop, no network/credential configuration here.
 */
export async function advance({ledger,orchestrator,queue,clock}) {
  await ledger.flush(queue,clock()).catch(()=>false);
  await ledger.reconcile(clock());
  await ledger.recoverQueueFailures();
  let trained=false,published=false,publicationFailed=false;
  const job=await ledger.one("SELECT state FROM staging_jobs WHERE state IN('pending','running','evaluated')");
  if(job?.state==="pending")trained=await orchestrator.train(clock);
  if(job?.state==="evaluated"||trained){try{published=await orchestrator.publish(clock);}catch{publicationFailed=true;}}
  return {trained,published,publicationFailed,status:await ledger.status()};
}
