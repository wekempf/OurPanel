CREATE TABLE panels (
    id BLOB PRIMARY KEY CHECK(length(id)=16),
    token_hash BLOB NOT NULL UNIQUE CHECK(length(token_hash)=32),
    name TEXT CHECK(name IS NULL OR length(name) BETWEEN 1 AND 80),
    registered INTEGER NOT NULL CHECK(registered>=0)
) STRICT;
