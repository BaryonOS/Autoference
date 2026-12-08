// Explicit fixture runtime adapter for workerd/Miniflare. Not the live entrypoint.
// No production mode, no signing key, no external training authority.
import {closedService} from "./service.mjs";
import {Ledger} from "./ledger.mjs";
import {Orchestrator,consume} from "./orchestrator.mjs";
import {verifierFromSpki} from "./signature.mjs";
import {need} from "./contracts.mjs";

const disabled=()=>Response.json({status:"disabled",research_collection:false},{status:503,headers:{"Cache-Control":"no-store"}});
function enabled(env){
  return env.STAGING_MODE==="fixture-only"&&env.RESEARCH_COLLECTION_ENABLED==="false"&&
    typeof env.STAGING_CREDENTIAL==="string"&&env.STAGING_CREDENTIAL.length>=32&&
    typeof env.STAGING_VERIFY_KEY==="string"&&env.STAGING_VERIFY_KEY.length>0;
}
const now=()=>Math.floor(Date.now()/1000);
export default {
  async fetch(request,env){
    if(!enabled(env))return disabled();
    try{
      const ledger=new Ledger(env.RESEARCH_DB);
      const verifier=await verifierFromSpki(env.STAGING_VERIFY_KEY);
      const orchestrator=new Orchestrator(ledger,env.RESEARCH_ARCHIVE,null,null,verifier);
      return closedService({ledger,queue:env.RESEARCH_QUEUE,orchestrator,credential:env.STAGING_CREDENTIAL,now}).fetch(request);
    }catch{return disabled();}
  },
  async queue(batch,env){
    need(enabled(env),"closed_fixture_runtime_disabled",503);
    const ledger=new Ledger(env.RESEARCH_DB);
    await ledger.ready();
    await consume(batch,ledger,now());
  }
};
