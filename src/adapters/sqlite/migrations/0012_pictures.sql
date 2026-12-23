CREATE TABLE profile_pictures (
    account BLOB PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    revision TEXT NOT NULL,
    picture BLOB NOT NULL CHECK(length(picture) BETWEEN 1 AND 98304)
) STRICT;
