import {SCHEMA,MODEL_SPEC,LIMITS,need,exact,canonical,bytes,sha,hash,token,tick,isDigest,identity,contribution,fixtures} from "./contracts.mjs";

export class Ledger {
  constructor(db) {this.db=db;}
  p(sql,...args){return this.db.prepare(sql).bind(...args);}
  async one(sql,...args){return this.p(sql,...args).first();}
  async all(sql,...args){return (await this.p(sql,...args).all()).results;}
  async run(sql,...args){return this.p(sql,...args).run();}
  async batch(statements){return this.db.batch(statements);}
  async ready(){need((await this.one("SELECT version FROM staging_schema")).version===1,"schema_mismatch",503);}
  async allowRequest(now){
    const window=Math.floor(tick(now)/60);
    const r=await this.one(`UPDATE staging_request_budget SET used=CASE WHEN window=? THEN used+1 ELSE 1 END,window=?
      WHERE singleton=1 AND (window<? OR (window=? AND used<?)) RETURNING used`,
      window,window,window,window,LIMITS.requestsPerMinute);
    return !!r;
  }
  async recordQueueFailure(sequence,attempts){
    need(Number.isSafeInteger(sequence)&&sequence>0&&Number.isInteger(attempts)&&attempts>=3&&attempts<=100,"invalid_queue_failure");
    await this.run(`INSERT INTO staging_queue_failures(sequence,attempts) VALUES(?,?)
      ON CONFLICT(sequence) DO UPDATE SET attempts=MAX(attempts,excluded.attempts)`,sequence,attempts);
  }
  async recoverQueueFailures(){
    await this.run("UPDATE staging_queue_failures SET recovered=1 WHERE recovered=0");
  }
  async control(){return this.one("SELECT * FROM staging_control WHERE singleton=1");}
  async pause({ingestion,training,publication}) {
    for(const v of [ingestion,training,publication]) need(typeof v==="boolean","invalid_pause");
    await this.run("UPDATE staging_control SET ingestion_paused=?,training_paused=?,publication_paused=? WHERE singleton=1",+ingestion,+training,+publication);
  }
  async claim(raw,now,purpose="explore") {
    tick(now);need(["explore","validation","drift"].includes(purpose),"unknown_repetition_reason");
    const i=await identity(raw), lease=token(), leaseHash=await sha(lease), attempt=token();
    const res=await this.batch([
      this.p("UPDATE staging_attempts SET state='expired' WHERE cell=? AND state='leased' AND expires<=?",i.cell,now),
      this.p(`INSERT OR IGNORE INTO staging_cells SELECT ?,?,?
        WHERE (SELECT COUNT(*) FROM staging_cells)<? AND (SELECT ingestion_paused FROM staging_control)=0`,
        i.cell,i.context,i.descriptor,LIMITS.cells),
      this.p(`INSERT INTO staging_attempts(attempt,cell,purpose,lease_hash,expires,state)
        SELECT ?,?,?,?,?, 'leased' FROM staging_cells c
        WHERE c.cell=? AND c.descriptor=? AND (SELECT ingestion_paused FROM staging_control)=0
        AND (SELECT COUNT(*) FROM staging_attempts)<?
        AND NOT EXISTS(SELECT 1 FROM staging_attempts WHERE cell=c.cell AND state='leased')
        AND (SELECT COUNT(*) FROM staging_attempts WHERE cell=c.cell AND purpose=?)<2
        AND ((?='explore' AND NOT EXISTS(SELECT 1 FROM staging_attempts WHERE cell=c.cell AND state IN('complete','review')))
          OR (?<>'explore' AND EXISTS(SELECT 1 FROM staging_results WHERE cell=c.cell AND eligibility='fixture')
            AND NOT EXISTS(SELECT 1 FROM staging_attempts WHERE cell=c.cell AND purpose=? AND state IN('complete','review'))))
        RETURNING attempt`,attempt,i.cell,purpose,leaseHash,now+LIMITS.ttl,i.cell,i.descriptor,LIMITS.attempts,purpose,purpose,purpose,purpose)
    ]);
    if(!res[2].results?.length)return null;
    return {cell:i.cell,attempt,lease,expires:now+LIMITS.ttl,source:"generated_fixture",production_eligible:false};
  }
  async submit(raw,attempt,lease,now) {
    tick(now);need(isDigest(attempt)&&isDigest(lease),"invalid_reservation");
    const row=contribution(raw),{outcome,target,...description}=row,i=await identity(description);
    const leaseHash=await sha(lease),body=canonical(row),receipt=await hash({attempt,payload:row});
    // The guarded insert and subsequent transition/outbox share one D1 transaction.
    await this.batch([
      this.p(`INSERT OR IGNORE INTO staging_results
        SELECT ?,a.attempt,a.cell,?,?,CASE WHEN a.purpose<>'explore' THEN 'repeat'
          WHEN ? IN('failed','interrupted') THEN 'review' ELSE 'fixture' END
        FROM staging_attempts a WHERE a.attempt=? AND a.cell=? AND a.lease_hash=? AND a.state='leased'
        AND a.expires>? AND (SELECT ingestion_paused FROM staging_control)=0`,
        receipt,body,outcome,outcome,attempt,i.cell,leaseHash,now),
      this.p(`UPDATE staging_attempts SET receipt=?,state=CASE WHEN ? IN('failed','interrupted') THEN 'review' ELSE 'complete' END
        WHERE attempt=? AND state='leased' AND EXISTS(SELECT 1 FROM staging_results WHERE receipt=? AND attempt=?)`,
        receipt,outcome,attempt,receipt,attempt),
      this.p(`INSERT OR IGNORE INTO staging_events(receipt) SELECT receipt FROM staging_results WHERE receipt=? AND eligibility='fixture'`,receipt),
      this.p(`INSERT OR IGNORE INTO staging_profiles
        SELECT r.receipt,c.context,c.cell,json_extract(r.payload,'$.target') FROM staging_results r
        JOIN staging_cells c ON c.cell=r.cell WHERE r.receipt=? AND r.eligibility='fixture' AND r.outcome='ok'`,receipt),
      this.p(`INSERT OR IGNORE INTO staging_profile_history
        SELECT p.profile,p.context,b.profile,p.profile,'fixture_improvement' FROM staging_profiles p
        LEFT JOIN staging_best_profiles b ON b.context=p.context
        LEFT JOIN staging_profiles old ON old.profile=b.profile WHERE p.profile=?
        AND NOT EXISTS(SELECT 1 FROM staging_invalidations WHERE receipt=p.profile)
        AND (old.profile IS NULL OR p.score>old.score)`,receipt),
      this.p(`INSERT INTO staging_best_profiles(context,profile)
        SELECT p.context,p.profile FROM staging_profiles p WHERE p.profile=?
        AND NOT EXISTS(SELECT 1 FROM staging_invalidations WHERE receipt=p.profile)
        ON CONFLICT(context) DO UPDATE SET profile=excluded.profile
        WHERE staging_best_profiles.profile IS NULL OR
        (SELECT score FROM staging_profiles WHERE profile=excluded.profile)>
        (SELECT score FROM staging_profiles WHERE profile=staging_best_profiles.profile)`,receipt)
    ]);
    const result=await this.one(`SELECT r.receipt,r.payload,r.eligibility FROM staging_results r
      JOIN staging_attempts a ON a.attempt=r.attempt WHERE r.attempt=? AND a.lease_hash=?`,attempt,leaseHash);
    need(result&&result.receipt===receipt&&result.payload===body,"expired_or_conflicting_submission",409);
    return {receipt,eligibility:result.eligibility,production_eligible:false};
  }
  async receipt(attempt,lease) {
    need(isDigest(attempt)&&isDigest(lease),"invalid_reservation");
    const r=await this.one(`SELECT r.receipt,r.eligibility,r.outcome FROM staging_results r
      JOIN staging_attempts a ON a.attempt=r.attempt WHERE a.attempt=? AND a.lease_hash=?`,attempt,await sha(lease));
    return r||null;
  }
  async flush(queue,now) {
    tick(now);
    const r=await this.one("SELECT COALESCE(MAX(sequence),0) AS seq FROM staging_events");
    // Reserve the wake in one conditional D1 update before the network
    // send. Otherwise a fast consumer can acknowledge before last_sent
    // advances, and concurrent producers can both send the same wake.
    // sent_at=-1 marks a failed/ambiguous send as immediately retryable,
    // also by a flush that read an older maximum: it resends the reserved
    // newer sequence, never its own stale one.
    const claimed=await this.one(`UPDATE staging_signal SET last_sent=MAX(last_sent,?),sent_at=?
      WHERE singleton=1 AND last_consumed<MAX(last_sent,?) AND (last_sent<=? OR sent_at=-1)
      AND (last_sent<=last_consumed OR sent_at=-1 OR sent_at<=?)
      RETURNING last_sent`,r.seq,now,r.seq,r.seq,now-60);
    if(!claimed)return false;
    const seq=claimed.last_sent;
    try{
      await queue.send({schema:SCHEMA,kind:"evidence-changed",sequence:seq});
    }catch(error){
      // A newer reservation or acknowledged delivery must not be reset
      // by the failure of an older send. If this update itself fails, the
      // durable reservation expires normally after 60 seconds, and the
      // caller still receives the original queue error.
      await this.run(`UPDATE staging_signal SET sent_at=-1 WHERE singleton=1
        AND last_sent=? AND sent_at=? AND last_consumed<?`,seq,now,seq).catch(()=>{});
      throw error;
    }
    return true;
  }
  async acknowledgeWake(sequence) {
    need(Number.isSafeInteger(sequence)&&sequence>0,"invalid_event");
    await this.run("UPDATE staging_signal SET last_consumed=MAX(last_consumed,MIN(?,last_sent)) WHERE singleton=1",sequence);
  }
  async reconcile(now) {
    tick(now);
    await this.run(`UPDATE staging_jobs SET state=CASE WHEN tries>=? THEN 'failed' ELSE 'pending' END,
      reason='expired_lease',lease_hash=NULL,expires=NULL WHERE state='running' AND expires<=?`,LIMITS.trainingTries,now);
    if((await this.control()).training_paused)return null;
    const active=await this.one("SELECT job FROM staging_jobs WHERE state IN('pending','running','evaluated')");
    if(active)return active.job;
    const results=await this.all(`SELECT r.receipt,r.payload,
      (SELECT COALESCE(MAX(sequence),0) FROM staging_events) AS revision
      FROM staging_results r WHERE r.eligibility='fixture'
      AND NOT EXISTS(SELECT 1 FROM staging_invalidations i WHERE i.receipt=r.receipt) ORDER BY r.cell`);
    const rows=results.map(r=>JSON.parse(r.payload));
    const revision=results[0]?.revision??0;
    need(rows.length<=LIMITS.cells,"cell_budget_exceeded",503);
    const holdout=rows.filter(x=>x.split!=="train");
    const holdoutComplete=[8,9,10,11].every(g=>holdout.filter(x=>x.group===g).length===18);
    const trainingGroups=new Set(rows.filter(x=>x.split==="train"&&x.outcome==="ok").map(x=>x.group));
    if(!holdoutComplete||trainingGroups.size<8)return null;
    const body=canonical({schema:SCHEMA,source:"generated_fixture",rows});
    need(bytes(body).length<=LIMITS.snapshotBytes,"snapshot_budget_exceeded",503);
    const dataset=await sha(body), holdoutKey=await hash(holdout);
    const previous=await this.one("SELECT dataset,rows,holdout,revision FROM staging_snapshots ORDER BY revision DESC LIMIT 1");
    if(previous){
      // An altered holdout requires a new reviewed evaluation cohort; do not
      // silently change the target against which models are compared.
      if(previous.holdout!==holdoutKey)return null;
      const invalidated=await this.one(`SELECT COUNT(*) AS n FROM staging_snapshot_members m
        JOIN staging_invalidations i ON i.receipt=m.receipt WHERE m.dataset=?`,previous.dataset);
      if(!invalidated.n&&rows.length-previous.rows<LIMITS.minNew)return null;
    }
    const job=await hash({dataset,spec:MODEL_SPEC});
    const result=await this.batch([
      this.p(`INSERT OR IGNORE INTO staging_snapshots SELECT ?,?,?,?,?,?
        WHERE (SELECT training_paused FROM staging_control)=0
        AND NOT EXISTS(SELECT 1 FROM staging_jobs WHERE state IN('pending','running','evaluated'))
        AND (SELECT COUNT(*) FROM staging_jobs WHERE created>=? AND created<?)<?
        AND NOT EXISTS(SELECT 1 FROM staging_snapshots WHERE dataset=?)
        AND (SELECT COALESCE(MAX(sequence),0) FROM staging_events)=?
        AND COALESCE((SELECT MAX(revision) FROM staging_snapshots),0)=?`,
        dataset,body,rows.length,holdoutKey,now,revision,Math.floor(now/86400)*86400,(Math.floor(now/86400)+1)*86400,LIMITS.jobsPerDay,dataset,revision,previous?.revision??0),
      this.p(`INSERT OR IGNORE INTO staging_snapshot_members(dataset,receipt)
        SELECT ?,j.value FROM json_each(?) j WHERE EXISTS(SELECT 1 FROM staging_snapshots WHERE dataset=?)`,
        dataset,canonical(results.map(r=>r.receipt)),dataset),
      this.p(`INSERT OR IGNORE INTO staging_jobs(job,dataset,spec,state,created)
        SELECT ?,?,?,'pending',? FROM staging_snapshots WHERE dataset=?
        AND NOT EXISTS(SELECT 1 FROM staging_jobs WHERE state IN('pending','running','evaluated')) RETURNING job`,
        job,dataset,MODEL_SPEC,now,dataset)
    ]);
    return result[2].results?.[0]?.job??null;
  }
  async claimJob(now) {
    tick(now);
    const lease=token(),leaseHash=await sha(lease);
    const r=await this.one(`UPDATE staging_jobs SET state='running',tries=tries+1,lease_hash=?,expires=?
      WHERE job=(SELECT job FROM staging_jobs WHERE state='pending' AND retry_after<=? ORDER BY created,job LIMIT 1)
      AND tries<? AND (SELECT training_paused FROM staging_control)=0 RETURNING job,dataset,tries`,leaseHash,now+LIMITS.trainingLease,now,LIMITS.trainingTries);
    if(!r)return null;
    const s=await this.one("SELECT body,holdout FROM staging_snapshots WHERE dataset=?",r.dataset);
    need(await sha(s.body)===r.dataset,"snapshot_corruption",503);
    return {...r,lease,body:s.body,holdout:s.holdout};
  }
  async requireTrainingLease(job,lease,clock) {
    const current=await this.one(`SELECT expires FROM staging_jobs
      WHERE job=? AND state='running' AND lease_hash=?`,job,await sha(lease));
    const now=tick(clock());
    need(current&&current.expires>now,"stale_training_lease",409);
  }
  async evaluated(job,lease,now,artifact,report) {
    tick(now);need(isDigest(job)&&isDigest(lease)&&isDigest(artifact),"invalid_job");
    const r=await this.one(`UPDATE staging_jobs SET state='evaluated',artifact=?,report=?,lease_hash=NULL,expires=NULL
      WHERE job=? AND state='running' AND lease_hash=? AND expires>? RETURNING job`,
      artifact,canonical(report),job,await sha(lease),now);
    need(r,"stale_training_lease",409);
  }
  async fail(job,lease,now) {
    tick(now);
    await this.run(`UPDATE staging_jobs SET state=CASE WHEN tries>=? THEN 'failed' ELSE 'pending' END,
      reason='executor_failure',retry_after=?+5*tries,lease_hash=NULL,expires=NULL WHERE job=? AND state='running' AND lease_hash=? AND expires>?`,
      LIMITS.trainingTries,now,job,await sha(lease),now);
  }
  async active() {
    return this.one(`SELECT a.generation,a.manifest,m.artifact,m.report,m.state FROM staging_active a
      LEFT JOIN staging_models m ON m.manifest=a.manifest WHERE a.singleton=1`);
  }
  async startPublication(now){
    tick(now);
    await this.run(`UPDATE staging_jobs SET state='failed',reason='publication_retry_exhausted'
      WHERE state='evaluated' AND publication_tries>=? AND publish_after<=?`,LIMITS.publicationTries,now);
    return this.one(`UPDATE staging_jobs SET publication_tries=publication_tries+1,
      publish_after=?+?*(publication_tries+1)
      WHERE state='evaluated' AND publish_after<=? AND publication_tries<?
      AND (SELECT publication_paused FROM staging_control)=0 RETURNING *`,
      now,LIMITS.publicationBackoff,now,LIMITS.publicationTries);
  }
  async publicationFailure(job,attempt){
    await this.run(`UPDATE staging_jobs SET state=CASE WHEN publication_tries>=? THEN 'failed' ELSE 'evaluated' END,
      reason='publication_failure' WHERE job=? AND state='evaluated' AND publication_tries=?`,
      LIMITS.publicationTries,job,attempt);
  }
  async reject(job,reason,attempt) {
    await this.run("UPDATE staging_jobs SET state='rejected',reason=? WHERE job=? AND state='evaluated' AND publication_tries=?",reason,job,attempt);
  }
  async promote(job,manifest,old,attempt) {
    // All writes are guarded by the same generation. A stale promoter cannot
    // replace a newer pointer. No model history is overwritten.
    const r=await this.batch([
      this.p(`INSERT OR IGNORE INTO staging_models(manifest,artifact,job,report,state)
        SELECT ?,artifact,job,report,'eligible' FROM staging_jobs WHERE job=? AND state='evaluated' AND publication_tries=?
        AND (SELECT publication_paused FROM staging_control)=0 AND (SELECT generation FROM staging_active)=?`,
        manifest,job,attempt,old.generation),
      this.p(`UPDATE staging_active SET manifest=?,generation=generation+1 WHERE singleton=1 AND generation=?
        AND (SELECT publication_paused FROM staging_control)=0
        AND EXISTS(SELECT 1 FROM staging_models WHERE manifest=? AND job=? AND state='eligible')
        AND EXISTS(SELECT 1 FROM staging_jobs WHERE job=? AND state='evaluated' AND publication_tries=?) RETURNING generation`,
        manifest,old.generation,manifest,job,job,attempt),
      this.p(`INSERT INTO staging_history SELECT generation,?,manifest,'qualified_fixture_promotion' FROM staging_active
        WHERE generation=? AND manifest=? AND EXISTS(SELECT 1 FROM staging_jobs WHERE job=? AND state='evaluated' AND publication_tries=?)`,
        old.manifest,old.generation+1,manifest,job,attempt),
      this.p(`UPDATE staging_jobs SET state='published',manifest=?,reason=NULL WHERE job=? AND state='evaluated' AND publication_tries=?
        AND EXISTS(SELECT 1 FROM staging_active WHERE generation=? AND manifest=?)`,manifest,job,attempt,old.generation+1,manifest)
    ]);
    return !!r[1].results?.length;
  }
  async invalidate(manifest,previous,old) {
    need(isDigest(manifest)&&old.manifest===manifest,"not_current",409);
    if(previous!==null)need(isDigest(previous),"invalid_rollback");
    const r=await this.batch([
      this.p(`UPDATE staging_active SET manifest=?,generation=generation+1 WHERE generation=? AND manifest=?
        AND (? IS NULL OR EXISTS(SELECT 1 FROM staging_models WHERE manifest=? AND state='eligible')) RETURNING generation`,
        previous,old.generation,manifest,previous,previous),
      this.p(`UPDATE staging_models SET state='quarantined' WHERE manifest=? AND
        EXISTS(SELECT 1 FROM staging_active WHERE generation=? AND manifest IS ?)`,manifest,old.generation+1,previous),
      this.p(`INSERT INTO staging_history SELECT generation,?,manifest,'fixture_quarantine_rollback' FROM staging_active
        WHERE generation=? AND manifest IS ?`,manifest,old.generation+1,previous)
    ]);
    return !!r[0].results?.length;
  }

  async availability(raw,now){
    tick(now);const i=await identity(raw);
    const r=await this.one(`SELECT COUNT(*) AS attempts,
      COALESCE(MAX(CASE WHEN state='leased' AND expires>? THEN 1 ELSE 0 END),0) AS reserved,
      COALESCE(MAX(CASE WHEN state IN('complete','review') THEN 1 ELSE 0 END),0) AS reviewed
      FROM staging_attempts WHERE cell=?`,now,i.cell);
    return {schema:SCHEMA,cell:i.cell,available:!r.reserved&&!r.reviewed&&r.attempts<2,
      attempts:r.attempts,production_eligible:false};
  }
  async profile(raw){
    const i=await identity(raw);
    const p=await this.one(`SELECT p.profile,p.context,p.score,r.payload FROM staging_best_profiles b
      JOIN staging_profiles p ON p.profile=b.profile JOIN staging_results r ON r.receipt=p.profile
      WHERE b.context=? AND NOT EXISTS(SELECT 1 FROM staging_invalidations WHERE receipt=p.profile)`,i.context);
    if(!p)return null;
    return {schema:SCHEMA,source:"generated_fixture",production_eligible:false,profile:p.profile,
      context:p.context,configuration:JSON.parse(p.payload).x,score:p.score,
      qualification_scope:"deterministic_fixture_only",requires_local_authorization:true};
  }
  async invalidateEvidence(receipt,reason){
    need(isDigest(receipt)&&["fixture_integrity","fixture_drift","fixture_provenance"].includes(reason),"invalid_invalidation");
    const r=await this.one("SELECT receipt FROM staging_results WHERE receipt=? AND eligibility='fixture'",receipt);
    need(r,"unknown_eligible_receipt",404);
    await this.batch([
      this.p("INSERT OR IGNORE INTO staging_invalidations VALUES(?,?)",receipt,reason),
      this.p("INSERT OR IGNORE INTO staging_events(receipt,kind) VALUES(?,'invalidation')",receipt),
      this.p(`INSERT OR IGNORE INTO staging_profile_history
        SELECT 'invalidate:'||?,b.context,b.profile,
        (SELECT p.profile FROM staging_profiles p WHERE p.context=b.context
          AND NOT EXISTS(SELECT 1 FROM staging_invalidations i WHERE i.receipt=p.profile)
          ORDER BY p.score DESC,p.profile LIMIT 1),'fixture_invalidation'
        FROM staging_best_profiles b WHERE b.profile=?`,receipt,receipt),
      this.p(`UPDATE staging_best_profiles SET profile=(SELECT current FROM staging_profile_history WHERE event='invalidate:'||?)
        WHERE profile=?`,receipt,receipt),
      this.p(`UPDATE staging_jobs SET state='failed',reason='evidence_invalidated',lease_hash=NULL,expires=NULL
        WHERE state IN('pending','running','evaluated') AND dataset IN(SELECT dataset FROM staging_snapshot_members WHERE receipt=?)`,receipt),
      this.p(`UPDATE staging_models SET state='quarantined' WHERE job IN(SELECT job FROM staging_jobs
        WHERE dataset IN(SELECT dataset FROM staging_snapshot_members WHERE receipt=?))`,receipt),
      this.p(`INSERT INTO staging_history SELECT generation+1,manifest,NULL,'fixture_evidence_invalidated'
        FROM staging_active WHERE manifest IN(SELECT manifest FROM staging_models WHERE state='quarantined')`),
      this.p(`UPDATE staging_active SET manifest=NULL,generation=generation+1
        WHERE manifest IN(SELECT manifest FROM staging_models WHERE state='quarantined')`)
    ]);
  }
  async restore(manifest,old){
    need(isDigest(manifest)&&old.manifest===null,"restore_requires_empty_pointer",409);
    const r=await this.batch([
      this.p(`UPDATE staging_active SET manifest=?,generation=generation+1 WHERE generation=? AND manifest IS NULL
        AND (SELECT publication_paused FROM staging_control)=0
        AND EXISTS(SELECT 1 FROM staging_models WHERE manifest=? AND state='eligible') RETURNING generation`,manifest,old.generation,manifest),
      this.p(`INSERT INTO staging_history SELECT generation,NULL,manifest,'verified_fixture_restore'
        FROM staging_active WHERE generation=? AND manifest=?`,old.generation+1,manifest)
    ]);
    return !!r[0].results?.length;
  }
  async status(){
    const counts=await this.one(`SELECT (SELECT COUNT(*) FROM staging_cells) AS cells,
      (SELECT COUNT(*) FROM staging_results r WHERE eligibility='fixture'
        AND NOT EXISTS(SELECT 1 FROM staging_invalidations i WHERE i.receipt=r.receipt)) AS eligible,
      (SELECT COUNT(*) FROM staging_invalidations) AS invalidated,
      (SELECT COUNT(*) FROM staging_results WHERE eligibility='review') AS review,
      (SELECT COUNT(*) FROM staging_jobs) AS jobs,
      (SELECT COUNT(*) FROM staging_jobs WHERE state='pending') AS training_pending,
      (SELECT COUNT(*) FROM staging_jobs WHERE state='running') AS training_running,
      (SELECT COUNT(*) FROM staging_jobs WHERE state='evaluated') AS publication_pending,
      (SELECT COUNT(*) FROM staging_jobs WHERE state='rejected') AS rejected_models,
      (SELECT COUNT(*) FROM staging_jobs WHERE state='failed') AS failed_jobs,
      (SELECT COUNT(*) FROM staging_queue_failures WHERE recovered=0) AS unreconciled_queue_failures`);
    return {schema:SCHEMA,source:"generated_fixture",production_eligible:false,...counts,
      active:await this.active(),control:await this.control()};
  }
  async suggest(groups,now) {
    tick(now);
    if((await this.control()).ingestion_paused)return null;
    const rows=fixtures(groups);
    // Advisory snapshot only. The existing atomic claim transaction still
    // controls admission, including races and expiry/retry boundaries.
    const states=await this.all(`SELECT c.cell,COUNT(a.attempt) AS attempts,
      SUM(CASE WHEN a.purpose='explore' THEN 1 ELSE 0 END) AS explored,
      MAX(CASE WHEN a.state='leased' AND a.expires>? THEN 1 ELSE 0 END) AS reserved,
      MAX(CASE WHEN a.state IN('complete','review') THEN 1 ELSE 0 END) AS reviewed
      FROM staging_cells c LEFT JOIN staging_attempts a ON a.cell=c.cell GROUP BY c.cell`,now);
    if(states.reduce((n,s)=>n+s.attempts,0)>=LIMITS.attempts)return null;
    const known=new Map(states.map(s=>[s.cell,s]));
    for(const row of rows){
      const {outcome,target,...d}=row;const i=await identity(d),state=known.get(i.cell);
      if(state ? state.reserved||state.reviewed||state.explored>=2 : states.length>=LIMITS.cells)continue;
      return {descriptor:d,cell:i.cell,reason:"unexplored_fixture_cell",requires_local_authorization:true,production_eligible:false};
    }
    return null;
  }
}
