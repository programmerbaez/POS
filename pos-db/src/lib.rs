#![forbid(unsafe_code)]
use pos_core::*;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use r2d2_sqlite::SqliteConnectionManager;
use r2d2::Pool;
use thiserror::Error;
use uuid::Uuid;
use std::path::Path;
use argon2::{Argon2, PasswordHash, PasswordVerifier};
pub const INITIAL_SCHEMA:&str=include_str!("../migrations/001_initial_schema.sql");
const SECOND_SCHEMA:&str=include_str!("../migrations/002_sale_requests.sql");
#[derive(Debug,Error)]
pub enum DbError {
 #[error(transparent)] Sql(#[from] rusqlite::Error),
 #[error(transparent)] Pool(#[from] r2d2::Error),
 #[error(transparent)] Domain(#[from] DomainError),
 #[error(transparent)] Json(#[from] serde_json::Error),
 #[error("Access denied")] Denied,
 #[error("Invalid sale: {0}")] Invalid(&'static str),
 #[error("Insufficient sellable stock for {0}")] Stock(String),
 #[error("Request identifier already used with different data")] Conflict,
}
fn id()->String{Uuid::now_v7().to_string()}
fn add(a:i64,b:i64)->Result<i64,DbError>{Ok(a.checked_add(b).ok_or(DomainError::Overflow)?)}
pub struct Database{pool:Pool<SqliteConnectionManager>}
/// Actor must come from trusted authenticated application state, never IPC input.
pub struct SupervisorApproval<'a>{pub user_id:&'a str,pub pin:&'a str,pub reason:&'a str}
impl Database {
 pub fn open(path:impl AsRef<Path>)->Result<Self,DbError>{
  let manager=SqliteConnectionManager::file(path).with_init(|c|{c.execute_batch(include_str!("../migrations/connection_pragmas.sql"))?;Ok(())});
  let pool=Pool::builder().max_size(4).build(manager)?;
  {let c=pool.get()?; let version:i64=c.query_row("PRAGMA user_version",[],|r|r.get(0))?;
   if version>2{return Err(DbError::Invalid("future schema"));} if version==0{c.execute_batch(INITIAL_SCHEMA)?;} if version<2{c.execute_batch(SECOND_SCHEMA)?;}}
  Ok(Self{pool})
 }
 pub fn process_sale(&self,actor:&str,req:&SaleRequest,approval:Option<SupervisorApproval<'_>>)->Result<SaleReceipt,DbError>{
  if req.items.is_empty() || req.items.len()>1000 || req.payments.len()>32 || Uuid::parse_str(&req.request_id).is_err(){return Err(DbError::Invalid("request"));}
  let json=serde_json::to_string(req)?;
  let mut c=self.pool.get()?; let tx=c.transaction_with_behavior(TransactionBehavior::Immediate)?;
  let existing=tx.query_row("SELECT r.request_json,s.user_id,s.id,i.id,i.number,s.total,COALESCE((SELECT sum(change_amount) FROM payments WHERE sale_id=s.id),0) FROM sale_requests r JOIN sales s ON s.id=r.sale_id JOIN invoices i ON i.sale_id=s.id WHERE r.request_id=? AND s.status='COMMITTED'",[&req.request_id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,SaleReceipt{sale_id:r.get(2)?,invoice_id:r.get(3)?,number:r.get(4)?,total:decode(r.get(5)?,6),change:decode(r.get(6)?,6)}))).optional()?;
  if let Some((old,user,receipt))=existing {if user!=actor{return Err(DbError::Denied);} if old!=json{return Err(DbError::Conflict);} return Ok(receipt);}
  let (store,terminal,currency,zone):(String,String,String,String)=tx.query_row("SELECT c.store_id,c.terminal_id,s.currency,s.timezone FROM cash_sessions c JOIN stores s ON s.id=c.store_id WHERE c.id=? AND c.cashier_id=? AND c.closed_at IS NULL",params![req.session_id,actor],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?.ok_or(DbError::Denied)?;
  if !allowed(&tx,actor,&store,"SALE")? {return Err(DbError::Denied);}
  // Until timezone-aware calendar support is installed, reject unsupported store zones rather than misclassify expiry.
  let date_modifier=match zone.as_str(){"America/Bogota"=>"-5 hours","UTC"=>"+0 hours",_=>return Err(DbError::Invalid("unsupported store timezone"))};
  let today:String=tx.query_row("SELECT date('now',?)",[date_modifier],|r|r.get(0))?;
  let mut lines=Vec::new(); let (mut subtotal,mut discount,mut tax,mut total)=(0,0,0,0);
  for item in &req.items {
   let (name,unit,price,rate):(String,String,i64,i64)=tx.query_row("SELECT name,unit,price,tax_ppm FROM products WHERE id=? AND active=1",[&item.product_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?.ok_or(DbError::Invalid("product"))?;
   let q=quantity(item.quantity)?; if unit=="UNIT" && q%1000!=0{return Err(DbError::Invalid("fractional unit"));}
   let t=line_totals(q,price,money(item.discount)?,rate)?;
   subtotal=add(subtotal,t.subtotal)?;discount=add(discount,t.discount)?;tax=add(tax,t.tax)?;total=add(total,t.total)?;
   lines.push((item,name,q,price,rate,t));
  }
  let supervisor=if discount>0 {let a=approval.ok_or(DbError::Denied)?; if a.reason.trim().is_empty() || !allowed(&tx,a.user_id,&store,"MANUAL_DISCOUNT")?{return Err(DbError::Denied);}
   let hash:String=tx.query_row("SELECT pin_hash FROM users WHERE id=? AND pin_hash IS NOT NULL",[a.user_id],|r|r.get(0)).optional()?.ok_or(DbError::Denied)?;
   let parsed=PasswordHash::new(&hash).map_err(|_|DbError::Denied)?; Argon2::default().verify_password(a.pin.as_bytes(),&parsed).map_err(|_|DbError::Denied)?; Some((a.user_id,a.reason))}else{None};
  let mut paid=0;let mut change=0;let mut payments=Vec::new();
  for p in &req.payments{let a=money(p.amount)?;let t=money(p.tendered)?; if a<=0 || t<a || (!matches!(p.method,PaymentMethod::Cash) && (t!=a || p.reference.as_deref().unwrap_or("").trim().is_empty())){return Err(DbError::Invalid("payment"));} paid=add(paid,a)?;change=add(change,t-a)?;payments.push((p,a,t));}
  if paid!=total{return Err(DbError::Invalid("payment total"));}
  let (number,kind,prefix):(i64,String,String)=tx.query_row("SELECT next_number,document_type,prefix FROM fiscal_series WHERE id=? AND store_id=? AND terminal_id=? AND document_type='SALE' AND next_number<=last_number AND (valid_until IS NULL OR (date(valid_until)=valid_until AND valid_until>=?))",params![req.series_id,store,terminal,today],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?.ok_or(DbError::Invalid("series unavailable"))?;
  let sale=id();let event=id();let invoice=id();
  tx.execute("INSERT INTO inventory_events(id,store_id,kind,user_id) VALUES(?,?,'SALE',?)",params![event,store,actor])?;
  tx.execute("INSERT INTO sales(id,store_id,session_id,event_id,user_id,customer_id,request_id,currency,subtotal,discount,tax,total) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",params![sale,store,req.session_id,event,actor,req.customer_id,req.request_id,currency,subtotal,discount,tax,total])?;
  let mut payload_lines=Vec::new();
  for (item,name,q,price,rate,t) in lines {
   let line=id(); tx.execute("INSERT INTO sale_lines(id,sale_id,product_id,name_snapshot,quantity,unit_price,subtotal,discount,tax_ppm,tax,total) VALUES(?,?,?,?,?,?,?,?,?,?,?)",params![line,sale,item.product_id,name,q,price,t.subtotal,t.discount,rate,t.tax,t.total])?;
   let (mut balance,avg):(i64,i64)=tx.query_row("SELECT quantity,average_cost FROM inventory_stock WHERE store_id=? AND product_id=?",params![store,item.product_id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.unwrap_or((0,0));
   if balance<q{return Err(DbError::Stock(item.product_id.clone()));}
   let batches={let mut stmt=tx.prepare("SELECT b.id,b.quantity,b.unit_cost FROM batch_stock b JOIN products p ON p.id=b.product_id WHERE b.store_id=? AND b.product_id=? AND b.quantity>0 AND ((b.expires_on IS NULL AND p.perishable=0) OR (date(b.expires_on)=b.expires_on AND b.expires_on>=?)) ORDER BY b.received_at,b.id")?; let rows=stmt.query_map(params![store,item.product_id,today],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?)))?;rows.collect::<Result<Vec<_>,_>>()?};
   let mut remaining=q;
   for (batch,bq,cost) in batches {if remaining==0{break;}let take=remaining.min(bq);let movement=id();
    tx.execute("INSERT INTO kardex_movements(id,store_id,product_id,batch_id,movement_type,quantity,unit_cost,previous_balance,new_balance,previous_batch_balance,new_batch_balance,average_cost_after,reference_id,user_id) VALUES(?,?,?,?,'SALE',?,?,?,?,?,?,?,?,?)",params![movement,store,item.product_id,batch,-take,cost,balance,balance-take,bq,bq-take,if balance==take{0}else{avg},event,actor])?;
    tx.execute("INSERT INTO sale_allocations(line_id,movement_id) VALUES(?,?)",params![line,movement])?;balance-=take;remaining-=take;
   }
   if remaining!=0{return Err(DbError::Stock(item.product_id.clone()));}
   payload_lines.push(serde_json::json!({"product_id":item.product_id,"name":name,"quantity":decode(q,3),"unit_price":decode(price,6),"tax_rate":decode(rate,6),"subtotal":decode(t.subtotal,6),"discount":decode(t.discount,6),"tax":decode(t.tax,6),"total":decode(t.total,6)}));
  }
  for (p,a,t) in payments {tx.execute("INSERT INTO payments(id,sale_id,method,amount,tendered,change_amount,external_reference) VALUES(?,?,?,?,?,?,?)",params![id(),sale,p.method.as_str(),a,t,t-a,p.reference])?;}
  if let Some((supervisor,reason))=supervisor{tx.execute("INSERT INTO audit_logs(id,store_id,terminal_id,user_id,supervisor_id,action,target_id,reason,details_json) VALUES(?,?,?,?,?,'MANUAL_DISCOUNT',?,?,?)",params![id(),store,terminal,actor,supervisor,sale,reason,serde_json::json!({"discount":decode(discount,6)}).to_string()])?;}
  tx.execute("UPDATE fiscal_series SET next_number=next_number+1 WHERE id=?",[&req.series_id])?;
  let payload=serde_json::to_vec(&serde_json::json!({"schema_version":1,"sale_id":sale,"invoice_id":invoice,"store_id":store,"terminal_id":terminal,"customer_id":req.customer_id,"prefix":prefix,"number":number,"currency":currency,"subtotal":decode(subtotal,6),"discount":decode(discount,6),"tax":decode(tax,6),"total":decode(total,6),"items":payload_lines,"payments":req.payments}))?;
  tx.execute("INSERT INTO invoices(id,sale_id,series_id,number,document_type,payload,content_type) VALUES(?,?,?,?,?,?,'application/json')",params![invoice,sale,req.series_id,number,kind,payload])?;
  tx.execute("INSERT INTO sync_outbox(id,invoice_id,idempotency_key,payload) VALUES(?,?,?,?)",params![id(),invoice,invoice,payload])?;
  tx.execute("INSERT INTO sale_requests VALUES(?,?,?)",params![req.request_id,sale,json])?;
  tx.execute("UPDATE sales SET status='COMMITTED' WHERE id=?",[&sale])?;
  tx.commit()?; Ok(SaleReceipt{sale_id:sale,invoice_id:invoice,number,total:decode(total,6),change:decode(change,6)})
 }
}
fn allowed(c:&rusqlite::Connection,user:&str,store:&str,permission:&str)->Result<bool,DbError>{Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM users u JOIN user_stores s ON s.user_id=u.id JOIN user_roles r ON r.user_id=u.id JOIN role_permissions p ON p.role_id=r.role_id WHERE u.id=? AND u.active=1 AND s.store_id=? AND p.permission_id=?)",params![user,store,permission],|r|r.get(0))?)}

// Trusted local application services; never expose a raw connection over IPC.
impl Database {
 pub fn connection(&self)->Result<r2d2::PooledConnection<SqliteConnectionManager>,DbError>{Ok(self.pool.get()?)}
 pub fn authenticate(&self,name:&str,password:&str)->Result<String,DbError>{
  let c=self.pool.get()?;
  let (id,hash):(String,String)=c.query_row("SELECT id,password_hash FROM users WHERE username=? AND active=1",[name],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or(DbError::Denied)?;
  let h=PasswordHash::new(&hash).map_err(|_|DbError::Denied)?;
  Argon2::default().verify_password(password.as_bytes(),&h).map_err(|_|DbError::Denied)?; Ok(id)
 }
 pub fn open_cash(&self,actor:&str,terminal:&str,opening:i64)->Result<String,DbError>{
  if opening<0{return Err(DbError::Invalid("opening cash"));}
  let mut c=self.pool.get()?;let t=c.transaction_with_behavior(TransactionBehavior::Immediate)?;
  let store:String=t.query_row("SELECT store_id FROM terminals WHERE id=?",[terminal],|r|r.get(0))?;
  if !allowed(&t,actor,&store,"CASH_OPEN")?{return Err(DbError::Denied);}
  let session=id();t.execute("INSERT INTO cash_sessions(id,store_id,terminal_id,cashier_id,opening_cash) VALUES(?,?,?,?,?)",params![session,store,terminal,actor,opening])?;
  t.commit()?;Ok(session)
 }
 pub fn close_cash(&self,actor:&str,session:&str,declared:i64)->Result<i64,DbError>{
  if declared<0{return Err(DbError::Invalid("declared cash"));}
  let mut c=self.pool.get()?;let t=c.transaction_with_behavior(TransactionBehavior::Immediate)?;
  let store:String=t.query_row("SELECT store_id FROM cash_sessions WHERE id=? AND cashier_id=? AND closed_at IS NULL",params![session,actor],|r|r.get(0)).optional()?.ok_or(DbError::Denied)?;
  if !allowed(&t,actor,&store,"CASH_CLOSE")?{return Err(DbError::Denied);}
  let expected:i64=t.query_row("SELECT expected_cash FROM cash_expected WHERE session_id=?",[session],|r|r.get(0))?;
  let diff=declared.checked_sub(expected).ok_or(DomainError::Overflow)?;
  t.execute("UPDATE cash_sessions SET closed_at=CURRENT_TIMESTAMP,declared_cash=?,expected_cash=?,difference=? WHERE id=?",params![declared,expected,diff,session])?;t.commit()?;Ok(diff)
 }
 pub fn bootstrap(&self,username:&str,password:&str,store_name:&str)->Result<(),DbError>{
  use argon2::password_hash::{SaltString, PasswordHasher};
  use rand_core::OsRng;
  if username.trim().is_empty() || password.len()<12 || password.len()>1024 || store_name.trim().is_empty(){return Err(DbError::Invalid("bootstrap credentials"));}
  let hash=Argon2::default().hash_password(password.as_bytes(),&SaltString::generate(&mut OsRng)).map_err(|_|DbError::Invalid("password hash"))?.to_string();
  let mut c=self.pool.get()?;let t=c.transaction_with_behavior(TransactionBehavior::Immediate)?;
  if t.query_row("SELECT EXISTS(SELECT 1 FROM users)",[],|r|r.get::<_,bool>(0))?{return Err(DbError::Denied);}
  let user=id();let store=id();let terminal=id();
  t.execute("INSERT INTO stores VALUES(?,?,'COP','America/Bogota')",params![store,store_name])?;
  t.execute("INSERT INTO terminals VALUES(?,?,'Caja 1')",params![terminal,store])?;
  t.execute("INSERT INTO users(id,username,password_hash) VALUES(?,?,?)",params![user,username,hash])?;
  t.execute("INSERT INTO user_roles VALUES(?,'ADMIN')",[&user])?;t.execute("INSERT INTO user_stores VALUES(?,?)",params![user,store])?;t.commit()?;Ok(())
 }
}
impl Database {
 pub fn create_product(&self,actor:&str,store:&str,sku:&str,name:&str,unit:&str,price:i64,tax:i64)->Result<(),DbError>{
 let mut c=self.pool.get()?;let t=c.transaction_with_behavior(TransactionBehavior::Immediate)?;
 if !allowed(&t,actor,store,"ADMIN")?{return Err(DbError::Denied)}
 if sku.trim().is_empty()||name.trim().is_empty()||sku.len()>128||name.len()>256||!matches!(unit,"UNIT"|"KG"|"L")||price<0||!(0..=1_000_000).contains(&tax){return Err(DbError::Invalid("product"))}
 let product=id();t.execute("INSERT INTO products(id,sku,name,unit,price,tax_ppm) VALUES(?,?,?,?,?,?)",params![product,sku,name,unit,price,tax])?;
 t.execute("INSERT INTO audit_logs(id,store_id,user_id,action,target_id,details_json) VALUES(?,?,?,'PRODUCT_CREATE',?,'{}')",params![id(),store,actor,product])?;t.commit()?;Ok(())}
 pub fn receive_stock(&self,actor:&str,store:&str,product:&str,lot:&str,qty:i64,cost:i64,expiry:Option<&str>)->Result<(),DbError>{let mut c=self.pool.get()?;let t=c.transaction_with_behavior(TransactionBehavior::Immediate)?;if !allowed(&t,actor,store,"STOCK_RECEIVE")?{return Err(DbError::Denied)};if lot.trim().is_empty()||lot.len()>128||qty<=0||cost<0{return Err(DbError::Invalid("stock"))}
 let (unit,perishable):(String,bool)=t.query_row("SELECT unit,perishable FROM products WHERE id=? AND active=1",[product],|r|Ok((r.get(0)?,r.get(1)?)))?;if unit=="UNIT"&&qty%1000!=0||perishable&&expiry.is_none(){return Err(DbError::Invalid("quantity or expiry"))}if let Some(e)=expiry{if !t.query_row("SELECT COALESCE(date(?1)=?1,0)",[e],|r|r.get::<_,bool>(0))?{return Err(DbError::Invalid("expiry"))}}
 let (old,avg):(i64,i64)=t.query_row("SELECT quantity,average_cost FROM inventory_stock WHERE store_id=? AND product_id=?",params![store,product],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.unwrap_or((0,0));let new=add(old,qty)?;let average=weighted_cost(old,avg,qty,cost)?;let batch=id();let event=id();
 t.execute("INSERT INTO inventory_batches(id,store_id,product_id,lot_code,received_at,expires_on,unit_cost) VALUES(?,?,?,?,CURRENT_TIMESTAMP,?,?)",params![batch,store,product,lot,expiry,cost])?;
 t.execute("INSERT INTO inventory_events(id,store_id,kind,user_id) VALUES(?,?,'OPENING',?)",params![event,store,actor])?;
 t.execute("INSERT INTO kardex_movements(id,store_id,product_id,batch_id,movement_type,quantity,unit_cost,previous_balance,new_balance,previous_batch_balance,new_batch_balance,average_cost_after,reference_id,user_id) VALUES(?,?,?,?,'OPENING',?,?,?,?,0,?,?,?,?)",params![id(),store,product,batch,qty,cost,old,new,qty,average,event,actor])?;t.commit()?;Ok(())}
 pub fn demo_setup(&self,actor:&str,terminal:&str)->Result<(),DbError>{let mut c=self.pool.get()?;let t=c.transaction_with_behavior(TransactionBehavior::Immediate)?;let store:String=t.query_row("SELECT store_id FROM terminals WHERE id=?",[terminal],|r|r.get(0))?;if !allowed(&t,actor,&store,"ADMIN")?{return Err(DbError::Denied)};if t.query_row("SELECT EXISTS(SELECT 1 FROM fiscal_series WHERE terminal_id=?)",[terminal],|r|r.get::<_,bool>(0))?{return Err(DbError::Invalid("series already exists"))}t.execute("INSERT INTO fiscal_series(id,store_id,terminal_id,document_type,prefix,first_number,last_number,next_number) VALUES(?,?,?,'SALE','DEMO',1,999999,1)",params![id(),store,terminal])?;t.execute("INSERT INTO audit_logs(id,store_id,terminal_id,user_id,action,details_json) VALUES(?,?,? ,?,'DEMO_SERIES','{}')",params![id(),store,terminal,actor])?;t.commit()?;Ok(())}
}
