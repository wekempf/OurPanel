CREATE TABLE calendar_connection (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    revision INTEGER NOT NULL CHECK (revision >= 0),
    secret BLOB,
    reference TEXT,
    name TEXT,
    CHECK ((secret IS NULL AND reference IS NULL AND name IS NULL) OR
           (secret IS NOT NULL AND length(secret) = 16 AND reference IS NOT NULL
            AND length(reference) BETWEEN 1 AND 4096 AND name IS NOT NULL AND length(name) <= 1024))
) STRICT;
INSERT INTO calendar_connection(singleton, revision) VALUES(1, 0);

-- Register a candidate before the external write. A crash can leave a
-- candidate for later cleanup, but can never publish it as the active secret.
CREATE TABLE calendar_cleanup (
    secret BLOB PRIMARY KEY CHECK (length(secret) = 16),
    eligible INTEGER NOT NULL
) STRICT;
