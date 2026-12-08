//! Explicit, bounded native reuse of a single completed CPU source run.
//! No fallback to latest, database mutation, launch, admission or IPC surface.
use autoference_core::historical_learning::{
    compatible::{self, CompatibleRun, CpuArtifacts, Refusal, Source},
    StoredRow, MAX_BYTES, MAX_FIELD, MAX_ROWS,
};
use autoference_core::runtime::{CpuReferencePlan, KvPrecision, RuntimeError, RuntimeObservation, REFERENCE_CONTEXT};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::path::Path;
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
    match path.metadata() {
        Ok(meta) if meta.is_file()=>(),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Err(LookupError::Missing),
        _=>return Err(LookupError::InvalidSnapshot),
    }
    let sql_error=|_:rusqlite::Error| {
        check(lookup_deadline,cancel).err().unwrap_or(LookupError::InvalidSnapshot)
    };
    let mut conn=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(sql_error)?;
    conn.busy_timeout(Duration::from_millis(250)).map_err(sql_error)?;
    conn.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;").map_err(sql_error)?;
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
        context_capacity:u64::from(REFERENCE_CONTEXT),
        kv_precision:match observation.config.precision {KvPrecision::Q8_0=>"q8_0",KvPrecision::F16=>"f16"},
    }
}

fn read_snapshot(
    conn:&Connection,run_id:&str,current_metadata:&str,artifacts:&CpuArtifacts<'_>,
    deadline:Instant,cancel:&AtomicBool,
)->Result<CompatibleRun,LookupError> {
    let sql_error=|_:rusqlite::Error|check(deadline,cancel).err().unwrap_or(LookupError::InvalidSnapshot);
    check(deadline,cancel)?;
    let version:i64=conn.query_row("PRAGMA user_version",[],|r|r.get(0)).map_err(sql_error)?;
    if version!=1 {return Err(LookupError::UnsupportedSchema);}
    let tables:i64=conn.query_row(
        "SELECT COUNT(*) FROM sqlite_schema WHERE type='table' AND name IN ('runs','experiments')",[],|r|r.get(0))
        .map_err(sql_error)?;
    if tables!=2 {return Err(LookupError::InvalidSnapshot);}
    let count:i64=conn.query_row("SELECT COUNT(*) FROM runs WHERE id=?1",[run_id],|r|r.get(0)).map_err(sql_error)?;
    if count==0 {return Err(LookupError::Missing);}
    if count!=1 {return Err(LookupError::InvalidSnapshot);}
    let source:Option<(Option<String>,Option<String>,Option<String>)>=conn.query_row(
        "SELECT CASE WHEN length(CAST(status AS BLOB))<=128 THEN status END,
         CASE WHEN length(CAST(signature AS BLOB))<=64 THEN signature END,
         CASE WHEN length(CAST(metadata AS BLOB))<=?2 THEN metadata END
         FROM runs WHERE id=?1",
        rusqlite::params![run_id,MAX_FIELD as i64],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))
        .optional().map_err(sql_error)?;
    let Some((Some(status),Some(signature),Some(metadata)))=source else{return Err(LookupError::InvalidSnapshot);};
    if status!="completed" {return Err(LookupError::InvalidSnapshot);}
    let mut bytes=current_metadata.len().checked_add(metadata.len()).ok_or(LookupError::Limit)?;
    let mut stmt=conn.prepare(
        "SELECT id, CASE WHEN length(CAST(signature AS BLOB))<=64 THEN signature END,
         CASE WHEN length(CAST(phase AS BLOB))<=128 THEN phase END,
         CASE WHEN length(CAST(category AS BLOB))<=128 THEN category END,
         CASE WHEN length(CAST(status AS BLOB))<=128 THEN status END,
         CASE WHEN length(CAST(config_key AS BLOB))<=?2 THEN config_key END,
         CASE WHEN length(CAST(config AS BLOB))<=?2 THEN config END,
         CASE WHEN length(CAST(data AS BLOB))<=?2 THEN data END
         FROM experiments WHERE run_id=?1 ORDER BY id LIMIT ?3").map_err(sql_error)?;
    let mut cursor=stmt.query(rusqlite::params![run_id,MAX_FIELD as i64,(MAX_ROWS+1) as i64]).map_err(sql_error)?;
    let(mut ids,mut rows)=(Vec::new(),Vec::new());
    while let Some(row)=cursor.next().map_err(sql_error)? {
        check(deadline,cancel)?;
        if rows.len()>=MAX_ROWS{return Err(LookupError::Limit);}
        let id:i64=row.get(0).map_err(sql_error)?;
        ids.push(u64::try_from(id).map_err(|_|LookupError::InvalidSnapshot)?);
        let mut values=Vec::with_capacity(7);
        for i in 1..8 {
            let Some(s)=row.get::<_,Option<String>>(i).map_err(sql_error)? else {
                return Err(LookupError::InvalidSnapshot);
            };
            bytes=bytes.checked_add(s.len()).filter(|n|*n<=MAX_BYTES).ok_or(LookupError::Limit)?;
            values.push(s);
        }
        let mut v=values.into_iter();
        rows.push(StoredRow{signature:v.next().unwrap(),phase:v.next().unwrap(),category:v.next().unwrap(),
            status:v.next().unwrap(),key:v.next().unwrap(),config:v.next().unwrap(),data:v.next().unwrap()});
    }
    let report=compatible::analyze_direct_cpu_run(Some(run_id),current_metadata,artifacts,
        Source{run_id,status:&status,signature:&signature,metadata:&metadata},&ids,&rows,deadline)
        .map_err(LookupError::Evidence)?;
    check(deadline,cancel)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
