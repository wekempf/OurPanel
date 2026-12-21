CREATE TABLE sessions (
    token_hash BLOB PRIMARY KEY CHECK (length(token_hash) = 32),
    device BLOB NOT NULL UNIQUE CHECK (length(device) = 16),
    account BLOB NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    created INTEGER NOT NULL CHECK (created >= 0),
    last_active INTEGER NOT NULL CHECK (last_active >= created),
    role_revision INTEGER NOT NULL DEFAULT 0 CHECK (role_revision >= 0)
) STRICT;
CREATE INDEX sessions_account ON sessions(account);
CREATE INDEX sessions_activity ON sessions(last_active);

CREATE TRIGGER revoke_inactive_sessions AFTER UPDATE OF state ON accounts
WHEN NEW.state <> 'active'
BEGIN
    DELETE FROM sessions WHERE account = NEW.id;
END;

-- A demotion followed by promotion must not revive in-memory elevation.
CREATE TRIGGER invalidate_elevation AFTER UPDATE OF role ON accounts
WHEN OLD.role <> NEW.role
BEGIN
    UPDATE sessions SET role_revision = role_revision + 1 WHERE account = NEW.id;
END;
