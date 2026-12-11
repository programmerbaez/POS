BEGIN IMMEDIATE;
CREATE TABLE sale_requests(request_id TEXT PRIMARY KEY, sale_id TEXT NOT NULL UNIQUE REFERENCES sales(id), request_json TEXT NOT NULL CHECK(json_valid(request_json))) STRICT;
CREATE TRIGGER sale_requests_no_update BEFORE UPDATE ON sale_requests BEGIN SELECT RAISE(ABORT,'immutable request'); END;
CREATE TRIGGER sale_requests_no_delete BEFORE DELETE ON sale_requests BEGIN SELECT RAISE(ABORT,'immutable request'); END;
INSERT INTO schema_migrations(version) VALUES(2);
PRAGMA user_version=2;
COMMIT;
