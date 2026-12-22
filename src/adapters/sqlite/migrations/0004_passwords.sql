CREATE TABLE passwords (
    account BLOB PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    verifier TEXT NOT NULL CHECK (length(verifier) BETWEEN 1 AND 256),
    revision BLOB NOT NULL DEFAULT (randomblob(16)) CHECK (length(revision) = 16)
) STRICT;
CREATE TRIGGER reset_password AFTER UPDATE OF state ON accounts WHEN NEW.state='invited'
BEGIN
    DELETE FROM passwords WHERE account=NEW.id;
END;
CREATE TABLE password_failures (
    bucket BLOB PRIMARY KEY CHECK (length(bucket) IN (16,32)),
    failures INTEGER NOT NULL CHECK (failures BETWEEN 1 AND 8),
    last_failure INTEGER NOT NULL CHECK (last_failure >= 0)
) STRICT;
CREATE INDEX password_failure_age ON password_failures(last_failure);
CREATE TRIGGER forget_password_failures AFTER DELETE ON accounts
BEGIN
    DELETE FROM password_failures WHERE bucket=OLD.id;
END;
