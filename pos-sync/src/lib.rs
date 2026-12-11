#![forbid(unsafe_code)]
use anyhow::{Result, Context, bail};
use pos_db::Database;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use std::{sync::Arc, time::Duration, path::{Path,PathBuf}, fs::{self,File,OpenOptions}, io::{Read,Write}};
use sha2::{Sha256,Digest};
use uuid::Uuid;

#[derive(Debug)]
struct Job { id:String, key:String, payload:Vec<u8>, token:String, attempts:i64 }
fn claim(db:&Database)->Result<Option<Job>> {
 let mut c=db.connection()?;let t=c.transaction_with_behavior(TransactionBehavior::Immediate)?;
 // Expired leases may mean the server received the document: reuse the same key.
 t.execute("UPDATE sync_outbox SET status='RETRY',lease_token=NULL,lease_until=NULL,next_attempt_at=CURRENT_TIMESTAMP WHERE status='IN_FLIGHT' AND lease_until<=CURRENT_TIMESTAMP",[])?;
 let job=t.query_row("SELECT id,idempotency_key,payload,attempts FROM sync_outbox WHERE status IN ('PENDING','RETRY') AND NOT EXISTS(SELECT 1 FROM invoices i JOIN fiscal_series f ON f.id=i.series_id WHERE i.id=sync_outbox.invoice_id AND f.prefix='DEMO') AND next_attempt_at<=CURRENT_TIMESTAMP ORDER BY next_attempt_at,id LIMIT 1",[],|r|Ok(Job{id:r.get(0)?,key:r.get(1)?,payload:r.get(2)?,attempts:r.get::<_,i64>(3)?.saturating_add(1),token:Uuid::now_v7().to_string()})).optional()?;
 if let Some(j)=&job {t.execute("UPDATE sync_outbox SET status='IN_FLIGHT',attempts=?,lease_token=?,lease_until=datetime('now','+120 seconds') WHERE id=?",params![j.attempts,j.token,j.id])?;}
 t.commit()?;Ok(job)
}
#[derive(serde::Deserialize)]
struct Ack { remote_id:String, idempotency_key:String }
enum Outcome { Sent(String), Retry, Dead }
async fn transmit(client:&reqwest::Client,url:&str,j:&Job)->Outcome {
 let response=match client.post(url).header("Idempotency-Key",&j.key).header("Content-Type","application/json").body(j.payload.clone()).send().await{Ok(r)=>r,Err(_)=>return Outcome::Retry};
 let status=response.status();
 if status.is_success(){
  // Require an explicit acknowledgement for this exact document.
  if let Ok(ack)=response.json::<Ack>().await {if ack.idempotency_key==j.key && !ack.remote_id.trim().is_empty(){return Outcome::Sent(ack.remote_id);}}
  return Outcome::Retry;
 }
 if status.is_server_error() || matches!(status.as_u16(),408|409|425|429){Outcome::Retry}else{Outcome::Dead}
}
fn finish(db:&Database,j:&Job,outcome:Outcome)->Result<()> {
 let c=db.connection()?;
 let (status,remote,error)=match outcome {Outcome::Sent(id)=>("SENT",Some(id),None),Outcome::Retry if j.attempts<20=>("RETRY",None,Some("transmission unconfirmed")),Outcome::Retry=>("DEAD",None,Some("retry limit; reconcile remotely")),Outcome::Dead=>("DEAD",None,Some("remote rejected request"))};
 let delay= (5_i64 * (1_i64 << j.attempts.clamp(0,10))).min(3600);
 let n=c.execute("UPDATE sync_outbox SET status=?,remote_id=?,last_error=?,lease_token=NULL,lease_until=NULL,next_attempt_at=datetime('now',?) WHERE id=? AND status='IN_FLIGHT' AND lease_token=?",params![status,remote,error,format!("+{delay} seconds"),j.id,j.token])?;
 if n!=1 {bail!("outbox lease lost")};Ok(())
}
pub async fn run_outbox(db:Arc<Database>,url:String)->Result<()> {
 let parsed=reqwest::Url::parse(&url)?;if parsed.scheme()!="https" || parsed.host_str().is_none() || !parsed.username().is_empty() || parsed.password().is_some(){bail!("HTTPS endpoint required")};
 let client=reqwest::Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::none()).build()?;
 loop {let d=db.clone();match tokio::task::spawn_blocking(move||claim(&d)).await? {
  Ok(Some(j))=>{let outcome=transmit(&client,&url,&j).await;let d=db.clone();if let Err(e)=tokio::task::spawn_blocking(move||finish(&d,&j,outcome)).await?{eprintln!("outbox persistence: {e}");}},
  Ok(None)=>tokio::time::sleep(Duration::from_secs(3)).await,
  Err(e)=>{eprintln!("outbox claim: {e}");tokio::time::sleep(Duration::from_secs(5)).await;}
 }}
}
fn hash(path:&Path)->Result<String>{let mut f=File::open(path)?;let mut h=Sha256::new();let mut b=[0u8;65536];loop{let n=f.read(&mut b)?;if n==0{break}h.update(&b[..n]);}Ok(format!("{:x}",h.finalize()))}
fn verify_sqlite(path:&Path)->Result<()> {let c=rusqlite::Connection::open_with_flags(path,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;let check:String=c.query_row("PRAGMA integrity_check",[],|r|r.get(0))?;if check!="ok"{bail!("SQLite integrity check failed")};let fk:i64=c.query_row("SELECT count(*) FROM pragma_foreign_key_check",[],|r|r.get(0))?;if fk!=0{bail!("foreign key check failed")};Ok(())}
fn backup_one(db:&Database,dir:&Path)->Result<bool>{
 let c=db.connection()?;
 let job:Option<String>=c.query_row("SELECT id FROM backup_jobs WHERE status IN ('PENDING','RUNNING') ORDER BY created_at,id LIMIT 1",[],|r|r.get(0)).optional()?;
 let Some(job)=job else{return Ok(false)};
 c.execute("UPDATE backup_jobs SET status='RUNNING' WHERE id=?",[&job])?;
 let stem=Uuid::now_v7().to_string();let raw=dir.join(format!("{stem}.sqlite.tmp"));let tmp=dir.join(format!("{stem}.zst.tmp"));let final_path=dir.join(format!("{stem}.sqlite.zst"));
 let result=(||->Result<String>{
  c.execute("VACUUM INTO ?",[raw.to_str().context("non UTF-8 backup path")?])?;verify_sqlite(&raw)?;
  let mut input=File::open(&raw)?;let output=OpenOptions::new().write(true).create_new(true).open(&tmp)?;let mut encoder=zstd::stream::write::Encoder::new(output,6)?;std::io::copy(&mut input,&mut encoder)?;encoder.finish()?.sync_all()?;
  let digest=hash(&tmp)?;fs::rename(&tmp,&final_path)?;Ok(digest)
 })();let _=fs::remove_file(&raw);let _=fs::remove_file(&tmp);
 match result{Ok(digest)=>{c.execute("UPDATE backup_jobs SET status='DONE',path=?,sha256=?,last_error=NULL WHERE id=?",params![final_path.to_str().context("path")?,digest,job])?;},Err(e)=>{c.execute("UPDATE backup_jobs SET status='FAILED',last_error='backup failed' WHERE id=?",[&job])?;return Err(e)}};Ok(true)
}
/// Exactly one backup worker per local database; application enforces a process lock.
pub async fn run_backups(db:Arc<Database>,dir:PathBuf)->Result<()> {fs::create_dir_all(&dir)?;loop{let d=db.clone();let p=dir.clone();match tokio::task::spawn_blocking(move||backup_one(&d,&p)).await?{Ok(true)=>{},Ok(false)=>tokio::time::sleep(Duration::from_secs(3)).await,Err(e)=>{eprintln!("backup: {e}");tokio::time::sleep(Duration::from_secs(5)).await;}}}}
/// Offline restore into a NEW file only; never overwrite a running database.
pub fn restore_to_new_file(archive:&Path,expected_sha:&str,target:&Path)->Result<()> {
 if hash(archive)?!=expected_sha.to_ascii_lowercase(){bail!("checksum mismatch")};
 let mut output=OpenOptions::new().write(true).create_new(true).open(target)?;
 let result=(||->Result<()>{let mut decoder=zstd::stream::read::Decoder::new(File::open(archive)?)?;std::io::copy(&mut decoder,&mut output)?;output.flush()?;output.sync_all()?;Ok(())})();drop(output);
 let result=result.and_then(|_|verify_sqlite(target));if result.is_err(){let _=fs::remove_file(target);}result
}
