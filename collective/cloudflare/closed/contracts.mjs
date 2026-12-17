// Fixture-only service contract. No empirical evidence or device identifiers.
export const SCHEMA = "collective-hosted-fixture-v1";
export const MODEL_SPEC = "kernel-fixture-v1";
export const LIMITS = Object.freeze({requestBytes:4096, snapshotBytes:524288,
  artifactBytes:262144, cells:1024, attempts:2048, ttl:300,
  trainingLease:600, trainingTries:2, jobsPerDay:4, minNew:12,
  publicationTries:3, publicationBackoff:10,
  // Free-tier hard stop (ledger.spend). Allowances are account-wide and shared
  // with the owner's other projects: Workers Free 100,000 requests/day; D1 Free
  // 5M rows read and 100,000 rows written per day; R2 per month 1M Class A
  // (put), 10M Class B (get), 10 GB-month. D1 binds first. Estimates at full
  // tables: /v1/status reads ~5k rows, so 200 requests read ~1M (20%). Writes:
  // a submit ~20 rows with 11 indexes, one guard row per request, R2 call and
  // coordinator turn, and ~3.1k rows per reconciled snapshot (4 jobs/day):
  // 200 x 21 + 300 + 1,000 + 12,400 = ~18k rows (~18%). Monthly bounds are
  // 31 x daily, a backstop that trips only if the daily bounds are raised.
  // Exceeding any bound sets `disabled`.
  requestsPerDay:200, requestsPerMonth:6200,
  r2ClassAPerDay:300, r2ClassAPerMonth:9300,
  r2ClassBPerDay:1000, r2ClassBPerMonth:31000,
  r2StoredBytes:1073741824});
export class Refusal extends Error {
  constructor(code,status=400) { super(code); this.code=code; this.status=status; }
}
export function need(condition,code,status=400) {
  if(!condition) throw new Refusal(code,status);
}
export function exact(o,required,optional=[]) {
  need(o!==null&&typeof o==="object"&&!Array.isArray(o),"object_required");
  need(required.every(k=>Object.hasOwn(o,k))&&Object.keys(o).every(k=>required.includes(k)||optional.includes(k)),
    "unknown_or_missing_field");
}
export function canonical(v) {
  if(v===null||typeof v==="boolean"||typeof v==="string") return JSON.stringify(v);
  if(typeof v==="number"&&Number.isFinite(v)) return JSON.stringify(v===0?0:v);
  if(Array.isArray(v)) return "["+v.map(canonical).join(",")+"]";
  if(v&&typeof v==="object") return "{"+Object.keys(v).sort().map(k=>JSON.stringify(k)+":"+canonical(v[k])).join(",")+"}";
  throw new Refusal("invalid_json_value");
}
export const bytes=s=>new TextEncoder().encode(s);
export const hex=b=>Array.from(new Uint8Array(b),x=>x.toString(16).padStart(2,"0")).join("");
export const isDigest=x=>typeof x==="string"&&/^[a-f0-9]{64}$/.test(x);
export const sha=async s=>hex(await crypto.subtle.digest("SHA-256",typeof s==="string"?bytes(s):s));
export const hash=async o=>sha(canonical(o));
export function token() {return hex(crypto.getRandomValues(new Uint8Array(32)));}
export function tick(now) {need(Number.isSafeInteger(now)&&now>=0&&now<4e9,"invalid_clock");return now;}
export function normalize(raw) {
  exact(raw,["schema","source","group","split","x"],["inactive_gpu_cache"]);
  need(raw.schema===SCHEMA&&raw.source==="generated_fixture","empirical_ingestion_disabled",403);
  const g=raw.group;
  need(Number.isInteger(g)&&g>=0&&g<32,"unknown_fixture_group");
  const split=g<8||g>=12?"train":g<10?"calibration":"evaluation";
  need(raw.split===split,"fixture_partition_mismatch");
  const x=raw.x;
  need(Array.isArray(x)&&x.length===6&&x.every(Number.isSafeInteger),"fixture_vector");
  const expected=[4+2*g,30+7*((g*3)%11),15+8*((g*5)%13)];
  need(expected.every((v,i)=>x[i]===v)&&[2,4,8].includes(x[3])&&[0,40,80].includes(x[4])&&[1,2].includes(x[5]),"fixture_domain");
  if(Object.hasOwn(raw,"inactive_gpu_cache")) need(x[4]===0&&raw.inactive_gpu_cache===0,"non_neutral_parameter");
  return {schema:SCHEMA,source:"generated_fixture",group:g,split,x:[...x]};
}
export async function identity(raw) {
  const row=normalize(raw);
  const context={schema:SCHEMA,domain:"generated-inference-fixture",hardware:row.x.slice(0,3),
    model:"artificial-score-surface",runtime:"fixture-runtime-v1",workload:"fixture-workload-v1",
    protocol:MODEL_SPEC,objective:"fixture-score-max"};
  const descriptor={...context,parameters:row.x.slice(3)};
  return {row,context:await hash(context),cell:await hash(descriptor),descriptor:canonical(descriptor)};
}
export function contribution(raw) {
  exact(raw,["schema","source","group","split","x","outcome","target"],["inactive_gpu_cache"]);
  const {outcome,target,...rest}=raw;
  const row=normalize(rest);
  need(["ok","rejected","failed","interrupted"].includes(outcome),"unknown_outcome");
  need(outcome==="ok"?typeof target==="number"&&Number.isFinite(target)&&target>0&&target<=10000:target===null,
    "invalid_measurement");
  const x=row.x, feasible=x[3]<=x[0]&&!(x[4]===80&&x[2]<40);
  if(outcome==="ok"||outcome==="rejected") {
    need((outcome==="ok")===feasible,"fixture_outcome_mismatch");
    if(feasible) {
      const expected=4+1.4*Math.min(x[3],x[0])+x[1]*.08+x[4]/100*x[2]*.22+x[5]*.5-x[4]/100*x[3]*.13+(row.group%3)*.2;
      need(Math.abs(target-expected)<1e-8,"fixture_provenance_mismatch");
    }
  }
  return {...row,outcome,target};
}
export function fixtures(groups) {
  const out=[];
  for(const g of groups) for(const t of [2,4,8]) for(const o of [0,40,80]) for(const b of [1,2]) {
    const x=[4+2*g,30+7*((g*3)%11),15+8*((g*5)%13),t,o,b];
    const feasible=t<=x[0]&&!(o===80&&x[2]<40);
    out.push(contribution({schema:SCHEMA,source:"generated_fixture",group:g,
      split:g<8||g>=12?"train":g<10?"calibration":"evaluation",x,
      outcome:feasible?"ok":"rejected",target:feasible?4+1.4*Math.min(t,x[0])+x[1]*.08+o/100*x[2]*.22+b*.5-o/100*t*.13+(g%3)*.2:null}));
  }
  return out;
}
// Shared bounded byte reader; fixture JSON decoding retains its prior semantics.
export async function boundedBytes(request) {
  need(request.headers.get("content-type")?.split(";")[0].trim()==="application/json","json_required",415);
  const length=request.headers.get("content-length");
  if(length!==null) need(/^\d+$/.test(length)&&Number(length)<=LIMITS.requestBytes,"body_too_large",413);
  need(request.body,"body_required");
  const reader=request.body.getReader(), buffer=new Uint8Array(LIMITS.requestBytes);
  let size=0;
  try {
    for(;;) {
      const {done,value}=await reader.read();if(done)break;
      need(value instanceof Uint8Array,"invalid_body_chunk");
      need(value.byteLength<=buffer.length-size,"body_too_large",413);
      buffer.set(value,size);size+=value.byteLength;
    }
    return buffer.slice(0,size);
  } finally {await reader.cancel().catch(()=>{});reader.releaseLock();}
}
export async function boundedJson(request) {
  const buf=await boundedBytes(request);
  try {return JSON.parse(new TextDecoder("utf-8",{fatal:true}).decode(buf));}
  catch {throw new Refusal("invalid_json");}
}
