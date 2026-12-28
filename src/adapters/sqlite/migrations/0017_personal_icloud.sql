-- The old household login has no recorded personal owner. Only an explicit,
-- elevated link can reuse it. A new household login never inherits that link.
-- Retain an opaque owner ID on account deletion so no other administrator
-- can inherit access to discovery on a surviving household login.
ALTER TABLE calendar_connection ADD COLUMN linked_owner BLOB CHECK(length(linked_owner)=16);
CREATE TABLE personal_icloud (
    owner BLOB PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    secret BLOB NOT NULL UNIQUE CHECK(length(secret)=16),
    revision TEXT NOT NULL
) STRICT;
CREATE TABLE selected_icloud (
    id TEXT PRIMARY KEY,
    owner BLOB NOT NULL REFERENCES personal_icloud(owner) ON DELETE CASCADE,
    reference TEXT NOT NULL CHECK(length(reference) BETWEEN 1 AND 4096),
    name TEXT NOT NULL CHECK(length(name)<=1024),
    color TEXT NOT NULL CHECK(length(color)=7),
    shared INTEGER NOT NULL CHECK(shared IN (0,1)),
    UNIQUE(owner,reference)
) STRICT;
CREATE TRIGGER remove_owned_local_calendars BEFORE DELETE ON accounts BEGIN
    DELETE FROM local_events WHERE calendar IN (SELECT id FROM local_calendars WHERE owner=OLD.id);
    DELETE FROM local_calendars WHERE owner=OLD.id;
END;
CREATE TRIGGER detach_old_family_login AFTER UPDATE OF secret ON calendar_connection
WHEN OLD.secret IS NOT NEW.secret BEGIN
    UPDATE calendar_connection SET linked_owner=NULL WHERE singleton=1;
    DELETE FROM personal_icloud WHERE secret=OLD.secret;
END;
CREATE TRIGGER retire_independent_login AFTER DELETE ON personal_icloud
WHEN NOT EXISTS(SELECT 1 FROM calendar_connection WHERE secret=OLD.secret)
BEGIN
    INSERT OR IGNORE INTO calendar_cleanup(secret,eligible) VALUES(OLD.secret,0);
END;
