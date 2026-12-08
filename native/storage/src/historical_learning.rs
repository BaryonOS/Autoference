//! Read-only native analysis of the actual engine-owned local SQLite database.
use autoference_core::historical_learning::{self,Execution,Report,StoredRow,MAX_FIELD,MAX_ROWS,MAX_BYTES};
use rusqlite::{Connection,OpenFlags,OptionalExtension};
use std::path::Path;
use std::time::{Duration,Instant};

/// Caller obtains explicit consent to analyze the latest completed session.
/// Never create, migrate, recover, write, transmit or silently select older runs.
pub fn analyze_latest_completed(path:&Path,scope:Execution)->Report {
    match path.metadata(){
        Ok(m)if m.is_file()=>(),
        Err(e)if e.kind()==std::io::ErrorKind::NotFound=>return Report::unavailable("missing"),
        _=>return Report::unavailable("unavailable"),
    }
    let deadline=Instant::now()+Duration::from_secs(5);
    let result=(||{
        let mut conn=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        conn.busy_timeout(Duration::from_millis(250))?;
        conn.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
        conn.progress_handler(1000,Some(move||Instant::now()>=deadline))?;
        let tx=conn.unchecked_transaction()?;
        let report=analyze_snapshot(&tx,scope,deadline)?;
        tx.commit()?;
        Ok::<Report,rusqlite::Error>(report)
    })();
    result.unwrap_or_else(|_|Report::unavailable(if Instant::now()>=deadline{"learning_deadline"}else{"unavailable"}))
}
fn analyze_snapshot(conn:&Connection,scope:Execution,deadline:Instant)->rusqlite::Result<Report>{
    let version:i64=conn.query_row("PRAGMA user_version",[],|r|r.get(0))?;
    if version!=1{return Ok(Report::unavailable("unsupported_schema"));}
    let session:Option<(Option<String>,Option<String>,Option<String>)>=conn.query_row(
        "SELECT CASE WHEN length(CAST(id AS BLOB))<=128 THEN id END,
         CASE WHEN length(CAST(signature AS BLOB))<=64 THEN signature END,
         CASE WHEN length(CAST(metadata AS BLOB))<=?1 THEN metadata END
         FROM runs WHERE status='completed' ORDER BY ended DESC,id DESC LIMIT 1",
        [MAX_FIELD as i64],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
    let Some(session)=session else{return Ok(Report::unavailable("learning_no_session"));};
    let (Some(id),Some(signature),Some(metadata))=session else{return Ok(Report::unavailable("learning_limit"));};
    let mut statement=conn.prepare(
        "SELECT CASE WHEN length(CAST(signature AS BLOB))<=64 THEN signature END,
         CASE WHEN length(CAST(phase AS BLOB))<=128 THEN phase END,
         CASE WHEN length(CAST(category AS BLOB))<=128 THEN category END,
         CASE WHEN length(CAST(status AS BLOB))<=128 THEN status END,
         CASE WHEN length(CAST(config_key AS BLOB))<=?2 THEN config_key END,
         CASE WHEN length(CAST(config AS BLOB))<=?2 THEN config END,
         CASE WHEN length(CAST(data AS BLOB))<=?2 THEN data END
         FROM experiments WHERE run_id=?1 ORDER BY id LIMIT ?3")?;
    let mut cursor=statement.query(rusqlite::params![id,MAX_FIELD as i64,(MAX_ROWS+1)as i64])?;
    let mut rows=Vec::new();let mut bytes=metadata.len();
    while let Some(r)=cursor.next()?{
        if Instant::now()>=deadline{return Ok(Report::unavailable("learning_deadline"));}
        if rows.len()>=MAX_ROWS{return Ok(Report::unavailable("learning_limit"));}
        let mut values=Vec::new();
        for i in 0..7{
            let Some(s)=r.get::<_,Option<String>>(i)? else{return Ok(Report::unavailable("learning_limit"));};
            bytes=match bytes.checked_add(s.len()){Some(n)if n<=MAX_BYTES=>n,_=>return Ok(Report::unavailable("learning_limit"))};
            values.push(s);
        }
        let mut i=values.into_iter();
        rows.push(StoredRow{signature:i.next().unwrap(),phase:i.next().unwrap(),category:i.next().unwrap(),
            status:i.next().unwrap(),key:i.next().unwrap(),config:i.next().unwrap(),data:i.next().unwrap()});
    }
    Ok(historical_learning::analyze(&id,&signature,&metadata,&rows,scope,deadline))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn no_session_and_synthetic_history_do_not_train_or_modify_database(){
        let conn=Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA user_version=1;
            CREATE TABLE runs(id TEXT,signature TEXT,status TEXT,ended REAL,metadata TEXT);
            CREATE TABLE experiments(id INTEGER,run_id TEXT,signature TEXT,phase TEXT,category TEXT,status TEXT,config_key TEXT,config TEXT,data TEXT);").unwrap();
        let deadline=Instant::now()+Duration::from_secs(2);
        assert_eq!(analyze_snapshot(&conn,Execution::Cpu,deadline).unwrap().state,"learning_no_session");
        conn.execute("INSERT INTO runs VALUES('fixture','bad','completed',1,?1)",[r#"{"synthetic":true}"#]).unwrap();
        let r=analyze_snapshot(&conn,Execution::Cpu,deadline).unwrap();
        assert_eq!(r.state,"learning_incompatible");assert!(r.evaluation.is_none());
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM runs",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    }
}

/// Explicit compatible local CPU reuse, separate from historical-only analysis.
pub mod selected;
