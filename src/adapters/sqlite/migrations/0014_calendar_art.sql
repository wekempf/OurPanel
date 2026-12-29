-- Calendar artwork is local metadata, never part of the replaceable feed cache.
CREATE TABLE calendar_art (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    rule TEXT NOT NULL CHECK(json_valid(rule) AND length(CAST(rule AS BLOB)) <= 4096)
) STRICT;
CREATE TABLE calendar_art_version (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    revision INTEGER NOT NULL CHECK(revision>=0)
) STRICT;
INSERT INTO calendar_art_version VALUES (1,0);
