CREATE TABLE household_tasks (
    sequence INTEGER PRIMARY KEY,
    revision BLOB NOT NULL UNIQUE CHECK(length(revision) = 16),
    title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 120),
    assignee TEXT CHECK(length(assignee) BETWEEN 1 AND 40),
    due TEXT,
    cadence TEXT NOT NULL CHECK(cadence IN ('once','daily','weekly','monthly')),
    anchor INTEGER CHECK(anchor BETWEEN 1 AND 31),
    completed INTEGER,
    successor BLOB CHECK(length(successor) = 16),
    CHECK(cadence = 'once' OR due IS NOT NULL),
    CHECK((cadence = 'monthly') = (anchor IS NOT NULL)),
    CHECK((successor IS NOT NULL) = (completed IS NOT NULL AND cadence <> 'once'))
) STRICT;
