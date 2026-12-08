import {need,bytes,isDigest,sha,canonical,exact,SCHEMA,MODEL_SPEC,LIMITS} from "./contracts.mjs";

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
  exact(m,["schema","spec","source","production_eligible","dataset","artifact","holdout","evaluation","previous","requires_local_authorization"]);
  need(m.schema===SCHEMA&&m.spec===MODEL_SPEC&&m.source==="generated_fixture"&&m.production_eligible===false&&
    m.requires_local_authorization===true&&isDigest(m.dataset)&&isDigest(m.artifact)&&isDigest(m.holdout)&&
    (m.previous===null||isDigest(m.previous)),"invalid_manifest");
  need(await verifier.verify(canonical(m),env.signature),"untrusted_manifest");
  need(await sha(bundle.model)===m.artifact,"model_digest_failure");
  const model=JSON.parse(bundle.model);
  need(model.schema==="collective-fixture-kernel-v1"&&model.source==="generated_fixture"&&model.production_eligible===false,"invalid_model");
  return {manifest:m,model};
}
