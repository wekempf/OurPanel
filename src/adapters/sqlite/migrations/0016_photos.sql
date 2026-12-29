CREATE TABLE household_photos (
    id TEXT PRIMARY KEY NOT NULL,
    revision TEXT NOT NULL,
    deleted INTEGER NOT NULL CHECK (deleted IN (0, 1)),
    jpeg BLOB NOT NULL CHECK (length(jpeg) BETWEEN 1 AND 1048576),
    preview BLOB NOT NULL CHECK (length(preview) BETWEEN 1 AND 65536)
) STRICT;
