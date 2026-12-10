// U02.3 conditional read-only observation. No mounted native bridge or actions.
type Language = "en" | "nl";
const copy = {
  "en": {
    "reasons": {
      "only_eligible": "Only one eligible candidate in the considered pool.",
      "installed_reuse": "Advice prefers reuse of an eligible installed model.",
      "priority_dominance": "One eligible candidate has separated evidence bounds for the chosen priority.",
      "no_eligible_evidence": "No recommendation: no eligible evidence.",
      "ambiguous_comparison": "No recommendation: the comparison is ambiguous.",
      "invalid_context": "No recommendation: the evaluation context is invalid.",
      "candidate_limit": "No recommendation: the candidate limit was exceeded."
    },
    "assessments": {
      "eligible": "Eligible under supplied evidence and scope",
      "missing_evidence": "Evidence missing",
      "invalid_evidence": "Evidence invalid",
      "scope_mismatch": "Comparison scope differs",
      "requirements_mismatch": "Requirements differ",
      "unverified_compatibility": "Compatibility unverified",
      "unqualified_quality": "Task quality unqualified",
      "unverified_resource_bounds": "Resource bounds unverified",
      "below_quality_floor": "Below task quality floor",
      "unknown_resources": "Available resources unknown",
      "resource_limit": "Resource limit exceeded",
      "storage_limit": "Storage limit exceeded"
    },
    "unavailable": "Advice observation unavailable or invalid.",
    "caution": "Conditional native advice for the supplied evaluation scope only; not a download, selection or execution permission.",
    "candidate": "Candidate",
    "advised": "Advised candidate",
    "installed": "Installed according to native evidence",
    "notInstalled": "Not installed according to native evidence",
    "host": "Required host memory (bytes)",
    "accelerator": "Required accelerator memory (bytes)",
    "disk": "Peak additional storage (bytes)",
    "throughput": "Throughput bounds (tokens/s)",
    "quality": "Task rubric bounds (/100, scope-specific)",
    "provenance": "Evidence content identities",
    "model": "Model",
    "runtime": "Runtime",
    "assessment": "Assessment",
    "scope": "Comparison scope"
  },
  "nl": {
    "reasons": {
      "only_eligible": "Slechts één geschikte kandidaat in de beoordeelde groep.",
      "installed_reuse": "Het advies geeft voorrang aan hergebruik van een geschikt geïnstalleerd model.",
      "priority_dominance": "Eén geschikte kandidaat heeft duidelijk onderscheidende bewijsgrenzen voor de gekozen prioriteit.",
      "no_eligible_evidence": "Geen aanbeveling: geen geschikt bewijs.",
      "ambiguous_comparison": "Geen aanbeveling: de vergelijking is niet eenduidig.",
      "invalid_context": "Geen aanbeveling: de evaluatiecontext is ongeldig.",
      "candidate_limit": "Geen aanbeveling: het maximale aantal kandidaten is overschreden."
    },
    "assessments": {
      "eligible": "Geschikt binnen het aangeleverde bewijs en de context",
      "missing_evidence": "Bewijs ontbreekt",
      "invalid_evidence": "Bewijs ongeldig",
      "scope_mismatch": "Vergelijkingscontext wijkt af",
      "requirements_mismatch": "Vereisten wijken af",
      "unverified_compatibility": "Compatibiliteit niet geverifieerd",
      "unqualified_quality": "Taakkwaliteit niet gekwalificeerd",
      "unverified_resource_bounds": "Resourcegrenzen niet geverifieerd",
      "below_quality_floor": "Onder de minimale taakkwaliteit",
      "unknown_resources": "Beschikbare resources onbekend",
      "resource_limit": "Resourcegrens overschreden",
      "storage_limit": "Opslaggrens overschreden"
    },
    "unavailable": "Advieswaarneming niet beschikbaar of ongeldig.",
    "caution": "Voorwaardelijk native advies uitsluitend voor de aangeleverde evaluatiecontext; geen download-, selectie- of uitvoeringstoestemming.",
    "candidate": "Kandidaat",
    "advised": "Geadviseerde kandidaat",
    "installed": "Geïnstalleerd volgens native bewijs",
    "notInstalled": "Niet geïnstalleerd volgens native bewijs",
    "host": "Benodigd hostgeheugen (bytes)",
    "accelerator": "Benodigd acceleratorgeheugen (bytes)",
    "disk": "Maximale extra opslag (bytes)",
    "throughput": "Doorvoergrenzen (tokens/s)",
    "quality": "Taakrubriekgrenzen (/100, contextspecifiek)",
    "provenance": "Inhoudsidentiteiten van bewijs",
    "model": "Model",
    "runtime": "Runtime",
    "assessment": "Beoordeling",
    "scope": "Vergelijkingscontext"
  }
} as const;
type Reason = keyof typeof copy.en.reasons;
type Assessment = keyof typeof copy.en.assessments;
type Evidence = {installed:boolean;host_bytes:string;accelerator_bytes:string;additional_disk_bytes:string;
  throughput_milli:[string,string];quality_bp:[string,string];model_sha256:string;runtime_sha256:string;assessment_sha256:string;comparison_scope_sha256:string};
type Row = {index:number;assessment:Assessment;evidence:Evidence|null};
type Observation = {state:"observed";reason:Reason;selected:number|null;candidates:Row[]};
const own = (o:object,k:string) => Object.prototype.hasOwnProperty.call(o,k);
function record(raw:unknown,keys:string[]):Record<string,unknown>|null {
  if (!raw || typeof raw!=="object" || Array.isArray(raw)) return null;
  const r=raw as Record<string,unknown>;
  return Object.keys(r).length===keys.length && keys.every(k=>own(r,k)) ? r : null;
}
function unsigned(raw:unknown):bigint|null {
  if(typeof raw!=="string"||!/^(0|[1-9][0-9]{0,19})$/.test(raw))return null;
  const v=BigInt(raw);return v<=18446744073709551615n?v:null;
}
function interval(raw:unknown,min:bigint,max:bigint):boolean {
  if(!Array.isArray(raw)||raw.length!==2)return false;
  const a=unsigned(raw[0]),b=unsigned(raw[1]);
  return a!==null&&b!==null&&a>=min&&a<=b&&b<=max;
}
function digest(raw:unknown):boolean {
  return typeof raw==="string"&&/^[a-f0-9]{64}$/.test(raw)&&!/^0+$/.test(raw);
}
function evidence(raw:unknown):raw is Evidence {
  const r=record(raw,["installed","host_bytes","accelerator_bytes","additional_disk_bytes","throughput_milli","quality_bp","model_sha256","runtime_sha256","assessment_sha256","comparison_scope_sha256"]);
  if(!r||typeof r.installed!=="boolean")return false;
  const host=unsigned(r.host_bytes),acc=unsigned(r.accelerator_bytes),disk=unsigned(r.additional_disk_bytes);
  return host!==null&&host>0n&&acc!==null&&disk!==null&&(r.installed||disk>0n)&&
    interval(r.throughput_milli,1n,18446744073709551615n)&&interval(r.quality_bp,0n,10000n)&&
    ["model_sha256","runtime_sha256","assessment_sha256","comparison_scope_sha256"].every(k=>digest(r[k]));
}
function observation(raw:unknown):Observation|null {
  const r=record(raw,["state","reason","selected","candidates"]);
  if(!r||r.state!=="observed"||typeof r.reason!=="string"||!own(copy.en.reasons,r.reason)||
    !Array.isArray(r.candidates)||r.candidates.length>1024)return null;
  const rows:Row[]=[];
  for(const [index,rawRow] of r.candidates.entries()){
    const row=record(rawRow,["index","assessment","evidence"]);
    if(!row||row.index!==index||typeof row.assessment!=="string"||!own(copy.en.assessments,row.assessment))return null;
    if(row.assessment==="eligible"?!evidence(row.evidence):row.evidence!==null)return null;
    rows.push({index,assessment:row.assessment as Assessment,evidence:row.evidence as Evidence|null});
  }
  const eligible = rows.filter(row => row.assessment === "eligible");
  const installed = eligible.filter(row => row.evidence?.installed === true);
  // Check the reported comparison pool without reproducing native ranking.
  const compared = installed.length > 0 ? installed : eligible;
  const selected = r.selected;
  if (["only_eligible", "installed_reuse", "priority_dominance"].includes(r.reason)) {
    if (!compared.some(row => row.index === selected)) return null;
    if (r.reason === "only_eligible" && eligible.length !== 1) return null;
    if (r.reason === "installed_reuse" && (installed.length !== 1 || eligible.length < 2)) return null;
    if (r.reason === "priority_dominance" && compared.length < 2) return null;
  } else if (selected !== null) return null;
  if ((r.reason === "invalid_context" || r.reason === "candidate_limit") && rows.length !== 0) return null;
  if (r.reason === "no_eligible_evidence" && eligible.length !== 0) return null;
  if (r.reason === "ambiguous_comparison" && compared.length < 2) return null;
  return {state:"observed",reason:r.reason as Reason,selected:selected as number|null,candidates:rows};
}
function exactDecimal(raw:string,places:number,language:Language):string {
  const value=BigInt(raw),scale=10n**BigInt(places);
  const separator=language==="nl"?",":".";
  return new Intl.NumberFormat(language).format(value/scale)+separator+(value%scale).toString().padStart(places,"0");
}
function range(values:[string,string],places:number,language:Language):string {
  return values.map(v=>exactDecimal(v,places,language)).join(" – ");
}
export function renderModelAdvice(root:HTMLElement,raw:unknown,language:Language):void {
  const d=copy[language],view=observation(raw),status=document.createElement("p");
  status.setAttribute("role","status");
  status.textContent=view?d.reasons[view.reason]:d.unavailable;
  root.replaceChildren(status);
  if(!view)return;
  const caution=document.createElement("p");caution.textContent=d.caution;root.append(caution);
  const list=document.createElement("ol");root.append(list);
  const field = (parent: HTMLElement, label: string, value?: string) => {
    const line = document.createElement("p");
    line.textContent = value === undefined ? label : label + ": " + value;
    parent.append(line);
  };
  const integer=(value:string)=>new Intl.NumberFormat(language).format(BigInt(value));
  for(const row of view.candidates){
    const li=document.createElement("li"),title=document.createElement("h3");
    title.textContent=(row.index===view.selected?d.advised:d.candidate)+" "+(row.index+1);
    li.append(title);field(li,d.assessments[row.assessment]);
    if(row.evidence){
      const e=row.evidence;
      const installed=document.createElement("p");installed.textContent=e.installed?d.installed:d.notInstalled;li.append(installed);
      field(li,d.host,integer(e.host_bytes));field(li,d.accelerator,integer(e.accelerator_bytes));field(li,d.disk,integer(e.additional_disk_bytes));
      field(li,d.throughput,range(e.throughput_milli,3,language));field(li,d.quality,range(e.quality_bp,2,language));
      const details=document.createElement("details"),summary=document.createElement("summary");
      summary.textContent=d.provenance;details.append(summary);
      for(const [label,value] of [[d.model,e.model_sha256],[d.runtime,e.runtime_sha256],[d.assessment,e.assessment_sha256],[d.scope,e.comparison_scope_sha256]]){
        field(details,label,value);
      }
      li.append(details);
    }
    list.append(li);
  }
}
