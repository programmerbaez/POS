import sqlite3,tempfile,pathlib,unittest
from schema_test import Schema,ROOT
class Phase4(Schema):
 def test_snapshot(self):
  self.db.executescript("INSERT INTO cash_sessions(id,store_id,terminal_id,cashier_id,opening_cash) VALUES('c','s','t','u',100); UPDATE cash_sessions SET closed_at=CURRENT_TIMESTAMP,declared_cash=100,expected_cash=100,difference=0 WHERE id='c';")
  path=pathlib.Path(self.tmp.name)/'snapshot.db'; self.db.execute('VACUUM INTO ?', (str(path),))
  with sqlite3.connect(path) as copy:
   self.assertEqual(copy.execute('PRAGMA integrity_check').fetchone()[0],'ok');self.assertEqual(copy.execute('SELECT status FROM backup_jobs').fetchone()[0],'PENDING')
 def test_migrations(self):
  self.db.executescript((ROOT/'002_sale_requests.sql').read_text());self.assertEqual(self.db.execute('PRAGMA user_version').fetchone()[0],2)
 def test_lease_recovery(self):
  self.db.executescript("""INSERT INTO cash_sessions(id,store_id,terminal_id,cashier_id,opening_cash) VALUES('c','s','t','u',100); INSERT INTO inventory_events(id,store_id,kind,user_id) VALUES('se','s','SALE','u'); INSERT INTO sales(id,store_id,session_id,event_id,user_id,request_id,currency,subtotal,discount,tax,total) VALUES('v','s','c','se','u','r','COP',0,0,0,0); INSERT INTO fiscal_series(id,store_id,terminal_id,document_type,prefix,first_number,last_number,next_number) VALUES('f','s','t','SALE','P',1,10,1); INSERT INTO invoices(id,sale_id,series_id,number,document_type,payload,content_type) VALUES('i','v','f',1,'SALE',X'7B7D','application/json'); INSERT INTO sync_outbox(id,invoice_id,idempotency_key,payload,status,attempts,lease_token,lease_until) VALUES('o','i','key',X'7B7D','IN_FLIGHT',1,'old','2000-01-01 00:00:00');""")
  self.db.execute("UPDATE sync_outbox SET status='RETRY',lease_token=NULL,lease_until=NULL,next_attempt_at=CURRENT_TIMESTAMP WHERE status='IN_FLIGHT' AND lease_until<=CURRENT_TIMESTAMP")
  self.assertEqual(self.db.execute('SELECT status,idempotency_key,attempts FROM sync_outbox').fetchone(),('RETRY','key',1))
  self.db.execute("UPDATE sync_outbox SET status='IN_FLIGHT',lease_token='new',lease_until=datetime('now','+120 seconds') WHERE id='o'")
  self.assertEqual(self.db.execute("UPDATE sync_outbox SET status='SENT',lease_token=NULL,lease_until=NULL WHERE id='o' AND lease_token='old'").rowcount,0)
if __name__=='__main__':unittest.main(verbosity=2)
