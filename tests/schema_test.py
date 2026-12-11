import sqlite3, tempfile, pathlib, unittest
ROOT=pathlib.Path(__file__).resolve().parents[1]/'pos-db/migrations'
class Schema(unittest.TestCase):
 def setUp(self):
  self.tmp=tempfile.TemporaryDirectory(); self.db=sqlite3.connect(pathlib.Path(self.tmp.name)/'pos.db'); self.addCleanup(self.tmp.cleanup); self.addCleanup(self.db.close)
  self.db.executescript((ROOT/'connection_pragmas.sql').read_text()); self.db.executescript((ROOT/'001_initial_schema.sql').read_text())
  self.db.executescript("""INSERT INTO stores VALUES('s','Store','COP','America/Bogota'); INSERT INTO terminals VALUES('t','s','Caja'); INSERT INTO users(id,username,password_hash) VALUES('u','cashier','test-only'); INSERT INTO products VALUES('p','sku','Product','UNIT',0,1,1000000,0); INSERT INTO inventory_batches VALUES('b','s','p','L','2026-01-01',NULL,500000); INSERT INTO inventory_events(id,store_id,kind,user_id) VALUES('e','s','OPENING','u');""")
 def movement(self,prev=0):
  self.db.execute("INSERT INTO kardex_movements(id,store_id,product_id,batch_id,movement_type,quantity,unit_cost,previous_balance,new_balance,previous_batch_balance,new_batch_balance,average_cost_after,reference_id,user_id) VALUES('k','s','p','b','OPENING',1000,500000,?,?,0,1000,500000,'e','u')",(prev,prev+1000))
 def test_integrity(self):
  self.assertEqual(self.db.execute('PRAGMA integrity_check').fetchone()[0],'ok'); self.assertEqual(self.db.execute('PRAGMA foreign_key_check').fetchall(),[]); self.assertEqual(self.db.execute('PRAGMA journal_mode').fetchone()[0],'wal'); self.assertEqual(self.db.execute('PRAGMA synchronous').fetchone()[0],2)
 def test_kardex(self):
  with self.assertRaises(sqlite3.IntegrityError): self.movement(10)
  self.movement(); self.assertEqual(self.db.execute('SELECT quantity FROM inventory_stock').fetchone()[0],1000)
  with self.assertRaises(sqlite3.IntegrityError): self.db.execute("UPDATE kardex_movements SET unit_cost=0")
  with self.assertRaises(sqlite3.IntegrityError): self.db.execute('DELETE FROM kardex_movements')
 def test_cash(self):
  self.db.execute("INSERT INTO cash_sessions(id,store_id,terminal_id,cashier_id,opening_cash) VALUES('c','s','t','u',100)")
  with self.assertRaises(sqlite3.IntegrityError): self.db.execute("INSERT INTO cash_sessions(id,store_id,terminal_id,cashier_id,opening_cash) VALUES('d','s','t','u',100)")
  self.db.execute("UPDATE cash_sessions SET closed_at=CURRENT_TIMESTAMP,declared_cash=100,expected_cash=100,difference=0 WHERE id='c'")
  self.assertEqual(self.db.execute('SELECT status FROM backup_jobs').fetchone()[0],'PENDING')
 def test_rollback(self):
  self.db.commit(); self.db.execute('BEGIN IMMEDIATE'); self.movement(); self.db.rollback(); self.assertEqual(self.db.execute('SELECT count(*) FROM kardex_movements').fetchone()[0],0)
 def test_no_sale_without_session(self):
  self.db.execute("INSERT INTO inventory_events(id,store_id,kind,user_id) VALUES('sale-event','s','SALE','u')")
  with self.assertRaises(sqlite3.IntegrityError): self.db.execute("INSERT INTO sales(id,store_id,session_id,event_id,user_id,request_id,currency,subtotal,discount,tax,total) VALUES('v','s','missing','sale-event','u','req','COP',100,0,0,100)")
if __name__=='__main__': unittest.main(verbosity=2)
