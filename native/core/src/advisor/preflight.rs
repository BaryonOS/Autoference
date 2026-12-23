//! M06.2 independent candidate observation boundary. Reuses the R-owned
//! reviewed CPU plan and H-owned capacity arithmetic. Until H03.2 allocation
//! geometry and independently observed runtime compatibility are available,
//! even a fit remains an unqualified hypothesis, never CandidateEvidence.
use crate::hardware::resources::{CapacityComparison,MemoryPath,ReservedCapacity,ResourceReserves,ResourceSnapshot};
use crate::runtime::{CpuReferenceConfig,CpuReferencePlan,RuntimeError,RuntimeObservation};
use std::sync::atomic::{AtomicBool,Ordering};
use std::time::{Duration,Instant};

/// Provisional allocation estimate, NOT a verified bound. Bind to the ordered
/// model digest where one was made, runtime closure identity (ADR-009: executable plus
/// its directory libraries, not the executable alone) and planning config.
/// H03.2 will supply the separately reviewed geometry/calibration producer.
#[derive(Clone,Debug,Eq,PartialEq)]
pub struct CpuAllocationEstimate {
    /// `None` for an estimate from the metadata alone. It is then bound by the
    /// launch observation, which derives the peak again from the hashed file
    /// and refuses a lower estimate.
    pub model_sha256:Option<String>,
    /// The `RuntimeObservation::runtime_identity` the estimate was made for.
    pub runtime_sha256:String,
    pub config:CpuReferenceConfig,
    pub required_host_bytes:u64,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum PreflightCapacity {
    MissingAllocation,
    MismatchedAllocation,
    InvalidAllocation,
    UnknownCapacity,
    InsufficientCapacity,
    WithinReportedCapacity,
}

/// Exact actual file observation plus non-authoritative capacity result.
/// No constructor accepting renderer JSON, no runtime, memory or quality
/// verification flag and no conversion to qualified advisor evidence.
pub struct CpuCandidatePreflight {
    observation:RuntimeObservation,
    capacity:PreflightCapacity,
}
impl CpuCandidatePreflight {
    pub fn observation(&self)->&RuntimeObservation {&self.observation}
    pub fn capacity(&self)->PreflightCapacity {self.capacity}
}

/// Consume the actual retained model/runtime handles through R01.1, then
/// evaluate freshness AFTER the potentially lengthy hashing operation.
/// CPU only; no implicit fallback from GPU, no pooling memory, no inferred
/// geometry from GGUF size or model name, no runtime launch. Resources and
/// estimates are still native caller observations/fixtures, not authenticated
/// admission or qualified performance evidence.
pub fn observe_cpu_candidate(
    plan:CpuReferencePlan,estimate:Option<&CpuAllocationEstimate>,
    resources:&ResourceSnapshot,reserves:ResourceReserves,max_age:Duration,
    deadline:Instant,cancel:&AtomicBool,
)->Result<CpuCandidatePreflight,RuntimeError> {
    let (observation,memory,_)=plan.observe_with_memory(deadline,cancel)?;
    if cancel.load(Ordering::Acquire) {
        return Err(RuntimeError::Identity(autoference_contracts::file_identity::IdentityError::Cancelled));
    }
    let now=Instant::now();
    if now>=deadline {
        return Err(RuntimeError::Identity(autoference_contracts::file_identity::IdentityError::Deadline));
    }
    let max_age=max_age.min(crate::supervision::linux_limits::CpuReferenceSafety::MAXIMUM_AGE);
    let mut reserves=reserves;
    if let Some(ram)=&resources.host_memory {
        reserves.host_bytes=crate::hardware::weight_workspace::reference_ram_reserve(
            ram.value.total_bytes,reserves.host_bytes);
    }
    let reported=resources.project_capacity(now,max_age,reserves,MemoryPath::CpuOnly);
    let capacity=compare_allocation(&observation,estimate,memory,reported.host,reported.logical_threads);
    Ok(CpuCandidatePreflight{observation,capacity})
}

/// Compare against limits already net of system reserves. A scoped plan
/// must also check that the entire ceiling fits on the current host.
pub(crate) fn compare_allocation(observed:&RuntimeObservation,estimate:Option<&CpuAllocationEstimate>,
    geometry:Option<crate::local_model::CpuMemoryEstimate>,
    host:ReservedCapacity,logical_threads:ReservedCapacity)->PreflightCapacity {
    use PreflightCapacity::*;
    let Some(estimate)=estimate else {return MissingAllocation;};
    if estimate.model_sha256.as_ref().is_some_and(|digest| *digest!=observed.model.identity.model_sha256)
        || estimate.runtime_sha256!=observed.runtime_identity||estimate.config!=observed.config {
        return MismatchedAllocation;
    }
    // A total CPU budget must also leave room for non-cache allocations.
    // Free memory of the card was checked for `needed` only, so that must cover the hashed file.
    let card_short = observed.config.card.zip(geometry.as_ref().and_then(|m| m.card_bytes)).is_some_and(|(card, bytes)| card.needed() < bytes);
    let peak = geometry.as_ref().and_then(|m| m.required_host(observed.config.on_card()));
    if estimate.required_host_bytes==0 || geometry.is_some_and(|m| estimate.required_host_bytes<=m.cache_bytes)
        || card_short || peak.is_some_and(|bytes| estimate.required_host_bytes < bytes) {
        return InvalidAllocation;
    }
    let memory=match host {
        ReservedCapacity::Available(cap)=>ReservedCapacity::Available(
            crate::hardware::weight_workspace::reference_host_limit(cap)),
        other=>other,
    }.compare(estimate.required_host_bytes);
    let threads=logical_threads.compare(u64::from(observed.config.threads.max(observed.config.threads_batch)));
    match (memory,threads) {
        (CapacityComparison::Insufficient,_)|(_,CapacityComparison::Insufficient)=>InsufficientCapacity,
        (CapacityComparison::WithinReportedCapacity,CapacityComparison::WithinReportedCapacity)
            if peak.is_some()=>WithinReportedCapacity,
        _=>UnknownCapacity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::resources::{ByteCapacity,Timed,AcceleratorMemory};
    use crate::local_model::AuthorizedLocalSelection;
    use crate::runtime::{trust::{fixture,TrustState},DeclaredCpuValues,KvPrecision,ObservedRuntime,RuntimePin,REFERENCE_CONTEXT,REVIEWED_REVISION};
    use std::{fs,fs::File,path::PathBuf,sync::atomic::AtomicU64,time::{SystemTime,UNIX_EPOCH}};
    static SEQ:AtomicU64=AtomicU64::new(0);
    // Existing R01.1 fixture hash; synthetic bytes, not a real executable.
    const RUNTIME:&str="15fbedeb749da8b039f86a189f488ed3ae8a404afcba54870d51aa7ef3e7f7bf";
    struct Fixture(PathBuf);
    impl Fixture {
        fn new()->Self {
            let path=std::env::temp_dir().join(format!("autoference-candidate-preflight-{}-{}-{}",
                std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
                SEQ.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();Self(path)
        }
        fn file(&self,name:&str,bytes:&[u8])->File {
            let path=self.0.join(name);fs::write(&path,bytes).unwrap();File::open(path).unwrap()
        }
        fn plan(&self,context:u32)->(CpuReferencePlan,CpuAllocationEstimate) {
            self.plan_for(&model(context, false), KvPrecision::Q8_0)
        }
        fn plan_for(&self,bytes:&[u8],precision:KvPrecision)->(CpuReferencePlan,CpuAllocationEstimate) {
            let config=CpuReferenceConfig{threads:2,threads_batch:4,batch:256,ubatch:128,precision,context:REFERENCE_CONTEXT, card: None };
            let flags=["--model","--host","--port","--api-key","--no-webui","--ctx-size",
                "--parallel","--threads","--threads-batch","--batch-size","--ubatch-size",
                "--device","--no-kv-offload","--cache-type-k","--cache-type-v",
                "--no-context-shift","--no-repack","--lazy-mode","--flash-attn","--cache-ram","--fit","--spec-type","--no-op-offload",
                "--gpu-layers","--swa-checkpoints","-lv","--mmap"];
            let pin=RuntimePin::from_reviewed_manifest_with_flash_on(REVIEWED_REVISION,&flags,DeclaredCpuValues {
                q8_0_k_and_v:true,f16_k_and_v:precision==KvPrecision::F16,device_none:true,flash_off:true,fit_off:true,
                speculative_none:true,mmap:true,evidence_log4:true,api_key_env_alias:true,
            }).unwrap();
            let cancel=AtomicBool::new(false);
            let closure=fixture::closure(self.file("runtime",b"fixture-runtime-alpha"),1024).unwrap();
            let runtime_identity=closure.identity().to_owned();
            let trusted=closure.trust(&fixture::Trusting(TrustState::LocallyTrusted,REVIEWED_REVISION)).unwrap();
            let runtime=ObservedRuntime::inspect(trusted,pin,deadline(),&cancel).unwrap();
            let file=self.file("model",bytes);
            let identity=AuthorizedLocalSelection::from_open_files(true,vec![file],1024).unwrap()
                .observe(deadline(),&cancel).unwrap().identity.model_sha256;
            let model=AuthorizedLocalSelection::from_open_files(true,vec![File::open(self.0.join("model")).unwrap()],1024).unwrap();
            (runtime.plan_cpu(model,config,8).unwrap(),CpuAllocationEstimate {
                model_sha256:Some(identity),runtime_sha256:runtime_identity,config,required_host_bytes:45,
            })
        }
    }
    impl Drop for Fixture {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn u32b(v:&mut Vec<u8>,n:u32){v.extend(n.to_le_bytes());}
    fn u64b(v:&mut Vec<u8>,n:u64){v.extend(n.to_le_bytes());}
    fn string(v:&mut Vec<u8>,s:&str){u64b(v,s.len() as u64);v.extend(s.as_bytes());}
    fn model(context:u32,dense:bool)->Vec<u8> {
        let mut v=b"GGUF".to_vec();u32b(&mut v,3);u64b(&mut v,1);u64b(&mut v,if dense {6} else {3});
        string(&mut v,"general.architecture");u32b(&mut v,8);string(&mut v,"llama");
        string(&mut v,"llama.context_length");u32b(&mut v,4);u32b(&mut v,context);
        string(&mut v,"llama.block_count");u32b(&mut v,4);u32b(&mut v,1);
        if dense {
            for (key,n) in [("llama.attention.head_count",4),("llama.attention.head_count_kv",1),
                            ("llama.embedding_length",128)] {
                string(&mut v,key);u32b(&mut v,4);u32b(&mut v,n);
            }
        }
        string(&mut v,"a");u32b(&mut v,1);u64b(&mut v,32);u32b(&mut v,2);u64b(&mut v,0);
        v.resize((v.len()+31)&!31,0);v.resize(v.len()+18,0);v
    }
    fn deadline()->Instant {Instant::now()+Duration::from_secs(5)}
    fn reserves()->ResourceReserves {ResourceReserves{host_bytes:10,dedicated_accelerator_bytes:0,disk_bytes:0,logical_threads:1}}
    fn snapshot()->ResourceSnapshot {
        let now=Instant::now();
        ResourceSnapshot {
            // Leave exactly 50 bytes after the system reserve for boundary checks.
            host_memory:Some(Timed{observed_at:now,value:ByteCapacity{
                total_bytes:16 << 30,available_bytes:(8 << 30)+50,
            }}),
            eligible_logical_threads:Some(Timed{observed_at:now,value:5}),
            // This CPU path must never borrow a separate accelerator pool.
            selected_accelerator_memory:Some(Timed{observed_at:now,value:AcceleratorMemory::Dedicated(ByteCapacity{total_bytes:1000,available_bytes:1000})}),
            ..Default::default()
        }
    }
    fn observe(plan:CpuReferencePlan,estimate:Option<&CpuAllocationEstimate>,resources:&ResourceSnapshot)
        ->Result<CpuCandidatePreflight,RuntimeError> {
        observe_cpu_candidate(plan,estimate,resources,reserves(),Duration::from_secs(10),deadline(),&AtomicBool::new(false))
    }
    #[test]
    fn exact_open_observation_without_cache_geometry_abstains() {
        let f=Fixture::new();let (plan,estimate)=f.plan(REFERENCE_CONTEXT);
        let preflight=observe(plan,Some(&estimate),&snapshot()).unwrap();
        assert_eq!(preflight.observation().model.identity.model_sha256,estimate.model_sha256.unwrap());
        assert_eq!(preflight.observation().binary_sha256,RUNTIME);
        assert_eq!(preflight.capacity(),PreflightCapacity::UnknownCapacity);
    }
    #[test]
    fn absent_or_mismatched_geometry_never_becomes_capacity_evidence() {
        let f=Fixture::new();
        let (plan,_)=f.plan(REFERENCE_CONTEXT);
        assert_eq!(observe(plan,None,&snapshot()).unwrap().capacity(),PreflightCapacity::MissingAllocation);
        let (plan,mut e)=f.plan(REFERENCE_CONTEXT);e.model_sha256=Some("b".repeat(64));
        assert_eq!(observe(plan,Some(&e),&snapshot()).unwrap().capacity(),PreflightCapacity::MismatchedAllocation);
        let (plan,mut e)=f.plan(REFERENCE_CONTEXT);e.runtime_sha256="c".repeat(64);
        assert_eq!(observe(plan,Some(&e),&snapshot()).unwrap().capacity(),PreflightCapacity::MismatchedAllocation);
        // ADR-009: the executable digest alone no longer binds an estimate.
        let (plan,mut e)=f.plan(REFERENCE_CONTEXT);e.runtime_sha256=RUNTIME.into();
        assert_eq!(observe(plan,Some(&e),&snapshot()).unwrap().capacity(),PreflightCapacity::MismatchedAllocation);
        let (plan,mut e)=f.plan(REFERENCE_CONTEXT);e.config.threads=8;
        assert_eq!(observe(plan,Some(&e),&snapshot()).unwrap().capacity(),PreflightCapacity::MismatchedAllocation);
        let (plan,mut e)=f.plan(REFERENCE_CONTEXT);e.required_host_bytes=0;
        assert_eq!(observe(plan,Some(&e),&snapshot()).unwrap().capacity(),PreflightCapacity::InvalidAllocation);
    }
    #[test]
    fn stale_unknown_and_insufficient_resources_fail_closed_without_gpu_pooling() {
        let f=Fixture::new();let (plan,mut e)=f.plan(REFERENCE_CONTEXT);e.required_host_bytes=51;
        assert_eq!(observe(plan,Some(&e),&snapshot()).unwrap().capacity(),PreflightCapacity::InsufficientCapacity);
        let (plan,e)=f.plan(REFERENCE_CONTEXT);let mut s=snapshot();
        s.eligible_logical_threads.as_mut().unwrap().value=4;
        assert_eq!(observe(plan,Some(&e),&s).unwrap().capacity(),PreflightCapacity::InsufficientCapacity);
        let (plan,e)=f.plan(REFERENCE_CONTEXT);let mut s=snapshot();
        s.host_memory.as_mut().unwrap().observed_at=Instant::now()+Duration::from_secs(60);
        assert_eq!(observe(plan,Some(&e),&s).unwrap().capacity(),PreflightCapacity::UnknownCapacity);
        let (plan,e)=f.plan(REFERENCE_CONTEXT);
        assert_eq!(observe_cpu_candidate(plan,Some(&e),&snapshot(),reserves(),Duration::ZERO,deadline(),&AtomicBool::new(false))
            .unwrap().capacity(),PreflightCapacity::UnknownCapacity);
    }
    #[cfg(target_os="linux")]
    #[test]
    fn a_card_checked_for_less_than_the_hashed_model_needs_is_refused() {
        use crate::hardware::graphics_card::GraphicsCard;
        let f=Fixture::new();
        let geometry=||crate::local_model::CpuMemoryEstimate {cache_bytes:1,host_bytes:Some(10),card_bytes:Some(20)};
        for (needed,expected) in [(19,PreflightCapacity::InvalidAllocation),(20,PreflightCapacity::WithinReportedCapacity)] {
            let (plan,mut e)=f.plan(REFERENCE_CONTEXT);
            let mut observed=plan.observe(deadline(),&AtomicBool::new(false)).unwrap();
            observed.config.card=Some(GraphicsCard::fixture_for(needed));
            e.config=observed.config;
            // The sum covers both, as with a changed file that moves memory to the card.
            e.required_host_bytes=40;
            assert_eq!(compare_allocation(&observed,Some(&e),Some(geometry()),
                ReservedCapacity::Available(100),ReservedCapacity::Available(8)),expected);
        }
    }
    #[test]
    fn cache_alone_cannot_cover_a_cpu_plan_and_precision_must_match() {
        use PreflightCapacity::*;
        let f=Fixture::new();
        let bytes=model(REFERENCE_CONTEXT,true);
        let mut resources=snapshot();
        resources.host_memory.as_mut().unwrap().value=ByteCapacity {
            total_bytes:16 << 30,available_bytes:16 << 30,
        };
        for (precision,required,expected) in [
            (KvPrecision::Q8_0,35_651_583,InvalidAllocation),
            (KvPrecision::Q8_0,35_651_584,InvalidAllocation),
            (KvPrecision::Q8_0,50_000_000,InvalidAllocation),
            (KvPrecision::Q8_0,6_000_000_000,WithinReportedCapacity),
            (KvPrecision::Q8_0,8_000_000_000,InsufficientCapacity),
            (KvPrecision::F16,50_000_000,InvalidAllocation),
            (KvPrecision::F16,67_108_864,InvalidAllocation),
            (KvPrecision::F16,100_000_000,InvalidAllocation),
            (KvPrecision::F16,6_000_000_000,InvalidAllocation),
            (KvPrecision::F16,7_000_000_000,WithinReportedCapacity),
        ] {
            let (plan,mut e)=f.plan_for(&bytes,precision);
            e.required_host_bytes=required;
            assert_eq!(observe(plan,Some(&e),&resources).unwrap().capacity(),expected);
        }
        let (plan,mut e)=f.plan_for(&bytes,KvPrecision::F16);
        e.config.precision=KvPrecision::Q8_0;
        assert_eq!(observe(plan,Some(&e),&resources).unwrap().capacity(),MismatchedAllocation);
    }

    #[test]
    fn capacity_cannot_spend_the_system_reserve_or_a_stricter_minimum() {
        use PreflightCapacity::*;
        const GIB: u64 = 1 << 30;
        let f=Fixture::new();
        let bytes=model(REFERENCE_CONTEXT,true);
        for (total,available,minimum,expected) in [
            (16*GIB,8*GIB,0,InsufficientCapacity),
            (16*GIB,16*GIB,0,WithinReportedCapacity),
            (16*GIB,16*GIB,9*GIB,WithinReportedCapacity),
            (16*GIB,16*GIB,11*GIB,InsufficientCapacity),
            (100*GIB,21*GIB,0,InsufficientCapacity),
            (100*GIB,23*GIB,0,WithinReportedCapacity),
        ] {
            let (plan,mut e)=f.plan_for(&bytes,KvPrecision::Q8_0);
            e.required_host_bytes=6_000_000_000;
            let mut resources=snapshot();
            resources.host_memory.as_mut().unwrap().value=ByteCapacity {
                total_bytes:total,available_bytes:available,
            };
            let reserve=ResourceReserves{host_bytes:minimum,..reserves()};
            let result=observe_cpu_candidate(plan,Some(&e),&resources,reserve,Duration::from_secs(2),
                deadline(),&AtomicBool::new(false)).unwrap();
            assert_eq!(result.capacity(),expected);
            if expected==WithinReportedCapacity {
                // Both a shorter caller limit and the five-second guard limit apply.
                for (max_age,age) in [(2,3),(10,6)] {
                    let (plan,_)=f.plan_for(&bytes,KvPrecision::Q8_0);
                    resources.host_memory.as_mut().unwrap().observed_at=Instant::now()-Duration::from_secs(age);
                    let stale=observe_cpu_candidate(plan,Some(&e),&resources,reserve,Duration::from_secs(max_age),
                        deadline(),&AtomicBool::new(false)).unwrap();
                    assert_eq!(stale.capacity(),UnknownCapacity);
                }
            }
        }
    }

    #[test]
    fn insufficient_reported_context_is_rejected_by_existing_runtime_contract() {
        let f=Fixture::new();let (plan,e)=f.plan(4096);
        assert!(matches!(observe(plan,Some(&e),&snapshot()),Err(RuntimeError::ModelContextUnestablished)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn scoped_plan_cannot_borrow_host_capacity_or_skip_file_rechecks() {
        use crate::supervision::linux_limits::{CgroupBudget, scope::prepare::CpuPlanWatchError};
        use CpuPlanWatchError::{Allocation, Runtime};
        use PreflightCapacity::*;
        let fixture = Fixture::new();
        let bytes = model(REFERENCE_CONTEXT, true);
        let cancel = AtomicBool::new(false);
        let required = 6_000_000_000u64;
        let ceiling = (required * 100).div_ceil(91);
        let budget = |memory, count, tasks| {
            CgroupBudget::new(memory, 100_000, 100_000, tasks, &[1, 2, 3, 4][..count], &[0]).unwrap()
        };
        for (limit, expected) in [
            (budget(ceiling, 4, 16), None),
            (budget(ceiling - 1, 4, 16), Some(Allocation(InsufficientCapacity))),
            (budget(ceiling, 3, 16), Some(Allocation(InsufficientCapacity))),
            (budget(ceiling, 4, 3), Some(Allocation(InsufficientCapacity))),
        ] {
            let (plan, mut estimate) = fixture.plan_for(&bytes, KvPrecision::Q8_0);
            estimate.required_host_bytes = required;
            let result = limit.observe_cpu_plan(plan, &estimate, deadline(), &cancel);
            assert_eq!(result.err(), expected);
        }
        let limit = budget(ceiling, 4, 16);
        let (plan, e) = fixture.plan(REFERENCE_CONTEXT);
        assert_eq!(limit.observe_cpu_plan(plan, &e, deadline(), &cancel).err(),
            Some(Allocation(UnknownCapacity)));
        let (plan, mut e) = fixture.plan_for(&bytes, KvPrecision::Q8_0);
        e.required_host_bytes = required;
        e.config.threads_batch = 2;
        assert_eq!(limit.observe_cpu_plan(plan, &e, deadline(), &cancel).err(),
            Some(Allocation(MismatchedAllocation)));
        let (plan, mut e) = fixture.plan_for(&bytes, KvPrecision::Q8_0);
        e.required_host_bytes = required;
        fs::write(fixture.0.join("runtime"), b"fixture-runtime-bravo").unwrap();
        assert!(matches!(limit.observe_cpu_plan(plan, &e, deadline(), &cancel), Err(Runtime(_))));
    }

    /// ADR-008 model channel: the observation the CPU watch runs keeps the
    /// hashed handles open, so the `--model` link still names the hashed
    /// inode after the plan is consumed and an unrelated file is opened.
    #[cfg(target_os = "linux")]
    #[test]
    fn observed_plan_keeps_the_hashed_model_open_for_launch() {
        use crate::supervision::linux_limits::CgroupBudget;
        use std::os::unix::fs::MetadataExt;
        let fixture = Fixture::new();
        let cancel = AtomicBool::new(false);
        let required = 6_000_000_000u64;
        let limit = CgroupBudget::new((required * 100).div_ceil(91), 100_000, 100_000, 16, &[1, 2, 3, 4], &[0]).unwrap();
        let (plan, mut estimate) = fixture.plan_for(&model(REFERENCE_CONTEXT, true), KvPrecision::Q8_0);
        estimate.required_host_bytes = required;
        let (_, hold) = limit.observe_cpu_plan(plan, &estimate, deadline(), &cancel).unwrap();
        let _unrelated = fixture.file("unrelated", b"not the model");
        let args = hold.launch_args(50_000).unwrap();
        let link = args.as_slice().last().unwrap();
        let (via_link, hashed) = (fs::metadata(link).unwrap(), fs::metadata(fixture.0.join("model")).unwrap());
        assert_eq!((via_link.dev(), via_link.ino()), (hashed.dev(), hashed.ino()));
        let pinned = fs::metadata(fixture.0.join("runtime")).unwrap();
        for _ in 0..2 {
            let runtime = hold.runtime_handle().unwrap().metadata().unwrap();
            assert_eq!((runtime.dev(), runtime.ino()), (pinned.dev(), pinned.ino()));
        }
    }
}
