CREATE TABLE local_calendars (
    id TEXT PRIMARY KEY,
    owner BLOB REFERENCES accounts(id),
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 64),
    shared INTEGER NOT NULL CHECK(shared IN (0,1)),
    CHECK((owner IS NULL AND id='family' AND shared=1) OR (owner IS NOT NULL AND id<>'family'))
) STRICT;
INSERT INTO local_calendars VALUES ('family',NULL,'Local Family Calendar',1);
CREATE TABLE local_events (
    calendar TEXT NOT NULL REFERENCES local_calendars(id),
    series TEXT NOT NULL PRIMARY KEY,
    resource TEXT NOT NULL CHECK(length(CAST(resource AS BLOB))<=65536),
    version TEXT NOT NULL,
    icons TEXT NOT NULL CHECK(json_valid(icons))
) STRICT;
CREATE INDEX local_event_calendar ON local_events(calendar);
