import {need,bytes,isDigest,sha,canonical,exact,SCHEMA,MODEL_SPEC,LIMITS} from "./contracts.mjs";

export const TIMED_MANIFEST_SCHEMA="collective-hosted-fixture-manifest-v2";
export const MAX_FIXTURE_VALIDITY_SECONDS=3600;
const second=n=>Number.isSafeInteger(n)&&n>=0;
function validInterval(m){
  return second(m.issued_at)&&second(m.expires_at)&&m.expires_at>m.issued_at
    &&m.expires_at-m.issued_at<=MAX_FIXTURE_VALIDITY_SECONDS;
}
// This is an independent time gate on an already authenticated manifest.
// A v1 manifest has no signed freshness and cannot pass this gate.
export function manifestCurrent(m,now){
  return m?.schema===TIMED_MANIFEST_SCHEMA&&validInterval(m)&&second(now)
    &&m.issued_at<=now&&now<m.expires_at;
}

function fromBase64Url(value){
  need(typeof value==="string"&&value.length<=512&&/^[A-Za-z0-9_-]+$/.test(value),"invalid_signature_encoding");
  const input=value.replace(/-/g,"+").replace(/_/g,"/");
  return Uint8Array.from(atob(input+"=".repeat((4-input.length%4)%4)),c=>c.charCodeAt(0));
}
export async function verifierFromSpki(spki){
  const key=await crypto.subtle.importKey("spki",fromBase64Url(spki),{name:"Ed25519"},false,["verify"]);
  return {async verify(message,signature){
    try{return await crypto.subtle.verify("Ed25519",key,fromBase64Url(signature),bytes(message));}
    catch{return false;}
  }};
}
export async function verifyBundle(bundle,verifier){
  exact(bundle,["schema","manifest_id","envelope","model"]);
  need(bundle.schema===SCHEMA&&isDigest(bundle.manifest_id)&&typeof bundle.envelope==="string"&&typeof bundle.model==="string"&&
    bytes(bundle.envelope).length<=LIMITS.artifactBytes&&bytes(bundle.model).length<=LIMITS.artifactBytes,"invalid_bundle");
  need(await sha(bundle.envelope)===bundle.manifest_id,"manifest_digest_failure");
  const env=JSON.parse(bundle.envelope);
  exact(env,["manifest","signature"]);
  const m=env.manifest;
  const timed=m?.schema===TIMED_MANIFEST_SCHEMA;
  exact(m,["schema","spec","source","production_eligible","dataset","artifact","holdout","evaluation","previous","requires_local_authorization",
    ...(timed?["issued_at","expires_at"]:[])]);
  // New timed envelopes use the publisher's exact canonical bytes; refuse
  // duplicate fields, alternate numeric spellings and noncanonical signature encodings.
  if(timed)need(validInterval(m)&&bundle.envelope===canonical(env)
    &&typeof env.signature==="string"&&env.signature.length===86
    &&/^[A-Za-z0-9_-]{85}[AQgw]$/.test(env.signature),"invalid_timed_manifest");
  need((m.schema===SCHEMA||timed)&&m.spec===MODEL_SPEC&&m.source==="generated_fixture"&&m.production_eligible===false&&
    m.requires_local_authorization===true&&isDigest(m.dataset)&&isDigest(m.artifact)&&isDigest(m.holdout)&&
    (m.previous===null||isDigest(m.previous)),"invalid_manifest");
  need(await verifier.verify(canonical(m),env.signature),"untrusted_manifest");
  need(await sha(bundle.model)===m.artifact,"model_digest_failure");
  const model=JSON.parse(bundle.model);
  need(model.schema==="collective-fixture-kernel-v1"&&model.source==="generated_fixture"&&model.production_eligible===false,"invalid_model");
  return {manifest:m,model};
}
