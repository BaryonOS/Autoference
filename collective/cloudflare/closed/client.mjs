// Offline reference client; no application participation enforcement or network authority.
import {SCHEMA,need,exact,canonical,bytes,LIMITS,isDigest,hash,contribution} from "./contracts.mjs";
import {verifyBundle} from "./signature.mjs";
import {predictFixture} from "./orchestrator.mjs";

function itemValue(item){
  exact(item,["contribution","attempt","lease"]);
  need(isDigest(item.attempt)&&isDigest(item.lease),"invalid_reservation");
  return {contribution:contribution(item.contribution),attempt:item.attempt,lease:item.lease};
}
async function verifiedRecommendation(rec,bundle,verifier){
  exact(rec,["schema","source","production_eligible","manifest","artifact","configuration",
    "prediction","lower","upper","distance","requires_local_authorization"]);
  const {manifest,model}=await verifyBundle(bundle,verifier);
  // This legacy fixture cache has no independent signed-freshness interface.
  // Never silently accept timed manifests through its untimed API.
  need(manifest.schema===SCHEMA,"timed_fixture_requires_freshness");
  need(rec.schema===SCHEMA&&rec.source==="generated_fixture"&&rec.production_eligible===false&&
    rec.requires_local_authorization===true&&rec.manifest===bundle.manifest_id&&rec.artifact===manifest.artifact,"invalid_cached_fixture");
  const expected=predictFixture(model,rec.configuration);
  need(expected&&["prediction","lower","upper","distance"].every(k=>typeof rec[k]==="number"&&Math.abs(rec[k]-expected[k])<=1e-10),"prediction_mismatch");
  return structuredClone(rec);
}
export class FixtureClient {
  constructor(storage=null){this.authorization=null;this.pending=[];this.cached=null;this.bundle=null;this.storage=storage;this.inflight=null;}
  save(){
    this.storage?.save({schema:SCHEMA,authorization:this.authorization,pending:this.pending,
      cached:this.cached,bundle:this.bundle});
  }
  async restore(verifier,clock){
    const value=this.storage?.load();if(!value)return;
    exact(value,["schema","authorization","pending","cached","bundle"]);
    need(value.schema===SCHEMA&&Array.isArray(value.pending)&&value.pending.length<=32,"invalid_client_state");
    this.cached=null;this.bundle=null;
    if(value.cached!==null||value.bundle!==null){
      this.cached=await verifiedRecommendation(value.cached,value.bundle,verifier);
      this.bundle=structuredClone(value.bundle);
    }
    const a=value.authorization;
    if(a!==null&&a.schema===SCHEMA&&Number.isSafeInteger(a.expires)&&a.expires>clock()){
      exact(a,["schema","expires"]);this.authorization={...a};
      this.pending=value.pending.map(itemValue);
      need(new Set(this.pending.map(x=>x.attempt)).size===this.pending.length,"duplicate_pending_attempt");
    }else{this.authorization=null;this.pending=[];}
    this.save();
  }
  authorize(now,ttl=600){
    need(Number.isSafeInteger(now)&&now>=0&&Number.isSafeInteger(ttl)&&ttl>0&&ttl<=3600,"invalid_authorization");
    this.authorization={schema:SCHEMA,expires:now+ttl};this.save();
  }
  enqueue(item,now){
    need(this.authorization&&this.authorization.expires>now,"authorization_required",403);
    const value=itemValue(item);
    const existing=this.pending.find(x=>x.attempt===value.attempt);
    if(existing){need(canonical(existing)===canonical(value),"pending_conflict");return;}
    need(this.pending.length<32&&bytes(canonical(value)).length<=LIMITS.requestBytes,"pending_budget");
    this.pending.push(value);this.save();
  }
  withdraw(){
    this.inflight?.abort();this.authorization=null;this.pending.length=0;this.save();
  }
  async flush(send,clock){
    if(!this.authorization||this.authorization.expires<=clock()){this.withdraw();return 0;}
    need(!this.inflight,"flush_in_progress",409);
    let n=0;const permission=this.authorization;
    const controller=new AbortController();this.inflight=controller;
    try{
      while(this.pending.length&&this.authorization===permission){
        if(permission.expires<=clock()){this.withdraw();return n;}
        const item=this.pending[0],expected=await hash({attempt:item.attempt,payload:item.contribution});
        if(this.authorization!==permission||controller.signal.aborted||permission.expires<=clock())return n;
        try{
          const receipt=await send(structuredClone(item),controller.signal);
          need(receipt?.receipt===expected&&receipt.production_eligible===false,"receipt_mismatch");
        }catch{return n;}
        if(this.authorization!==permission||controller.signal.aborted)return n;
        this.pending.shift();this.save();n++;
      }
      return n;
    }finally{if(this.inflight===controller)this.inflight=null;}
  }
  async retain(recommendation,bundle,verifier){
    this.cached=await verifiedRecommendation(recommendation,bundle,verifier);
    this.bundle=structuredClone(bundle);this.save();
  }
}
