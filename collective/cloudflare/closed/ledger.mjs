import {SCHEMA,MODEL_SPEC,LIMITS,need,exact,canonical,bytes,sha,hash,token,tick,isDigest,identity,contribution,fixtures} from "./contracts.mjs";

export class Ledger {
  constructor(db) {this.db=db;}
  p(sql,...args){return this.db.prepare(sql).bind(...args);}
  async one(sql,...args){return this.p(sql,...args).first();}
  async all(sql,...args){return (await this.p(sql,...args).all()).results;}
  async run(sql,...args){return this.p(sql,...args).run();}
  async batch(statements){return this.db.batch(statements);}
  async ready(){need((await this.one("SELECT version FROM staging_schema")).version===1,"schema_mismatch",503);}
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
      this.p(`INSERT OR IGNORE INTO staging_events(receipt) SELECT receipt FROM staging_results WHERE receipt=? AND eligibility='fixture'`,receipt)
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
    const s=await this.one("SELECT * FROM staging_signal");
    if(r.seq<=s.last_consumed)return false;
    // Coalesce wake-ups while an earlier message is outstanding. A lost
    // notification can be regenerated after the bounded wake lease.
    if(s.last_sent>s.last_consumed&&now-s.sent_at<60)return false;
    await queue.send({schema:SCHEMA,kind:"evidence-changed",sequence:r.seq});
    await this.run("UPDATE staging_signal SET last_sent=MAX(last_sent,?),sent_at=? WHERE singleton=1",r.seq,now);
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
    const results=await this.all("SELECT payload FROM staging_results WHERE eligibility='fixture' ORDER BY cell");
    const rows=results.map(r=>JSON.parse(r.payload));
    need(rows.length<=LIMITS.cells,"cell_budget_exceeded",503);
    const holdout=rows.filter(x=>x.split!=="train");
    const holdoutComplete=[8,9,10,11].every(g=>holdout.filter(x=>x.group===g).length===18);
    const trainingGroups=new Set(rows.filter(x=>x.split==="train"&&x.outcome==="ok").map(x=>x.group));
    if(!holdoutComplete||trainingGroups.size<8)return null;
    const body=canonical({schema:SCHEMA,source:"generated_fixture",rows});
    need(bytes(body).length<=LIMITS.snapshotBytes,"snapshot_budget_exceeded",503);
    const dataset=await sha(body), holdoutKey=await hash(holdout);
    const previous=await this.one("SELECT rows,holdout FROM staging_snapshots ORDER BY rowid DESC LIMIT 1");
    if(previous&&(previous.holdout!==holdoutKey||rows.length-previous.rows<LIMITS.minNew))return null;
    const job=await hash({dataset,spec:MODEL_SPEC});
    const result=await this.batch([
      this.p(`INSERT OR IGNORE INTO staging_snapshots SELECT ?,?,?,?,?
        WHERE (SELECT training_paused FROM staging_control)=0
        AND NOT EXISTS(SELECT 1 FROM staging_jobs WHERE state IN('pending','running','evaluated'))
        AND (SELECT COUNT(*) FROM staging_jobs WHERE created>=? AND created<?)<?
        AND NOT EXISTS(SELECT 1 FROM staging_snapshots WHERE dataset=?)
        AND COALESCE((SELECT MAX(rows) FROM staging_snapshots),0)<=?`,
        dataset,body,rows.length,holdoutKey,now,Math.floor(now/86400)*86400,(Math.floor(now/86400)+1)*86400,LIMITS.jobsPerDay,dataset,rows.length-LIMITS.minNew),
      this.p(`INSERT OR IGNORE INTO staging_jobs(job,dataset,spec,state,created)
        SELECT ?,?,?,'pending',? FROM staging_snapshots WHERE dataset=?
        AND NOT EXISTS(SELECT 1 FROM staging_jobs WHERE state IN('pending','running','evaluated')) RETURNING job`,
        job,dataset,MODEL_SPEC,now,dataset)
    ]);
    return result[1].results?.[0]?.job??null;
  }
  async claimJob(now) {
    tick(now);
    const lease=token(),leaseHash=await sha(lease);
    const r=await this.one(`UPDATE staging_jobs SET state='running',tries=tries+1,lease_hash=?,expires=?
      WHERE job=(SELECT job FROM staging_jobs WHERE state='pending' ORDER BY created,job LIMIT 1)
      AND tries<? AND (SELECT training_paused FROM staging_control)=0 RETURNING job,dataset,tries`,leaseHash,now+LIMITS.trainingLease,LIMITS.trainingTries);
    if(!r)return null;
    const s=await this.one("SELECT body,holdout FROM staging_snapshots WHERE dataset=?",r.dataset);
    need(await sha(s.body)===r.dataset,"snapshot_corruption",503);
    return {...r,lease,body:s.body,holdout:s.holdout};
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
      reason='executor_failure',lease_hash=NULL,expires=NULL WHERE job=? AND state='running' AND lease_hash=? AND expires>?`,
      LIMITS.trainingTries,job,await sha(lease),now);
  }
  async active() {
    return this.one(`SELECT a.generation,a.manifest,m.artifact,m.report,m.state FROM staging_active a
      LEFT JOIN staging_models m ON m.manifest=a.manifest WHERE a.singleton=1`);
  }
  async reject(job,reason) {
    await this.run("UPDATE staging_jobs SET state='rejected',reason=? WHERE job=? AND state='evaluated'",reason,job);
  }
  async promote(job,manifest,old) {
    // All writes are guarded by the same generation. A stale promoter cannot
    // replace a newer pointer. No model history is overwritten.
    const r=await this.batch([
      this.p(`INSERT OR IGNORE INTO staging_models(manifest,artifact,job,report,state)
        SELECT ?,artifact,job,report,'eligible' FROM staging_jobs WHERE job=? AND state='evaluated'
        AND (SELECT publication_paused FROM staging_control)=0 AND (SELECT generation FROM staging_active)=?`,
        manifest,job,old.generation),
      this.p(`UPDATE staging_active SET manifest=?,generation=generation+1 WHERE singleton=1 AND generation=?
        AND (SELECT publication_paused FROM staging_control)=0
        AND EXISTS(SELECT 1 FROM staging_models WHERE manifest=? AND job=? AND state='eligible')
        AND EXISTS(SELECT 1 FROM staging_jobs WHERE job=? AND state='evaluated') RETURNING generation`,
        manifest,old.generation,manifest,job,job),
      this.p(`INSERT INTO staging_history SELECT generation,?,manifest,'qualified_fixture_promotion' FROM staging_active
        WHERE generation=? AND manifest=? AND EXISTS(SELECT 1 FROM staging_jobs WHERE job=? AND state='evaluated')`,
        old.manifest,old.generation+1,manifest,job),
      this.p(`UPDATE staging_jobs SET state='published',manifest=? WHERE job=? AND state='evaluated'
        AND EXISTS(SELECT 1 FROM staging_active WHERE generation=? AND manifest=?)`,manifest,job,old.generation+1,manifest)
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
  async status(){
    const counts=await this.one(`SELECT (SELECT COUNT(*) FROM staging_cells) AS cells,
      (SELECT COUNT(*) FROM staging_results WHERE eligibility='fixture') AS eligible,
      (SELECT COUNT(*) FROM staging_results WHERE eligibility='review') AS review,
      (SELECT COUNT(*) FROM staging_jobs) AS jobs`);
    return {schema:SCHEMA,source:"generated_fixture",production_eligible:false,...counts,
      active:await this.active(),control:await this.control()};
  }
  async suggest(groups) {
    const rows=fixtures(groups);
    const known=new Set((await this.all("SELECT cell FROM staging_attempts WHERE state IN('leased','complete','review')")).map(x=>x.cell));
    // Bounded complementary fixture coverage only. No command or execution authority.
    for(const row of rows){const {outcome,target,...d}=row;const i=await identity(d);if(!known.has(i.cell))return {descriptor:d,cell:i.cell,reason:"unexplored_fixture_cell",requires_local_authorization:true,production_eligible:false};}
    return null;
  }
}
