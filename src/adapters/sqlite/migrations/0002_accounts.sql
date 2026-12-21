CREATE TABLE accounts (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    username TEXT NOT NULL COLLATE NOCASE UNIQUE
        CHECK (length(username) BETWEEN 1 AND 32 AND username NOT GLOB '*[^a-zA-Z0-9._-]*' AND instr(username, char(0)) = 0),
    display_name TEXT NOT NULL CHECK (length(display_name) BETWEEN 1 AND 80 AND instr(display_name, char(0)) = 0),
    role TEXT NOT NULL CHECK (role IN ('member', 'administrator')),
    state TEXT NOT NULL CHECK (state IN ('invited', 'active', 'disabled'))
) STRICT;
