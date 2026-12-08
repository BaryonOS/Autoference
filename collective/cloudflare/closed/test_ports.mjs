// Explicit local-only adapters for integration tests, not cloud emulators.
import {DatabaseSync} from "node:sqlite";
import {readFileSync,writeFileSync,mkdirSync,existsSync,unlinkSync,statSync,renameSync} from "node:fs";
import {join} from "node:path";
import {execFileSync} from "node:child_process";
import {randomUUID,generateKeyPairSync,sign,verify} from "node:crypto";
import {need,LIMITS,sha} from "./contracts.mjs";

export class LocalD1 {
  constructor(path){
    this.db=new DatabaseSync(path);
    this.db.exec("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA busy_timeout=5000;");
    this.db.exec(readFileSync(new URL("./schema.sql",import.meta.url),"utf8"));
  }
  prepare(sql){
    const db=this.db;
    return {bind(...args){
      const rows=()=>db.prepare(sql).all(...args);
      return {first:async()=>rows()[0]||null,all:async()=>({results:rows()}),
        run:async()=>({results:rows()}),_sync:()=>({results:rows()})};
    }};
  }
  async batch(statements){
    this.db.exec("BEGIN IMMEDIATE");
    try{const r=statements.map(s=>s._sync());this.db.exec("COMMIT");return r;}
    catch(e){this.db.exec("ROLLBACK");throw e;}
  }
  close(){this.db.close();}
}
export class FileArchive {
  constructor(path){this.path=path;this.failNext=false;mkdirSync(path,{recursive:true});}
  file(key){need(/^(models|manifests)\/[a-f0-9]{64}$/.test(key),"invalid_archive_key");return join(this.path,key.replace("/","-"));}
  async get(key){const path=this.file(key);if(!existsSync(path))return null;const size=statSync(path).size;return {size,text:async()=>readFileSync(path,"utf8")};}
  async put(key,value,options){if(this.failNext){this.failNext=false;throw Error("simulated archive outage");}
    need(options.onlyIf?.etagDoesNotMatch==="*","conditional_put_required");
    try{writeFileSync(this.file(key),value,{flag:"wx",mode:0o600});return {};}catch(e){if(e.code==="EEXIST")return null;throw e;}}
}
export class TestQueue {
  constructor(){this.messages=[];this.failNext=false;this.sends=0;}
  async send(body){if(this.failNext){this.failNext=false;throw Error("simulated queue outage");}this.sends++;this.messages.push({body,attempts:1});}
  async deliver(consumer){
    const records=this.messages.splice(0,32);const queue=this;
    await consumer({messages:records.map(r=>({...r,ack(){},retry(){queue.messages.push({...r,attempts:r.attempts+1});}}))});
    return records.length;
  }
}
export class LocalExecutor {
  constructor(path){this.path=path;this.calls=0;this.failNext=false;}
  execute(role,body,dataset,candidate){
    const name=join(this.path,randomUUID()),args=["-m","collective.learning.closed_executor",role,name+".json",dataset];
    writeFileSync(name+".json",body,{flag:"wx",mode:0o600});
    try{
      if(candidate!==undefined){writeFileSync(name+".model.json",candidate,{flag:"wx",mode:0o600});args.push("--model",name+".model.json");}
      return execFileSync("python3",args,{encoding:"utf8",timeout:15000,maxBuffer:LIMITS.snapshotBytes,
        stdio:["ignore","pipe","pipe"]}).trim();
    }finally{for(const path of [name+".json",name+".model.json"])if(existsSync(path))unlinkSync(path);}
  }
  async train(body,dataset){this.calls++;if(this.failNext){this.failNext=false;throw Error("simulated training outage");}
    need(await sha(body)===dataset,"executor_snapshot_mismatch");return this.execute("train",body,dataset);}
}
export class LocalEvaluator {
  constructor(executor){this.executor=executor;this.calls=0;}
  async evaluate(body,dataset,candidate){this.calls++;return JSON.parse(this.executor.execute("evaluate",body,dataset,candidate));}
}
export class FixtureSigner {
  constructor(pair=generateKeyPairSync("ed25519")){this.pair=pair;}
  async sign(message){return sign(null,Buffer.from(message),this.pair.privateKey).toString("base64url");}
  async verify(message,signature){return typeof signature==="string"&&signature.length<128&&verify(null,Buffer.from(message),this.pair.publicKey,Buffer.from(signature,"base64url"));}
}

export class LocalClientStore {
  constructor(path){this.path=path;}
  load(){return existsSync(this.path)?JSON.parse(readFileSync(this.path,"utf8")):null;}
  save(value){
    const temp=this.path+"."+randomUUID()+".tmp";
    try{writeFileSync(temp,JSON.stringify(value),{flag:"wx",mode:0o600});renameSync(temp,this.path);}
    finally{if(existsSync(temp))unlinkSync(temp);}
  }
}
