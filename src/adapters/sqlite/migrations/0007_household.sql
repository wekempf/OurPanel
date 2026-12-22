CREATE TABLE household (
    singleton INTEGER PRIMARY KEY REFERENCES installation(singleton) CHECK(singleton=1),
    origin TEXT NOT NULL,
    rp TEXT NOT NULL,
    methods TEXT NOT NULL CHECK(methods IN ('both','passwords','passkeys')),
    minimum INTEGER NOT NULL CHECK(minimum BETWEEN 8 AND 128),
    uppercase INTEGER NOT NULL CHECK(uppercase IN (0,1)),
    lowercase INTEGER NOT NULL CHECK(lowercase IN (0,1)),
    digit INTEGER NOT NULL CHECK(digit IN (0,1)),
    special INTEGER NOT NULL CHECK(special IN (0,1)),
    reject_common INTEGER NOT NULL CHECK(reject_common IN (0,1)),
    elevation_minutes INTEGER NOT NULL DEFAULT 2 CHECK(elevation_minutes BETWEEN 0 AND 15)
) STRICT;
