CREATE TABLE calendar_cache (
    revision INTEGER NOT NULL,
    first TEXT NOT NULL,
    until TEXT NOT NULL,
    zone TEXT NOT NULL,
    events TEXT NOT NULL CHECK(length(CAST(events AS BLOB)) <= 1048576),
    successful INTEGER,
    attempted INTEGER NOT NULL,
    outcome TEXT NOT NULL CHECK(outcome IN ('fresh','incomplete','failed','authentication')),
    PRIMARY KEY(first, until, zone)
) STRICT;

CREATE TRIGGER clear_calendar_cache AFTER UPDATE OF revision ON calendar_connection
BEGIN
    DELETE FROM calendar_cache;
END;
