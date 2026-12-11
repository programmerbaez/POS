use pos_db::Database;
use pos_core::*;
use rust_decimal::Decimal;
use rusqlite::Connection;
use uuid::Uuid;
#[test]
fn sale_fifo_retry_and_rollback(){
 let path=std::env::temp_dir().join(format!("pos-{}.sqlite",Uuid::now_v7()));
 let db=Database::open(&path).unwrap();
 let c=Connection::open(&path).unwrap();
 c.execute_batch("PRAGMA foreign_keys=ON; INSERT INTO stores VALUES('s','Store','COP','UTC'); INSERT INTO terminals VALUES('t','s','Caja'); INSERT INTO users(id,username,password_hash) VALUES('u','cashier','test-only'); INSERT INTO user_roles VALUES('u','CASHIER'); INSERT INTO user_stores VALUES('u','s'); INSERT INTO products VALUES('p','sku','Product','UNIT',0,1,1000000,0); INSERT INTO inventory_batches VALUES('b1','s','p','L1','2026-01-01',NULL,500000),('b2','s','p','L2','2026-01-02',NULL,500000); INSERT INTO inventory_events(id,store_id,kind,user_id) VALUES('e','s','OPENING','u'); INSERT INTO kardex_movements(id,store_id,product_id,batch_id,movement_type,quantity,unit_cost,previous_balance,new_balance,previous_batch_balance,new_batch_balance,average_cost_after,reference_id,user_id) VALUES('k1','s','p','b1','OPENING',1000,500000,0,1000,0,1000,500000,'e','u'),('k2','s','p','b2','OPENING',2000,500000,1000,3000,0,2000,500000,'e','u'); INSERT INTO cash_sessions(id,store_id,terminal_id,cashier_id,opening_cash) VALUES('c','s','t','u',0); INSERT INTO fiscal_series(id,store_id,terminal_id,document_type,prefix,first_number,last_number,next_number) VALUES('f','s','t','SALE','POS',1,100,1);").unwrap();
 let mut req=SaleRequest{request_id:Uuid::now_v7().to_string(),session_id:"c".into(),customer_id:None,series_id:"f".into(),items:vec![SaleItem{product_id:"p".into(),quantity:Decimal::from(2),discount:Decimal::ZERO}],payments:vec![Payment{method:PaymentMethod::Cash,amount:Decimal::ONE,tendered:Decimal::from(2),reference:None},Payment{method:PaymentMethod::Card,amount:Decimal::ONE,tendered:Decimal::ONE,reference:Some("card-1".into())}]};
 let receipt=db.process_sale("u",&req,None).unwrap(); assert_eq!(receipt.total,Decimal::from(2)); assert_eq!(receipt.change,Decimal::ONE);
 assert_eq!(db.process_sale("u",&req,None).unwrap().sale_id,receipt.sale_id);
 let count=|sql:&str|c.query_row(sql,[],|r|r.get::<_,i64>(0)).unwrap();
 assert_eq!(count("SELECT quantity FROM batch_stock WHERE id='b1'"),0); assert_eq!(count("SELECT quantity FROM batch_stock WHERE id='b2'"),1000);
 req.request_id=Uuid::now_v7().to_string(); assert!(db.process_sale("u",&req,None).is_err());
 assert_eq!(count("SELECT count(*) FROM sales"),1); assert_eq!(count("SELECT count(*) FROM sync_outbox"),1); assert_eq!(count("SELECT next_number FROM fiscal_series"),2);
 drop(c);drop(db); let _=std::fs::remove_file(path);
}
