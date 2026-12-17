// Explicit fixture runtime adapter for workerd/Miniflare. Not the live entrypoint.
// No production mode, no signing key, no external training authority.
import {closedService} from "./service.mjs";
import {Ledger} from "./ledger.mjs";
import {Orchestrator} from "./orchestrator.mjs";
import {verifierFromSpki} from "./signature.mjs";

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
      // Every R2 call is metered against the free-tier guard.
      const orchestrator=new Orchestrator(ledger,ledger.metered(env.RESEARCH_ARCHIVE,now),null,null,verifier);
      return closedService({ledger,orchestrator,credential:env.STAGING_CREDENTIAL,now}).fetch(request);
    }catch{return disabled();}
  }
};
