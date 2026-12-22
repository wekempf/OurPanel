-- Only explicit provisioning inserts the singleton. An empty or upgraded
-- database without this marker must never offer a first claim.
CREATE TABLE installation (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    phase TEXT NOT NULL CHECK(phase IN ('awaiting','complete')),
    local_ca_sha256 BLOB CHECK(local_ca_sha256 IS NULL OR length(local_ca_sha256)=32)
) STRICT;
CREATE TRIGGER prevent_setup_reopening BEFORE UPDATE OF phase ON installation
WHEN OLD.phase='complete' AND NEW.phase<>'complete'
BEGIN
    SELECT RAISE(ABORT,'setup already completed');
END;
