CREATE TABLE passkeys (
    id BLOB PRIMARY KEY CHECK(length(id) BETWEEN 1 AND 1023),
    account BLOB NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    label TEXT NOT NULL CHECK(length(label) BETWEEN 1 AND 80),
    credential TEXT NOT NULL CHECK(length(credential) BETWEEN 1 AND 65536),
    created INTEGER NOT NULL CHECK(created >= 0),
    last_used INTEGER CHECK(last_used >= 0),
    UNIQUE(account, label)
) STRICT;
CREATE TRIGGER reset_passkeys AFTER UPDATE OF state ON accounts WHEN NEW.state='invited'
BEGIN
    DELETE FROM passkeys WHERE account=NEW.id;
END;
