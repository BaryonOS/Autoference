//! Explicit, bounded native reuse of a selected completed CPU run and its recorded lineage.
//! No fallback to latest, database mutation, launch, admission or IPC surface.
use autoference_core::historical_learning::{
    compatible::{self, CompatibleRun, CpuArtifacts, Evidence, Refusal, Source},
    Report, StoredRow, MAX_BYTES, MAX_FIELD, MAX_ROWS,
};
use autoference_core::runtime::{CpuReferencePlan, KvPrecision, RuntimeError, RuntimeObservation};
use rusqlite::{Connection, OptionalExtension};
use std::{collections::{BTreeMap,BTreeSet},path::Path};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum LookupError {
    NotAuthorized,
    Cancelled,
    Deadline,
    Missing,
    UnsupportedSchema,
    InvalidSnapshot,
    Limit,
    Runtime(RuntimeError),
    Evidence(Refusal),
}

fn check(deadline:Instant,cancel:&AtomicBool)->Result<(),LookupError> {
    if cancel.load(Ordering::Acquire) { return Err(LookupError::Cancelled); }
    if Instant::now()>=deadline { return Err(LookupError::Deadline); }
    Ok(())
}

fn valid_run_id(run_id:&str)->bool {
    !run_id.is_empty() && run_id.len()<=128
        && run_id.bytes().all(|b|b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

/// The trusted native caller must separately obtain affirmative reuse
/// authorization for this precise source run, resolve an approved engine DB
/// and establish current environment/topology independently of the source.
/// Consume the existing authorized open-file plan for fresh content observation.
/// Neither this result nor a historical hypothesis can authorize inference.
pub fn analyze_selected_cpu(
    path:&Path, affirmative:bool, run_id:&str, current_metadata:&str,
    plan:CpuReferencePlan, deadline:Instant, cancel:&Arc<AtomicBool>,
)->Result<CompatibleRun,LookupError> {
    if !affirmative || !valid_run_id(run_id) { return Err(LookupError::NotAuthorized); }
    check(deadline,cancel)?;
    if current_metadata.len()>MAX_FIELD {return Err(LookupError::Limit);}
    let observation=plan.observe(deadline,cancel).map_err(LookupError::Runtime)?;
    let artifacts=artifact_binding(&observation);
    compatible::verify_current_cpu(current_metadata,&artifacts).map_err(LookupError::Evidence)?;
    let lookup_deadline=deadline.min(Instant::now()+Duration::from_secs(5));
    check(lookup_deadline,cancel)?;
    let opened=super::super::open_read_only(path);
    check(lookup_deadline,cancel)?;
    let mut conn=opened.map_err(|_|LookupError::InvalidSnapshot)?.ok_or(LookupError::Missing)?;
    let sql_error=|_:rusqlite::Error| {
        check(lookup_deadline,cancel).err().unwrap_or(LookupError::InvalidSnapshot)
    };
    let cancellation=Arc::clone(cancel);
    conn.progress_handler(1000,Some(move||cancellation.load(Ordering::Acquire)||Instant::now()>=lookup_deadline))
        .map_err(sql_error)?;
    let tx=conn.unchecked_transaction().map_err(sql_error)?;
    let result=read_snapshot(&tx,run_id,current_metadata,&artifacts,lookup_deadline,cancel)?;
    check(lookup_deadline,cancel)?;
    tx.commit().map_err(sql_error)?;
    check(lookup_deadline,cancel)?;
    Ok(result)
}

fn artifact_binding(observation:&RuntimeObservation)->CpuArtifacts<'_> {
    CpuArtifacts {
        model_sha256:&observation.model.identity.model_sha256,
        binary_sha256:&observation.binary_sha256,
        context_capacity:u64::from(observation.config.context),
        kv_precision:match observation.config.precision {KvPrecision::Q8_0=>"q8_0",KvPrecision::F16=>"f16"},
    }
}

struct OwnedSource {
    run_id:String,
    status:String,
    signature:String,
    metadata:String,
}
impl OwnedSource {
    fn borrowed(&self)->Source<'_>{
        Source{run_id:&self.run_id,status:&self.status,signature:&self.signature,metadata:&self.metadata}
    }
}
fn read_source(conn:&Connection,run_id:&str,deadline:Instant,cancel:&AtomicBool)
    ->Result<OwnedSource,LookupError> {
    let sql_error=|_:rusqlite::Error|check(deadline,cancel).err().unwrap_or(LookupError::InvalidSnapshot);
    check(deadline,cancel)?;
    let count:i64=conn.query_row("SELECT COUNT(*) FROM runs WHERE id=?1",[run_id],|r|r.get(0)).map_err(sql_error)?;
    if count==0{return Err(LookupError::Missing);}
    if count!=1{return Err(LookupError::InvalidSnapshot);}
    let source:Option<(Option<String>,Option<String>,Option<String>)>=conn.query_row(
        "SELECT CASE WHEN length(CAST(status AS BLOB))<=128 THEN status END,
         CASE WHEN length(CAST(signature AS BLOB))<=64 THEN signature END,
         CASE WHEN length(CAST(metadata AS BLOB))<=?2 THEN metadata END
         FROM runs WHERE id=?1",
        rusqlite::params![run_id,MAX_FIELD as i64],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))
        .optional().map_err(sql_error)?;
    let Some((Some(status),Some(signature),Some(metadata)))=source else{return Err(LookupError::InvalidSnapshot);};
    if status!="completed"{return Err(LookupError::InvalidSnapshot);}
    Ok(OwnedSource{run_id:run_id.to_owned(),status,signature,metadata})
}

pub(crate) const ROW_FIELDS:&str="id, CASE WHEN length(CAST(signature AS BLOB))<=64 THEN signature END,
         CASE WHEN length(CAST(phase AS BLOB))<=128 THEN phase END,
         CASE WHEN length(CAST(category AS BLOB))<=128 THEN category END,
         CASE WHEN length(CAST(status AS BLOB))<=128 THEN status END,
         CASE WHEN length(CAST(config_key AS BLOB))<=?2 THEN config_key END,
         CASE WHEN length(CAST(config AS BLOB))<=?2 THEN config END,
         CASE WHEN length(CAST(data AS BLOB))<=?2 THEN data END";

pub(crate) fn read_row(row:&rusqlite::Row<'_>,bytes:&mut usize)->Result<(u64,StoredRow),LookupError>{
    let id:i64=row.get(0).map_err(|_|LookupError::InvalidSnapshot)?;
    let id=u64::try_from(id).ok().filter(|id|*id>0).ok_or(LookupError::InvalidSnapshot)?;
    let mut values=Vec::with_capacity(7);
    for i in 1..8 {
        let Some(s)=row.get::<_,Option<String>>(i).map_err(|_|LookupError::InvalidSnapshot)? else {
            return Err(LookupError::InvalidSnapshot);
        };
        *bytes=bytes.checked_add(s.len()).filter(|n|*n<=MAX_BYTES).ok_or(LookupError::Limit)?;
        values.push(s);
    }
    let mut v=values.into_iter();
    Ok((id,StoredRow{signature:v.next().unwrap(),phase:v.next().unwrap(),category:v.next().unwrap(),
        status:v.next().unwrap(),key:v.next().unwrap(),config:v.next().unwrap(),data:v.next().unwrap()}))
}

pub(crate) fn read_snapshot(
    conn:&Connection,run_id:&str,current_metadata:&str,artifacts:&CpuArtifacts<'_>,
    deadline:Instant,cancel:&AtomicBool,
)->Result<CompatibleRun,LookupError> {
    let sql_error=|_:rusqlite::Error|check(deadline,cancel).err().unwrap_or(LookupError::InvalidSnapshot);
    check(deadline,cancel)?;
    let version:i64=conn.query_row("PRAGMA user_version",[],|r|r.get(0)).map_err(sql_error)?;
    if version!=1{return Err(LookupError::UnsupportedSchema);}
    let tables:i64=conn.query_row(
        "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name IN ('runs','experiments')",[],|r|r.get(0))
        .map_err(sql_error)?;
    if tables!=2{return Err(LookupError::InvalidSnapshot);}
    let source=read_source(conn,run_id,deadline,cancel)?;
    let mut bytes=current_metadata.len().checked_add(source.metadata.len()).ok_or(LookupError::Limit)?;
    let mut stmt=conn.prepare(&format!("SELECT {ROW_FIELDS} FROM experiments WHERE run_id=?1 ORDER BY id LIMIT ?3"))
        .map_err(sql_error)?;
    let mut cursor=stmt.query(rusqlite::params![run_id,MAX_FIELD as i64,(MAX_ROWS+1) as i64]).map_err(sql_error)?;
    let(mut ids,mut rows)=(Vec::new(),Vec::new());
    while let Some(row)=cursor.next().map_err(sql_error)? {
        check(deadline,cancel)?;
        if rows.len()>=MAX_ROWS{return Err(LookupError::Limit);}
        let(id,record)=read_row(row,&mut bytes)?;
        ids.push(id);rows.push(record);
    }
    drop(cursor);
    drop(stmt);
    let lineage=compatible::flattened_sources(Some(run_id),current_metadata,artifacts,source.borrowed(),deadline)
        .map_err(LookupError::Evidence)?;
    let total=ids.len().checked_add(lineage.iter().map(|r|r.ids().len()).sum::<usize>())
        .filter(|n|*n<=MAX_ROWS).ok_or(LookupError::Limit)?;
    let mut requested=ids.clone();
    for source in &lineage {requested.extend_from_slice(source.ids());}
    if !super::sources_allowed(conn,&requested).map_err(sql_error)? {
        return Err(LookupError::InvalidSnapshot);
    }
    check(deadline,cancel)?;
    if lineage.is_empty(){
        let report=compatible::analyze_direct_cpu_run(Some(run_id),current_metadata,artifacts,
            source.borrowed(),&ids,&rows,deadline).map_err(LookupError::Evidence)?;
        check(deadline,cancel)?;
        return Ok(report);
    }
    let mut report=CompatibleRun{cells:BTreeMap::new(),source_runs:BTreeMap::new(),
        direct_attempts:None,rejected_rows:0,out_of_scope:BTreeMap::new(),
        analysis:Report::unavailable("learning_inherited_attempts_incomplete")};
    let mut seen=BTreeSet::new();
    for (id,row) in ids.into_iter().zip(rows.iter()){
        check(deadline,cancel)?;
        if !seen.insert(id)||row.signature!=source.signature{return Err(LookupError::InvalidSnapshot);}
        let cell=compatible::cpu_screen_cell(Some(run_id),current_metadata,source.borrowed(),
            Evidence{run_id,experiment_id:id,row},"combined",deadline);
        retain_cell(&mut report,run_id,cell)?;
    }
    // Query only the exact authorized IDs. No recursion, scan of unrelated
    // experiments or fallback to another session when a referenced row is absent.
    let mut stmt=conn.prepare(&format!("SELECT {ROW_FIELDS} FROM experiments WHERE run_id=?1 AND id=?3 LIMIT 2"))
        .map_err(sql_error)?;
    for authorization in &lineage {
        let original=read_source(conn,authorization.run_id(),deadline,cancel)?;
        if original.signature!=authorization.signature(){return Err(LookupError::InvalidSnapshot);}
        bytes=bytes.checked_add(original.metadata.len()).filter(|n|*n<=MAX_BYTES).ok_or(LookupError::Limit)?;
        for &id in authorization.ids() {
            check(deadline,cancel)?;
            if !seen.insert(id){return Err(LookupError::InvalidSnapshot);}
            let mut cursor=stmt.query(rusqlite::params![original.run_id,MAX_FIELD as i64,id as i64]).map_err(sql_error)?;
            let Some(row)=cursor.next().map_err(sql_error)? else{return Err(LookupError::Missing);};
            let (actual,row)=read_row(row,&mut bytes)?;
            if actual!=id||row.signature!=original.signature||cursor.next().map_err(sql_error)?.is_some(){
                return Err(LookupError::InvalidSnapshot);
            }
            let cell=compatible::inherited_cpu_screen_cell(current_metadata,authorization,original.borrowed(),
                Evidence{run_id:&original.run_id,experiment_id:id,row:&row},deadline);
            // An authorized inherited ID declares an eligible positive
            // observation. If it no longer validates, the lineage is stale;
            // do not silently return a partial accepted source list. A
            // still-valid row outside this CPU screen slice is recorded only.
            match cell {
                Err(Refusal::OutOfScope(reason))=>{report.out_of_scope.insert(id,reason);}
                cell=>retain_cell(&mut report,&original.run_id,Ok(cell.map_err(LookupError::Evidence)?))?,
            }
        }
    }
    if seen.len()!=total||report.source_runs.len()+report.rejected_rows+report.out_of_scope.len()!=total{
        return Err(LookupError::InvalidSnapshot);
    }
    for ids in report.cells.values_mut(){ids.sort_unstable();}
    // The historical authorizations list positive observations, not the
    // complete prior attempt set. Never propose a new candidate from it.
    report.analysis.eligible_rows=report.source_runs.len();
    report.analysis.unique_cells=report.cells.len();
    check(deadline,cancel)?;
    Ok(report)
}

fn retain_cell(report:&mut CompatibleRun,run_id:&str,
    cell:Result<compatible::CompatibleCell,Refusal>)->Result<(),LookupError>{
    match cell{
        Ok(cell)=>{
            if report.source_runs.insert(cell.experiment_id,run_id.to_owned()).is_some(){
                return Err(LookupError::InvalidSnapshot);
            }
            report.cells.entry(cell.key).or_default().push(cell.experiment_id);
        }
        Err(Refusal::InvalidEvidence)=>report.rejected_rows+=1,
        Err(error)=>return Err(LookupError::Evidence(error)),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoference_core::runtime::REFERENCE_CONTEXT;
    fn db()->Connection {
        let conn=Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA user_version=1;
            CREATE TABLE runs(id TEXT PRIMARY KEY,signature TEXT,status TEXT,metadata TEXT);
            CREATE TABLE experiments(id INTEGER PRIMARY KEY,run_id TEXT,signature TEXT,
                phase TEXT,category TEXT,status TEXT,config_key TEXT,config TEXT,data TEXT);
            INSERT INTO runs VALUES('selected','bad','completed','{}');
            INSERT INTO runs VALUES('other','bad','completed','{}');").unwrap();
        conn
    }
    fn lookup(conn:&Connection,id:&str)->Result<CompatibleRun,LookupError> {
        read_snapshot(conn,id,"{}", &CpuArtifacts{model_sha256:"invalid",binary_sha256:"invalid",
            context_capacity:524288,kv_precision:"q8_0"},Instant::now()+Duration::from_secs(2),
            &AtomicBool::new(false))
    }
    #[test]
    fn absent_selection_never_falls_back_and_malformed_source_is_unchanged() {
        let conn=db();
        assert!(matches!(lookup(&conn,"missing"),Err(LookupError::Missing)));
        assert!(matches!(lookup(&conn,"selected"),Err(LookupError::Evidence(_))));
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM runs",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        assert_eq!(conn.query_row("SELECT metadata FROM runs WHERE id='selected'",[],|r|r.get::<_,String>(0)).unwrap(),"{}");
    }
    #[test]
    fn refuses_running_unknown_schema_and_excess_rows() {
        let conn=db();
        conn.execute("UPDATE runs SET status='running' WHERE id='selected'",[]).unwrap();
        assert!(matches!(lookup(&conn,"selected"),Err(LookupError::InvalidSnapshot)));
        conn.execute("UPDATE runs SET status='completed' WHERE id='selected'",[]).unwrap();
        conn.execute_batch("PRAGMA user_version=2;").unwrap();
        assert!(matches!(lookup(&conn,"selected"),Err(LookupError::UnsupportedSchema)));
        conn.execute_batch("PRAGMA user_version=1;").unwrap();
        for i in 0..=MAX_ROWS {
            conn.execute("INSERT INTO experiments VALUES(?1,'selected','bad','screen','random','unsafe','{}','{}','{}')",[i as i64+1]).unwrap();
        }
        assert!(matches!(lookup(&conn,"selected"),Err(LookupError::Limit)));
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM experiments",[],|r|r.get::<_,i64>(0)).unwrap(),(MAX_ROWS+1) as i64);
    }
    // Synthetic positive fixture; the component digests were independently
    // computed from research_campaign.py's v2 canonical identity formula.
    const IDENTITY:&str=r#"{"components":{"engine":"78a4d16fcbbc5ff53a62383f9bd147fa0678df783037283bd2e15157a223e57b","environment":"a2019f4351ba7fbf125bdbce45a9e44d47fe0b6a9b51ddc7a4cc9314cffee6f9","hardware":"002478fdf1b9f21fba883628a4ccbc04ef152fb0ffc8a081af3ae5c4c9749d74","model":"b42a19aa08c8eda5b54ff7dedca16546a342bfe20da65c1377403feb7a74a960","workload":"e46147defa6856f9df2e359c717e1f921b69c9241b4621d2ca4d6b20a0b7684a"},"schema":"measurement-identity-v2","signature":"7a80a0cdaa411dfb87087ea2740d6f143f3701f2df2b8a1a20f6181aeb381a79"}"#;
    const META:&str=r#"{"version":"0.1.9","signature":"@SIGNATURE@","session_id":"@RUN@","mode":"adaptive","protocol":"native-sse-cold512-gen64-v6-evidence-log4-q8_0","kv_cache":"q8_0","context":524288,"server_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","server_version":"fixture-engine","model":{"sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},"hardware":{"cpuinfo":"model name : Synthetic CPU\nflags : a b","affinity":{"all":[0,1,2]},"cores":[[0],[1],[2]],"l3":[]},"platform_inventory":{"kernel":"fixture","os_release":"fixture","cmake_options":{}},"initial_telemetry":{"mem_total":68719476736,"gpus":[]},"safe_gpu":null,"runtime_evidence_logging":{"level":4},"search_space":{"affinity":["all"],"threads":[2],"threads_batch":[2],"batch":[128],"ubatch":[32],"gpu_layers":[0],"kv_offload":[false]},"numeric_bounds":{},"measurement_identity":{"components":{"engine":"78a4d16fcbbc5ff53a62383f9bd147fa0678df783037283bd2e15157a223e57b","environment":"a2019f4351ba7fbf125bdbce45a9e44d47fe0b6a9b51ddc7a4cc9314cffee6f9","hardware":"002478fdf1b9f21fba883628a4ccbc04ef152fb0ffc8a081af3ae5c4c9749d74","model":"b42a19aa08c8eda5b54ff7dedca16546a342bfe20da65c1377403feb7a74a960","workload":"e46147defa6856f9df2e359c717e1f921b69c9241b4621d2ca4d6b20a0b7684a"},"schema":"measurement-identity-v2","signature":"7a80a0cdaa411dfb87087ea2740d6f143f3701f2df2b8a1a20f6181aeb381a79"},"resume_sources":@RESUME@}"#;
    const CONFIG:&str=r#"{"affinity":"all","batch":128,"gpu_layers":0,"kv_offload":false,"threads":2,"threads_batch":2,"ubatch":32}"#;
    const DATA:&str=r#"{"config":{"affinity":"all","batch":128,"gpu_layers":0,"kv_offload":false,"threads":2,"threads_batch":2,"ubatch":32},"physical_execution_started":true,"metrics":{"gen":25,"prefill":100,"ttft":5,"wall":8},"screen":[{"gen":25,"prefill":100,"ttft":5,"wall":8,"prompt_tokens":512,"total_prompt_tokens":512,"cached_tokens":0,"generated_tokens":64,"stream_token_count":64,"token_ids_sha256":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"}],"evidence":{"context_verified":true,"gpu_placement_verified":true,"kv_precision_log_evidence":true,"kv_placement_verified":true},"guard":{"state":"stopped","supervisor_valid":true,"cleanup_confirmed":true,"watchdog_returncode":0}}"#;
    fn manifest(run:&str,signature:&str,resume:&str)->String{
        META.replace("@RUN@",run).replace("@SIGNATURE@",signature).replace("@RESUME@",resume)
    }

    fn quarantine_index(conn: &Connection) {
        conn.execute_batch("CREATE TABLE local_profile_schema(version INTEGER);
            INSERT INTO local_profile_schema VALUES(1);
            CREATE TABLE local_profiles(experiment_id INTEGER,reference_id INTEGER,state TEXT);
            CREATE TABLE local_profile_history(id INTEGER);
            CREATE TABLE local_profile_incumbents(context TEXT);").unwrap();
    }

    #[test]
    fn quarantine_check_is_bounded_and_requires_an_intact_optional_extension() {
        use super::super::sources_allowed;
        let conn=db();
        let ids:Vec<u64>=(1..=MAX_ROWS as u64).collect();
        assert!(sources_allowed(&conn,&ids).unwrap());
        quarantine_index(&conn);
        assert!(sources_allowed(&conn,&ids).unwrap());
        assert!(!sources_allowed(&conn,&[0]).unwrap());
        assert!(!sources_allowed(&conn,&[u64::MAX]).unwrap());
        assert!(!sources_allowed(&conn,&vec![1;MAX_ROWS+1]).unwrap());
        conn.execute("INSERT INTO local_profiles VALUES(?1,1,NULL)",[MAX_ROWS as i64]).unwrap();
        assert!(!sources_allowed(&conn,&ids).unwrap());
        conn.execute("UPDATE local_profile_schema SET version=2",[]).unwrap();
        assert!(!sources_allowed(&conn,&[2]).unwrap());
        conn.execute_batch("UPDATE local_profile_schema SET version=1;
            DROP TABLE local_profiles; CREATE VIEW local_profiles AS SELECT 1 WHERE 0;").unwrap();
        assert!(!sources_allowed(&conn,&[2]).unwrap());
    }

    #[test]
    fn predictor_refuses_quarantined_sources_without_using_an_older_session() {
        let conn=db();
        let signature="d".repeat(64);
        let meta=manifest("selected",&signature,"[]");
        conn.execute_batch("ALTER TABLE runs ADD COLUMN ended REAL DEFAULT 0").unwrap();
        conn.execute("UPDATE runs SET signature=?1,metadata=?2,ended=2 WHERE id='selected'",
            rusqlite::params![signature,meta]).unwrap();
        conn.execute("INSERT INTO experiments VALUES(1,'selected',?1,'screen','random','ok',?2,?2,?3)",
            rusqlite::params![signature,CONFIG,DATA]).unwrap();
        let scoped=|model:Option<&str>,stopped|super::super::analyze_snapshot(&conn,super::super::Execution::Cpu,
            Instant::now()+Duration::from_secs(2),model,&AtomicBool::new(stopped)).unwrap();
        let read=||scoped(None,false);
        assert_eq!(read().eligible_rows,1);
        let expected="b".repeat(64);
        assert_eq!(scoped(Some(&expected),false).eligible_rows,1);
        assert_eq!(scoped(Some(&expected),true).state,"learning_deadline");
        assert_eq!(scoped(Some(&"a".repeat(64)),false).state,"learning_model_mismatch");
        assert_eq!(scoped(Some(""),false).state,"learning_incompatible");
        quarantine_index(&conn);
        conn.execute("INSERT INTO local_profiles VALUES(2,3,'quarantined')",[]).unwrap();
        assert_eq!(read().eligible_rows,1);
        for (candidate,reference,state) in [(1,3,"quarantined"),(2,1,"quarantined"),(1,3,"unknown")] {
            conn.execute("UPDATE local_profiles SET experiment_id=?1,reference_id=?2,state=?3",
                rusqlite::params![candidate,reference,state]).unwrap();
            let report=read();
            assert_eq!(scoped(Some(&expected),false).state,"learning_incompatible");
            assert_eq!(report.state,"learning_incompatible");
            assert_eq!(report.eligible_rows,0);
            assert!(report.hypothesis.is_none() && report.evaluation.is_none());
        }
        conn.execute("UPDATE local_profiles SET state='eligible'",[]).unwrap();
        assert_eq!(read().eligible_rows,1);
        conn.execute("DROP TABLE local_profile_history",[]).unwrap();
        assert_eq!(read().state,"learning_incompatible");
    }

    #[test]
    fn flattened_lookup_reads_exact_original_ids_without_hypothesis_or_mutation(){
        let conn=db();
        let selected_sig="d".repeat(64);
        let original_sig="e".repeat(64);
        let other_sig="f".repeat(64);
        let resume=format!(r#"[{{"run_id":"original","signature":"{original_sig}","measurement_identity":{IDENTITY},"experiment_ids":[2]}}]"#);
        let nested=format!(r#"[{{"run_id":"other","signature":"{other_sig}","measurement_identity":{IDENTITY},"experiment_ids":[4]}}]"#);
        let selected=manifest("selected",&selected_sig,&resume);
        let original=manifest("original",&original_sig,&nested);
        let other=manifest("other",&other_sig,"[]");
        conn.execute("UPDATE runs SET signature=?1,metadata=?2 WHERE id='selected'",rusqlite::params![selected_sig,selected]).unwrap();
        conn.execute("UPDATE runs SET signature=?1,metadata=?2 WHERE id='other'",rusqlite::params![other_sig,other]).unwrap();
        conn.execute("INSERT INTO runs VALUES('original',?1,'completed',?2)",rusqlite::params![original_sig,original]).unwrap();
        for (id,run,sig) in [(1_i64,"selected",&selected_sig),(2,"original",&original_sig),
            (3,"original",&original_sig),(4,"other",&other_sig)]{
            conn.execute("INSERT INTO experiments VALUES(?1,?2,?3,'screen','random','ok',?4,?4,?5)",
                rusqlite::params![id,run,sig,CONFIG,DATA]).unwrap();
        }
        let current=manifest("current",&selected_sig,"[]");
        let binary="a".repeat(64);let model="b".repeat(64);
        let artifacts=CpuArtifacts{model_sha256:&model,binary_sha256:&binary,context_capacity:524288,kv_precision:"q8_0"};
        let cancel=AtomicBool::new(false);
        let read=||read_snapshot(&conn,"selected",&current,&artifacts,Instant::now()+Duration::from_secs(2),&cancel);
        // Every value of every table, not a row count: an UPDATE or INSERT anywhere is caught.
        let dump=||{
            let tables:Vec<String>=conn.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name").unwrap()
                .query_map([],|r|r.get(0)).unwrap().collect::<Result<_,_>>().unwrap();
            let mut rows=Vec::new();
            for table in tables {
                let mut statement=conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
                let columns=statement.column_count();
                for row in statement.query_map([],|r|(0..columns).map(|i|r.get::<_,rusqlite::types::Value>(i))
                    .collect::<Result<Vec<_>,_>>()).unwrap() {
                    rows.push(format!("{table}:{:?}",row.unwrap()));
                }
            }
            rows.sort();
            rows
        };
        let before=dump();
        let r=read().unwrap();
        assert_eq!(dump(),before);
        assert_eq!(r.source_runs,BTreeMap::from([(1,"selected".to_owned()),(2,"original".to_owned())]));
        assert_eq!(r.cells.values().collect::<Vec<_>>(),vec![&vec![1,2]]);
        assert_eq!(r.analysis.state,"learning_inherited_attempts_incomplete");
        assert!(r.direct_attempts.is_none());
        assert!(r.analysis.hypothesis.is_none()&&r.analysis.evaluation.is_none());
        assert_eq!(r.rejected_rows,0);
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM experiments",[],|r|r.get::<_,i64>(0)).unwrap(),4);
        quarantine_index(&conn);
        conn.execute("INSERT INTO local_profiles VALUES(3,4,'quarantined')",[]).unwrap();
        assert_eq!(read().unwrap().source_runs.len(),2);
        for affected in [2,1] {
            conn.execute("UPDATE local_profiles SET experiment_id=?1",[affected]).unwrap();
            assert!(matches!(read(),Err(LookupError::InvalidSnapshot)));
        }
        conn.execute("DELETE FROM local_profiles",[]).unwrap();
        conn.execute("UPDATE experiments SET status='unsafe' WHERE id=2",[]).unwrap();
        assert!(matches!(read(),Err(LookupError::Evidence(Refusal::InvalidEvidence))));
        conn.execute("UPDATE experiments SET status='ok',run_id='other' WHERE id=2",[]).unwrap();
        let refused=dump();
        assert!(matches!(read(),Err(LookupError::Missing)));
        assert_eq!(dump(),refused);
    }

    /// Python's resume_rows lists every valid observation, so a real lineage
    /// carries reference and hybrid rows. They are recorded as out of scope;
    /// the same rows, once failed, synthetic or tampered, still refuse.
    #[test]
    fn inherited_rows_outside_the_cpu_screen_are_recorded_and_invalid_ones_refuse(){
        use serde_json::{json,Value};
        let conn=db();
        let (selected_sig,original_sig)=("d".repeat(64),"e".repeat(64));
        let resume=format!(r#"[{{"run_id":"original","signature":"{original_sig}","measurement_identity":{IDENTITY},"experiment_ids":[2,3,4]}}]"#);
        conn.execute("UPDATE runs SET signature=?1,metadata=?2 WHERE id='selected'",
            rusqlite::params![selected_sig,manifest("selected",&selected_sig,&resume)]).unwrap();
        conn.execute("INSERT INTO runs VALUES('original',?1,'completed',?2)",
            rusqlite::params![original_sig,manifest("original",&original_sig,"[]").replace(
                r#""gpu_layers":[0],"kv_offload":[false]"#,r#""gpu_layers":[0,1],"kv_offload":[false,true]"#)]).unwrap();
        let mut reference:Value=serde_json::from_str(DATA).unwrap();
        let sample=reference["screen"][0].clone();
        reference["screen"]=json!([sample.clone(),sample]);
        let hybrid=|s:&str|s.replace(r#""gpu_layers":0,"kv_offload":false"#,r#""gpu_layers":1,"kv_offload":true"#);
        for (id,run,sig,phase,category,config,data) in [
            (1_i64,"selected",&selected_sig,"screen","random",CONFIG.to_owned(),DATA.to_owned()),
            (2,"original",&original_sig,"screen","random",CONFIG.to_owned(),DATA.to_owned()),
            (3,"original",&original_sig,"reference","reference:primary",CONFIG.to_owned(),reference.to_string()),
            (4,"original",&original_sig,"screen","exploit",hybrid(CONFIG),hybrid(DATA))] {
            conn.execute("INSERT INTO experiments VALUES(?1,?2,?3,?4,?5,'ok',?6,?6,?7)",
                rusqlite::params![id,run,sig,phase,category,config,data]).unwrap();
        }
        let current=manifest("current",&selected_sig,"[]");
        let binary="a".repeat(64);let model="b".repeat(64);
        let artifacts=CpuArtifacts{model_sha256:&model,binary_sha256:&binary,context_capacity:524288,kv_precision:"q8_0"};
        let read=||read_snapshot(&conn,"selected",&current,&artifacts,Instant::now()+Duration::from_secs(2),&AtomicBool::new(false));
        let r=read().unwrap();
        assert_eq!(r.source_runs,BTreeMap::from([(1,"selected".to_owned()),(2,"original".to_owned())]));
        assert_eq!(r.out_of_scope,BTreeMap::from([(3,"non_screen_phase"),(4,"hybrid_execution")]));
        assert_eq!((r.rejected_rows,r.analysis.eligible_rows),(0,2));
        assert!(r.analysis.hypothesis.is_none());
        for (id,tamper) in [(3,"UPDATE experiments SET status='unsafe' WHERE id=?1"),
            (3,"UPDATE experiments SET data=replace(data,'\"cleanup_confirmed\":true','\"cleanup_confirmed\":false') WHERE id=?1"),
            (3,"UPDATE experiments SET data=replace(data,'\"physical_execution_started\":true','\"physical_execution_started\":false') WHERE id=?1"),
            (4,"UPDATE experiments SET data=replace(data,'{\"config\"','{\"synthetic\":true,\"config\"') WHERE id=?1"),
            (4,"UPDATE experiments SET category='fixture' WHERE id=?1"),
            // Outside the source run's recorded domain: stale lineage, not an exclusion.
            (4,"UPDATE experiments SET config_key=replace(config_key,'\"batch\":128','\"batch\":256'),
                config=replace(config,'\"batch\":128','\"batch\":256'),data=replace(data,'\"batch\":128','\"batch\":256') WHERE id=?1")] {
            let saved:String=conn.query_row("SELECT data||category||status FROM experiments WHERE id=?1",[id],|r|r.get(0)).unwrap();
            conn.execute("SAVEPOINT tamper",[]).unwrap();
            conn.execute(tamper,[id]).unwrap();
            assert_ne!(conn.query_row("SELECT data||category||status FROM experiments WHERE id=?1",[id],|r|r.get::<_,String>(0)).unwrap(),saved);
            assert!(matches!(read(),Err(LookupError::Evidence(Refusal::InvalidEvidence))),"{tamper}");
            conn.execute("ROLLBACK TO tamper",[]).unwrap();
            conn.execute("RELEASE tamper",[]).unwrap();
        }
        assert_eq!(read().unwrap().out_of_scope.len(),2);
    }

    /// Distinct positive CPU screen cells over a batch range, a smooth
    /// synthetic outcome and untried levels, enough for the existing analyzer
    /// to validate and propose. Synthetic input, not a measurement.
    fn learnable_run(conn:&Connection,meta:&str)->String {
        use serde_json::{json,Value};
        let signature="d".repeat(64);
        let mut meta:Value=serde_json::from_str(meta).unwrap();
        meta["search_space"]["batch"]=json!((1..=64).map(|i|i*64).collect::<Vec<_>>());
        meta["numeric_bounds"]=json!({"batch":[64,4096,64]});
        let meta=meta.to_string();
        conn.execute("INSERT OR REPLACE INTO runs(id,signature,status,metadata) VALUES('selected',?1,'completed',?2)",
            rusqlite::params![signature,meta]).unwrap();
        let template:Value=serde_json::from_str(DATA).unwrap();
        for i in (1..=64_i64).filter(|i|i%3!=0) {
            let batch=i*64;
            let mut data=template.clone();
            data["config"]["batch"]=json!(batch);
            let (generation,prefill)=(20.0+batch as f64/256.0,100.0+batch as f64/16.0);
            for metrics in ["metrics","screen"] {
                let target=if metrics=="metrics"{&mut data[metrics]}else{&mut data[metrics][0]};
                target["gen"]=json!(generation);
                target["prefill"]=json!(prefill);
            }
            conn.execute("INSERT INTO experiments(id,run_id,signature,phase,category,status,config_key,config,data)
                VALUES(?1,'selected',?2,'screen','random','ok',?3,?3,?4)",
                rusqlite::params![i,signature,data["config"].to_string(),data.to_string()]).unwrap();
        }
        meta
    }

    fn assert_validated_and_repeatable(first:&CompatibleRun,second:&CompatibleRun){
        assert_eq!(first.analysis.state,"learning_validated");
        assert!(first.analysis.hypothesis.is_some());
        assert!(first.out_of_scope.is_empty()&&first.rejected_rows==0);
        assert_eq!(first.direct_attempts.as_ref().map(Vec::len),Some(first.cells.len()));
        assert_eq!(first.cells,second.cells);
        assert_eq!(first.direct_attempts,second.direct_attempts);
        assert_eq!(format!("{:?}",first.analysis),format!("{:?}",second.analysis));
    }

    /// Reuse path, direct branch: the same snapshot gives the same cells,
    /// evaluation and proposed hypothesis on every read.
    #[test]
    fn direct_lookup_reproduces_the_same_hypothesis(){
        let conn=db();
        let current=learnable_run(&conn,&manifest("selected",&"d".repeat(64),"[]"));
        let binary="a".repeat(64);let model="b".repeat(64);
        let artifacts=CpuArtifacts{model_sha256:&model,binary_sha256:&binary,context_capacity:524288,kv_precision:"q8_0"};
        let read=||read_snapshot(&conn,"selected",&current,&artifacts,Instant::now()+Duration::from_secs(5),&AtomicBool::new(false)).unwrap();
        let first=read();
        assert_validated_and_repeatable(&first,&read());
        // The hypothesis is an untried level of the recorded domain.
        let hypothesis=first.analysis.hypothesis.unwrap();
        assert_eq!((hypothesis.parameter,hypothesis.value%(3*64)),("batch",0),"{hypothesis:?}");
    }

    /// "No execution": the lookup path's own modules name no process API.
    /// Callees (the core plan's `observe`, `open_read_only`) are not covered.
    #[test]
    fn lookup_modules_name_no_process_api(){
        for (name,source) in [("storage selected.rs",include_str!("selected.rs")),
            ("storage historical_learning.rs",include_str!("../historical_learning.rs")),
            ("contracts compatible.rs",include_str!("../../../contracts/src/historical_learning/compatible.rs")),
            ("contracts historical_learning.rs",include_str!("../../../contracts/src/historical_learning.rs"))] {
            // Test modules may name these legitimately (e.g. `std::process::id`).
            let production=source.split("#[cfg(test)]").next().unwrap();
            assert!(production.len()>1000,"{name}");
            for needle in ["std::process","process::","Command","spawn","fork(","execv","libc","rustix","Stdio","nix::"] {
                assert!(!production.contains(needle),"{name} names {needle}");
            }
        }
    }

    /// ADR-009 private directory, runtime trust store and an opened model
    /// file; each `plan()` is a fresh authorized CPU reference plan.
    #[cfg(target_os = "linux")]
    struct PlanFixture {
        dir:std::path::PathBuf,
        store:crate::runtime_trust::RuntimeTrustStore,
        cancel:Arc<AtomicBool>,
        deadline:Instant,
    }
    #[cfg(target_os = "linux")]
    impl PlanFixture {
        fn new(tag:&str,model:&[u8])->Self {
            use std::os::unix::fs::{DirBuilderExt,PermissionsExt};
            // ADR-009 ancestor walk: not under the world-writable `/tmp`.
            let base=std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).filter(|d|d.is_dir())
                .unwrap_or_else(||std::env::current_exe().unwrap().parent().unwrap().to_owned());
            let dir=base.join(format!("autoference-selected-{tag}-{}",std::process::id()));
            std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
            for (name,bytes) in [("runtime",&b"fixture-runtime"[..]),("model",model)] {
                std::fs::write(dir.join(name),bytes).unwrap();
                std::fs::set_permissions(dir.join(name),std::fs::Permissions::from_mode(0o600)).unwrap();
            }
            let store=crate::runtime_trust::RuntimeTrustStore::open(Connection::open(dir.join("trust.sqlite")).unwrap()).unwrap();
            PlanFixture{dir,store,cancel:Arc::new(AtomicBool::new(false)),deadline:Instant::now()+Duration::from_secs(30)}
        }
        fn plan(&self)->CpuReferencePlan {
            use autoference_core::{local_model::AuthorizedLocalSelection,
                runtime::{trust::RuntimeClosure,CpuReferenceConfig,ObservedRuntime,RuntimePin}};
            use crate::runtime_trust::{Answer,TrustOffer};
            use std::fs::File;
            let closure=RuntimeClosure::inspect(File::open(&self.dir).unwrap(),&File::open(self.dir.join("runtime")).unwrap(),
                1024,self.deadline,&self.cancel).unwrap();
            let identity=closure.identity().to_owned();
            self.store.grant(Some(TrustOffer::new(&closure)),Answer{identity:&identity,confirmed:true}).unwrap();
            let runtime=ObservedRuntime::inspect(closure.trust(&self.store).unwrap(),
                RuntimePin::reviewed_reference().unwrap(),self.deadline,&self.cancel).unwrap();
            let model=AuthorizedLocalSelection::from_open_files(true,vec![File::open(self.dir.join("model")).unwrap()],1024).unwrap();
            runtime.plan_cpu(model,CpuReferenceConfig{threads:2,threads_batch:2,batch:256,ubatch:128,
                precision:KvPrecision::Q8_0, context: autoference_core::runtime::REFERENCE_CONTEXT, card: None },4).unwrap()
        }
    }
    #[cfg(target_os = "linux")]
    impl Drop for PlanFixture { fn drop(&mut self){ let _=std::fs::remove_dir_all(&self.dir); } }

    /// The public entry refuses without affirmative selection of a valid run
    /// before observing artifacts or opening the engine database.
    #[cfg(target_os = "linux")]
    #[test]
    fn entry_refuses_unselected_reuse_before_observation_or_open() {
        let fixture=PlanFixture::new("refuse",b"m");
        let db = fixture.dir.join("experiments.sqlite3");
        let run = |affirmative: bool, id: &str|
            analyze_selected_cpu(&db, affirmative, id, "{}", fixture.plan(), fixture.deadline, &fixture.cancel);
        for (affirmative, id) in [(false, "selected"), (true, ""), (true, "../selected"), (true, &"a".repeat(129))] {
            assert!(matches!(run(affirmative, id), Err(LookupError::NotAuthorized)));
        }
        // Control: with the same plan, an explicit selection reaches fresh
        // observation, so the refusals above came before it. Neither path
        // creates the database.
        // `plan()` is the caller's setup; only `plan.observe` inside the entry
        // re-reads the model, and it refuses this truncated fixture.
        assert!(matches!(run(true, "selected"), Err(LookupError::Runtime(autoference_core::runtime::RuntimeError::Model(
            autoference_core::local_model::ObservationError::Inspect(autoference_core::gguf::InspectError::Truncated))))));
        assert!(!db.exists());
    }

    /// The dense GGUF header of the core preflight fixture, as in
    /// `tests/cpu_reference_delegated.rs`: declares the reference context; no tensor data.
    #[cfg(target_os = "linux")]
    fn dense_gguf()->Vec<u8> {
        fn string(v:&mut Vec<u8>,s:&str){v.extend((s.len() as u64).to_le_bytes());v.extend(s.as_bytes());}
        let u32b=|v:&mut Vec<u8>,n:u32|v.extend(n.to_le_bytes());
        let mut v=b"GGUF".to_vec();
        u32b(&mut v,3);v.extend(1u64.to_le_bytes());v.extend(6u64.to_le_bytes());
        string(&mut v,"general.architecture");u32b(&mut v,8);string(&mut v,"llama");
        for (key,n) in [("llama.context_length",REFERENCE_CONTEXT),("llama.block_count",1),("llama.attention.head_count",4),
            ("llama.attention.head_count_kv",1),("llama.embedding_length",128)] {
            string(&mut v,key);u32b(&mut v,4);u32b(&mut v,n);
        }
        string(&mut v,"a");u32b(&mut v,1);v.extend(32u64.to_le_bytes());u32b(&mut v,2);v.extend(0u64.to_le_bytes());
        v.resize((v.len()+31)&!31,0);
        v.resize(v.len()+18,0);
        v
    }
    // Digests of the fixture runtime bytes and `dense_gguf()`; the identity was
    // computed independently with research_campaign.py's v2 formula over META.
    #[cfg(target_os = "linux")]
    const FIXTURE_BINARY:&str="8ca1dbdf9a94a5bec8cddda37f8dcce6ad179da7e25e899cc80226a44672f047";
    #[cfg(target_os = "linux")]
    const FIXTURE_MODEL:&str="094ac00671d3353732fac647518958725ad1650a611d1f67b8dc11d1157eb0aa";
    #[cfg(target_os = "linux")]
    const FIXTURE_IDENTITY:&str=r#"{"components":{"engine":"3f3412f03857bbb9d3fb12fbd8a92ebc310533d43b8c4409720aa9b7ac29935a","environment":"a2019f4351ba7fbf125bdbce45a9e44d47fe0b6a9b51ddc7a4cc9314cffee6f9","hardware":"002478fdf1b9f21fba883628a4ccbc04ef152fb0ffc8a081af3ae5c4c9749d74","model":"04a3f4e4a2300a3d3c634e6a7f74ba86be6d1908083a7f5b7cfa3c139f78a23c","workload":"e46147defa6856f9df2e359c717e1f921b69c9241b4621d2ca4d6b20a0b7684a"},"schema":"measurement-identity-v2","signature":"05de8c959f072b20352aa21b6a1d1c2d8ab16eca993f767d71b37f9baf4998e9"}"#;
    /// database.py's schema script, without its transaction wrapper.
    #[cfg(target_os = "linux")]
    const ENGINE_SCHEMA:&str="CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT);
        CREATE TABLE IF NOT EXISTS experiments(id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT);
        CREATE INDEX IF NOT EXISTS exp_signature ON experiments(signature,status,phase,config_key);
        CREATE TABLE IF NOT EXISTS research_checkpoints(run_id TEXT NOT NULL, sequence INTEGER NOT NULL, signature TEXT NOT NULL, created REAL NOT NULL, data TEXT NOT NULL, PRIMARY KEY(run_id,sequence));
        CREATE TABLE IF NOT EXISTS research_campaigns(id TEXT PRIMARY KEY, measurement_signature TEXT NOT NULL, created REAL NOT NULL, metadata TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS campaign_sessions(run_id TEXT PRIMARY KEY REFERENCES runs(id), campaign_id TEXT NOT NULL REFERENCES research_campaigns(id), source_kind TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS campaign_members ON campaign_sessions(campaign_id,run_id);
        CREATE INDEX IF NOT EXISTS exp_run_status ON experiments(run_id,status,id);
        PRAGMA user_version=1;";

    /// Explicit affirmative selection of a completed direct CPU run in an
    /// on-disk engine database, with fresh runtime and model observation,
    /// returns the same validated analysis and hypothesis on every lookup
    /// and leaves the database file unchanged.
    #[cfg(target_os = "linux")]
    #[test]
    fn explicit_selection_reaches_a_reproducible_compatible_run_end_to_end(){
        let fixture=PlanFixture::new("e2e",&dense_gguf());
        let observed=fixture.plan().observe(fixture.deadline,&fixture.cancel).unwrap();
        assert_eq!((observed.binary_sha256.as_str(),observed.model.identity.model_sha256.as_str()),
            (FIXTURE_BINARY,FIXTURE_MODEL));
        let meta=manifest("selected",&"d".repeat(64),"[]").replace(IDENTITY,FIXTURE_IDENTITY)
            .replace(&"a".repeat(64),FIXTURE_BINARY).replace(&"b".repeat(64),FIXTURE_MODEL);
        let path=fixture.dir.join("engine.sqlite3");
        let conn=Connection::open(&path).unwrap();
        assert_eq!(conn.query_row("PRAGMA journal_mode=WAL",[],|r|r.get::<_,String>(0)).unwrap(),"wal");
        conn.execute_batch(ENGINE_SCHEMA).unwrap();
        let current=learnable_run(&conn,&meta);
        let snapshot=|conn:&Connection|read_snapshot(conn,"selected",&current,&CpuArtifacts{model_sha256:FIXTURE_MODEL,
            binary_sha256:FIXTURE_BINARY,context_capacity:524288,kv_precision:"q8_0"},fixture.deadline,&fixture.cancel).unwrap();
        let reference=snapshot(&conn);
        drop(conn);
        let before=std::fs::read(&path).unwrap();
        let run=||analyze_selected_cpu(&path,true,"selected",&current,fixture.plan(),fixture.deadline,&fixture.cancel).unwrap();
        let first=run();
        assert_validated_and_repeatable(&first,&run());
        assert_validated_and_repeatable(&first,&reference);
        // A write would land in the WAL sidecar, not the main file.
        let mut wal=path.clone().into_os_string();
        wal.push("-wal");
        assert!(std::fs::metadata(&wal).map_or(true,|m|m.len()==0));
        assert_eq!(std::fs::read(&path).unwrap(),before);
    }
}
