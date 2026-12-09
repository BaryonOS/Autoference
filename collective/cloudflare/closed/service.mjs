import {SCHEMA,Refusal,need,exact,normalize,sha,boundedJson,bytes,LIMITS} from "./contracts.mjs";
import {Ledger} from "./ledger.mjs";

// Not exported by the live deployed Worker. This fixture-only adapter can
// never authorize production evidence, remote execution or a participant login.
export function closedService({ledger,queue,orchestrator,credential,now}) {
  need(typeof credential==="string"&&credential.length>=32,"missing_staging_credential");
  const respond=(body,status=200)=>Response.json(body,{status,headers:{"Cache-Control":"no-store","X-Content-Type-Options":"nosniff"}});
  return {async fetch(request){
    try{
      const auth=request.headers.get("authorization")||"";
      need(auth.length<=256,"denied",401);
      const a=await sha(auth),b=await sha("Bearer "+credential);
      let mismatch=0;for(let i=0;i<a.length;i++)mismatch|=a.charCodeAt(i)^b.charCodeAt(i);
      need(mismatch===0,"denied",401);
      const path=new URL(request.url).pathname;
      await ledger.ready();
      need(await ledger.allowRequest(now()),"fixture_request_budget",429);
      if(request.method==="GET"&&path==="/v1/capabilities")return respond({schema:SCHEMA,mode:"closed_fixture",empirical_ingestion:false,remote_execution:false});
      if(request.method==="GET"&&path==="/v1/protocols")return respond({schema:SCHEMA,protocols:["kernel-fixture-v1"],source:"generated_fixture",production_eligible:false});
      if(request.method==="GET"&&path==="/v1/status")return respond(await ledger.status());
      need(request.method==="POST","method_not_allowed",405);
      const body=await boundedJson(request);
      if(path==="/v1/claims"){exact(body,["descriptor"],["purpose"]);return respond({reservation:await ledger.claim(body.descriptor,now(),body.purpose)});}
      if(path==="/v1/contributions"){
        exact(body,["contribution","attempt","lease"]);
        const receipt=await ledger.submit(body.contribution,body.attempt,body.lease,now());
        // A failed send must not roll back or discard an already committed observation.
        // Reconcile/flush can be retried by the trusted local coordinator.
        let wake=false;try{wake=await ledger.flush(queue,now());}catch{/* durable ledger retains event */}
        return respond({...receipt,wake});
      }
      if(path==="/v1/receipts"){exact(body,["attempt","lease"]);return respond({receipt:await ledger.receipt(body.attempt,body.lease)});}
      if(path==="/v1/availability"){exact(body,["descriptor"]);return respond(await ledger.availability(body.descriptor,now()));}
      if(path==="/v1/profiles"){exact(body,["descriptor"]);return respond({profile:await ledger.profile(body.descriptor)});}
      if(path==="/v1/snapshots"){exact(body,["manifest"]);return respond(await orchestrator.snapshot(body.manifest,now));}
      if(path==="/v1/recommendations"){exact(body,["descriptor"]);return respond({recommendation:await orchestrator.recommendation(normalize(body.descriptor),now)});}
      if(path==="/v1/suggestions"){exact(body,["groups"]);need(Array.isArray(body.groups)&&body.groups.length<=4&&body.groups.every(g=>Number.isInteger(g)&&g>=12&&g<32),"invalid_fixture_groups");return respond({suggestion:await ledger.suggest(body.groups,now())});}
      return respond({error:"not_found"},404);
    }catch(e){return respond({error:e instanceof Refusal?e.code:"service_unavailable"},e instanceof Refusal?e.status:503);}
  }};
}
