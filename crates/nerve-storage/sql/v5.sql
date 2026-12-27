
CREATE TABLE account (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  project_id TEXT REFERENCES project(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  fields TEXT NOT NULL,
  credential BLOB,
  status TEXT NOT NULL CHECK(status IN ('ready','needs_sign_in','failed')),
  expires_at TEXT,
  last_used_at TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX account_refresh ON account(expires_at) WHERE expires_at IS NOT NULL;
