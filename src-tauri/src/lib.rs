#![forbid(unsafe_code)]
use pos_db::{Database,SupervisorApproval};
use pos_core::{SaleRequest,SaleReceipt,money,decode};
use rust_decimal::Decimal;
use std::{sync::{Arc,Mutex},time::{Instant,Duration},fs::{self,File,OpenOptions}};
use tauri::{Manager,State};
use fs2::FileExt;
use serde::Deserialize;
struct App {db:Arc<Database>, auth:Mutex<Auth>, _lock:File}
#[derive(Default)]
struct Auth {user:Option<(String,Instant)>, next_login:Option<Instant>,next_pin:Option<Instant>,generation:u64}
type Api<T>=Result<T,String>;
fn internal<E:std::fmt::Display>(e:E)->String{eprintln!("POS operation: {e}");"Operación rechazada; revise los datos y permisos.".into()}
fn actor(a:&App)->Api<String>{let mut s=a.auth.lock().map_err(internal)?;if let Some((user,last))=&mut s.user{if last.elapsed()<Duration::from_secs(1800){*last=Instant::now();return Ok(user.clone())}}s.user=None;Err("Inicie sesión".into())}
async fn blocking<T:Send+'static>(f:impl FnOnce()->Api<T>+Send+'static)->Api<T>{tokio::task::spawn_blocking(f).await.map_err(internal)?}
#[tauri::command]
async fn bootstrap(state:State<'_,App>,username:String,password:String,store_name:String)->Api<()> {let d=state.db.clone();blocking(move||d.bootstrap(&username,&password,&store_name).map_err(internal)).await}
#[tauri::command]
async fn login(state:State<'_,App>,username:String,password:String)->Api<()> {
 if username.len()>128 || password.len()>1024{return Err("Credenciales inválidas".into())}
 // Reserve a login generation before password verification on a blocking thread.
 let d=state.db.clone();let auth=&state.auth;
 let generation={let mut s=auth.lock().map_err(internal)?;if s.next_login.is_some_and(|v|v>Instant::now()){return Err("Espere antes de reintentar".into())}s.next_login=Some(Instant::now()+Duration::from_secs(3));s.user=None;s.generation=s.generation.wrapping_add(1);s.generation};
 let user=blocking(move||d.authenticate(&username,&password).map_err(|_|"Credenciales inválidas".into())).await?;
 let mut s=state.auth.lock().map_err(internal)?;if s.generation!=generation{return Err("Inicio de sesión cancelado".into())}s.user=Some((user,Instant::now()));Ok(())
}
#[tauri::command]
fn logout(state:State<'_,App>)->Api<()>{let mut s=state.auth.lock().map_err(internal)?;s.user=None;s.generation=s.generation.wrapping_add(1);Ok(())}
#[tauri::command]
async fn open_cash(state:State<'_,App>,terminal:String,opening:String)->Api<String>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{let v=money(opening.parse::<Decimal>().map_err(internal)?).map_err(internal)?;d.open_cash(&u,&terminal,v).map_err(internal)}).await}
#[tauri::command]
async fn close_cash(state:State<'_,App>,session:String,declared:String)->Api<String>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{let v=money(declared.parse::<Decimal>().map_err(internal)?).map_err(internal)?;Ok(decode(d.close_cash(&u,&session,v).map_err(internal)?,6).to_string())}).await}
#[derive(Deserialize)]
struct Approval{user_id:String,pin:String,reason:String}
#[tauri::command]
async fn process_sale(state:State<'_,App>,request:SaleRequest,approval:Option<Approval>)->Api<SaleReceipt>{let u=actor(&state)?;if let Some(a)=&approval{if a.pin.len()>128 || a.reason.len()>1024{return Err("Autorización inválida".into())}let mut s=state.auth.lock().map_err(internal)?;if s.next_pin.is_some_and(|v|v>Instant::now()){return Err("Espere antes de reintentar".into())}s.next_pin=Some(Instant::now()+Duration::from_secs(3));}let d=state.db.clone();blocking(move||{let a=approval.as_ref().map(|a|SupervisorApproval{user_id:&a.user_id,pin:&a.pin,reason:&a.reason});d.process_sale(&u,&request,a).map_err(internal)}).await}
#[tauri::command]
async fn terminals(state:State<'_,App>)->Api<Vec<serde_json::Value>>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{let c=d.connection().map_err(internal)?;let mut q=c.prepare("SELECT t.id,t.name,t.store_id FROM terminals t JOIN user_stores s ON s.store_id=t.store_id JOIN users u ON u.id=s.user_id WHERE u.id=? AND u.active=1").map_err(internal)?;let rows=q.query_map([u],|r|Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"store_id":r.get::<_,String>(2)?}))).map_err(internal)?;rows.collect::<Result<Vec<_>,_>>().map_err(internal)}).await}
#[tauri::command]
async fn lookup_product(state:State<'_,App>,code:String)->Api<Option<serde_json::Value>>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{use rusqlite::OptionalExtension;let c=d.connection().map_err(internal)?;c.query_row("SELECT p.id,p.name,p.unit,p.price,p.tax_ppm FROM products p WHERE p.active=1 AND (p.sku=?1 OR EXISTS(SELECT 1 FROM product_barcodes b WHERE b.product_id=p.id AND b.code=?1)) AND EXISTS(SELECT 1 FROM users WHERE id=?2 AND active=1) ORDER BY p.id LIMIT 1",rusqlite::params![code,u],|r|Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"unit":r.get::<_,String>(2)?,"price":decode(r.get(3)?,6).to_string(),"tax_rate":decode(r.get(4)?,6).to_string()}))).optional().map_err(internal)}).await}
#[tauri::command]
async fn sync_status(state:State<'_,App>)->Api<Vec<(String,i64)>>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{let c=d.connection().map_err(internal)?;let mut q=c.prepare("SELECT o.status,count(*) FROM sync_outbox o JOIN invoices i ON i.id=o.invoice_id JOIN fiscal_series f ON f.id=i.series_id JOIN user_stores s ON s.store_id=f.store_id JOIN users u ON u.id=s.user_id WHERE u.id=? AND u.active=1 GROUP BY o.status").map_err(internal)?;let rows=q.query_map([u],|r|Ok((r.get(0)?,r.get(1)?))).map_err(internal)?;rows.collect::<Result<Vec<_>,_>>().map_err(internal)}).await}
#[tauri::command]
async fn serial_devices(state:State<'_,App>)->Api<Vec<String>>{let _=actor(&state)?;blocking(move||Ok(pos_hardware::transport::serial_ports().map_err(internal)?.into_iter().map(|p|p.port_name).collect())).await}
#[tauri::command]
async fn initialized(state:State<'_,App>)->Api<bool>{let d=state.db.clone();blocking(move||{let c=d.connection().map_err(internal)?;c.query_row("SELECT EXISTS(SELECT 1 FROM users)",[],|r|r.get(0)).map_err(internal)}).await}
#[tauri::command]
async fn context(state:State<'_,App>)->Api<serde_json::Value>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{use rusqlite::OptionalExtension;let c=d.connection().map_err(internal)?;let admin:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM user_roles r JOIN users u ON u.id=r.user_id WHERE r.user_id=? AND r.role_id='ADMIN' AND u.active=1)",[&u],|r|r.get(0)).map_err(internal)?;let session=c.query_row("SELECT id,terminal_id,store_id FROM cash_sessions WHERE cashier_id=? AND closed_at IS NULL",[&u],|r|Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"terminal_id":r.get::<_,String>(1)?,"store_id":r.get::<_,String>(2)?}))).optional().map_err(internal)?;Ok(serde_json::json!({"user_id":u,"admin":admin,"session":session}))}).await}
#[tauri::command]
async fn catalog(state:State<'_,App>,store:String,query:String)->Api<Vec<serde_json::Value>>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{let c=d.connection().map_err(internal)?;let mut q=c.prepare("SELECT p.id,p.sku,p.name,p.unit,p.price,p.tax_ppm,COALESCE(s.quantity,0) FROM products p LEFT JOIN inventory_stock s ON s.product_id=p.id AND s.store_id=?1 WHERE p.active=1 AND EXISTS(SELECT 1 FROM user_stores us JOIN users u ON u.id=us.user_id WHERE us.store_id=?1 AND u.id=?2 AND u.active=1) AND (instr(lower(p.name),lower(?3))>0 OR instr(lower(p.sku),lower(?3))>0 OR EXISTS(SELECT 1 FROM product_barcodes b WHERE b.product_id=p.id AND b.code=?3)) ORDER BY p.name LIMIT 100").map_err(internal)?;let rows=q.query_map(rusqlite::params![store,u,query],|r|Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"sku":r.get::<_,String>(1)?,"name":r.get::<_,String>(2)?,"unit":r.get::<_,String>(3)?,"price":decode(r.get(4)?,6).to_string(),"tax_rate":decode(r.get(5)?,6).to_string(),"stock":decode(r.get(6)?,3).to_string()}))).map_err(internal)?;rows.collect::<Result<Vec<_>,_>>().map_err(internal)}).await}
#[tauri::command]
async fn series(state:State<'_,App>,terminal:String)->Api<Vec<serde_json::Value>>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{let c=d.connection().map_err(internal)?;let mut q=c.prepare("SELECT f.id,f.prefix,CAST(f.next_number AS TEXT) FROM fiscal_series f JOIN user_stores s ON s.store_id=f.store_id JOIN users u ON u.id=s.user_id WHERE u.id=? AND u.active=1 AND f.terminal_id=? AND f.document_type='SALE' AND f.next_number<=f.last_number AND (f.valid_until IS NULL OR f.valid_until>=date('now','-5 hours'))").map_err(internal)?;let rows=q.query_map(rusqlite::params![u,terminal],|r|Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"prefix":r.get::<_,String>(1)?,"next":r.get::<_,String>(2)?}))).map_err(internal)?;rows.collect::<Result<Vec<_>,_>>().map_err(internal)}).await}
#[tauri::command]
async fn kardex(state:State<'_,App>,store:String,product:String)->Api<Vec<serde_json::Value>>{let u=actor(&state)?;let d=state.db.clone();blocking(move||{let c=d.connection().map_err(internal)?;let mut q=c.prepare("SELECT k.created_at,k.movement_type,k.quantity,k.new_balance,k.unit_cost,b.lot_code FROM kardex_movements k JOIN inventory_batches b ON b.id=k.batch_id WHERE k.store_id=? AND k.product_id=? AND EXISTS(SELECT 1 FROM user_stores s JOIN users u ON u.id=s.user_id WHERE s.store_id=k.store_id AND u.id=? AND u.active=1) ORDER BY k.sequence DESC LIMIT 200").map_err(internal)?;let rows=q.query_map(rusqlite::params![store,product,u],|r|Ok(serde_json::json!({"date":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,"quantity":decode(r.get(2)?,3).to_string(),"balance":decode(r.get(3)?,3).to_string(),"cost":decode(r.get(4)?,6).to_string(),"lot":r.get::<_,String>(5)?}))).map_err(internal)?;rows.collect::<Result<Vec<_>,_>>().map_err(internal)}).await}
#[tauri::command]
async fn demo_setup(state:State<'_,App>,terminal:String)->Api<()> {let u=actor(&state)?;let d=state.db.clone();blocking(move||d.demo_setup(&u,&terminal).map_err(internal)).await}
#[tauri::command]
async fn create_product(state:State<'_,App>,store:String,sku:String,name:String,unit:String,price:String,tax:String)->Api<()> {let u=actor(&state)?;let d=state.db.clone();blocking(move||d.create_product(&u,&store,&sku,&name,&unit,money(price.parse::<Decimal>().map_err(internal)?).map_err(internal)?,money(tax.parse::<Decimal>().map_err(internal)?).map_err(internal)?).map_err(internal)).await}
#[tauri::command]
async fn receive_stock(state:State<'_,App>,store:String,product:String,lot:String,qty:String,cost:String,expiry:Option<String>)->Api<()> {let u=actor(&state)?;let d=state.db.clone();blocking(move||d.receive_stock(&u,&store,&product,&lot,pos_core::quantity(qty.parse::<Decimal>().map_err(internal)?).map_err(internal)?,money(cost.parse::<Decimal>().map_err(internal)?).map_err(internal)?,expiry.as_deref()).map_err(internal)).await}

pub fn run(){tauri::Builder::default().setup(|app|{
 let p=directories::ProjectDirs::from("com","Local","SupermarketPOS").ok_or_else(||anyhow::anyhow!("data directory unavailable"))?;let root=p.data_local_dir();fs::create_dir_all(root)?;
 let lock=OpenOptions::new().read(true).write(true).create(true).open(root.join("instance.lock"))?;lock.try_lock_exclusive()?;
 let db=Arc::new(Database::open(root.join("pos.sqlite3"))?);
 app.manage(App{db:db.clone(),auth:Mutex::new(Auth::default()),_lock:lock});
 let backups=root.join("backups");let d=db.clone();tauri::async_runtime::spawn(async move{if let Err(e)=pos_sync::run_backups(d,backups).await{eprintln!("backup worker stopped: {e}")}});
 if let Ok(url)=std::env::var("POS_SYNC_URL"){tauri::async_runtime::spawn(async move{if let Err(e)=pos_sync::run_outbox(db,url).await{eprintln!("sync worker stopped: {e}")}});}
 Ok(())
 }).invoke_handler(tauri::generate_handler![bootstrap,login,logout,open_cash,close_cash,process_sale,terminals,lookup_product,sync_status,serial_devices,initialized,context,catalog,series,kardex,demo_setup,create_product,receive_stock]).run(tauri::generate_context!()).expect("POS startup failed");}
