CREATE TABLE migration_history (
    version INTEGER PRIMARY KEY CHECK (version > 0),
    source TEXT NOT NULL
) STRICT;
