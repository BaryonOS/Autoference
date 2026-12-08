// Language-independent fixture client lifecycle, not official app enforcement.
import {SCHEMA,need,canonical,bytes,LIMITS} from "./contracts.mjs";
export class FixtureClient {
  constructor(){this.authorization=null;this.pending=[];this.cached=null;}
  authorize(now,ttl=600){need(Number.isSafeInteger(now)&&Number.isSafeInteger(ttl)&&ttl>0&&ttl<=3600,"invalid_authorization");this.authorization={schema:SCHEMA,expires:now+ttl};}
  enqueue(item,now){need(this.authorization&&this.authorization.expires>now,"authorization_required",403);need(this.pending.length<32&&bytes(canonical(item)).length<=LIMITS.requestBytes,"pending_budget");this.pending.push(item);}
  withdraw(){this.authorization=null;this.pending.length=0;}
  async flush(send,clock){
    if(!this.authorization||this.authorization.expires<=clock()){this.withdraw();return 0;}
    let n=0;const permission=this.authorization;
    while(this.pending.length&&this.authorization===permission){
      if(permission.expires<=clock()){this.withdraw();return n;}
      const item=this.pending[0];
      try{await send(item);}catch{return n;}
      if(this.authorization!==permission)return n;
      this.pending.shift();n++;
    }
    return n;
  }
  retain(recommendation){need(recommendation?.schema===SCHEMA&&recommendation.production_eligible===false&&recommendation.requires_local_authorization===true,"invalid_cached_fixture");this.cached=structuredClone(recommendation);}
}
