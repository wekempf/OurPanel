CREATE TABLE enrollment (
    account BLOB PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    token_hash BLOB NOT NULL UNIQUE CHECK(length(token_hash)=32),
    expires INTEGER NOT NULL CHECK(expires>0),
    purpose TEXT NOT NULL CHECK(purpose IN ('invitation','reset','recovery'))
) STRICT;
CREATE TRIGGER invalidate_enrollment AFTER UPDATE OF state,role ON accounts
WHEN OLD.state<>NEW.state OR OLD.role<>NEW.role
BEGIN
    DELETE FROM enrollment WHERE account=OLD.id;
END;
CREATE TRIGGER invalidate_grants AFTER UPDATE ON household
BEGIN
    UPDATE sessions SET role_revision=role_revision+1;
END;
