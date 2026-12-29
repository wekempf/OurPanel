# SQLite storage and deployment

The SQLite adapter implements migrations, backups and [account persistence](access.md#users-and-recovery). With `[storage]`, the server opens only an existing [provisioned installation](bootstrap.md#provision-an-installation). These are integration requirements, not a production container recipe. The development fixture and bare server still need no database volume.

## Filesystem and container checklist

Use persistent local storage with SQLite locking, shared memory and durable sync. A container running on a NAS can use a suitable local volume; do not share a live database across hosts via SMB or NFS. Use one running server per installation. Stop it before moving, replacing or restoring its state.

| Example path in the process namespace | Access for the service identity | Why |
| --- | --- | --- |
| `/var/lib/ourpanel/` | Persistent, read/write, directory traversal | Mount the **directory**, not just `ourpanel.sqlite3`. SQLite creates, locks, updates and removes adjacent `-wal`, `-shm` and journal files. |
| `/var/lib/ourpanel/backups/` | Persistent, read/write, list, traverse, create and delete | Default beside the database. The service creates an `automatic/` subdirectory, writes and reopens a snapshot, publishes it and prunes older automatic copies. |
| `/var/backups/ourpanel/` | Same backup permissions, if used instead | Example independent backup mount. Pass the path **inside** the container. A separate filesystem from the live database is fine. |
| Application, static themes, bootstrap files and certificate/secret mounts | Read and traverse only; execute the binary | Database maintenance does not require writable application files, a privileged container or a writable root filesystem. Keep writable state outside the executable directory. |

- Pre-create persistent mount points with ownership for the actual runtime UID/GID. With rootless containers, check the host's user namespace mapping. Verify mount flags, parent traversal, quotas and applicable security labels using the service identity, not root. Do not make the volume world-writable. Restrict directories to the service and authorized backup operators. New database and snapshot files use private permissions on Unix.
- Check that the backup filesystem supports creating a hard link **within** the automatic directory. The service publishes a verified partial file without replacing any existing filename and syncs the directory on Unix. Reserve this directory for one database; never put manual copies or another installation's files there. Do not use a symlink to redirect a mount.
- Provision space for the live database, growing WAL and migration work. Allow for **six** full upgrade snapshots at peak (five retained plus the new copy before rotation), incomplete files and any manual backups. Monitor free space and failed upgrades. If a separate backup volume is required, make its availability a service startup prerequisite so a missing mount cannot silently write into its underlying directory.
- Before relying on a deployment, verify an upgrade and a restore under the real service identity. Replace the container, confirm state and backups persist, and check that a deliberately unavailable backup directory prevents an upgrade without changing saved data. Do this with synthetic copies, not live household data.

## Account schema

Version 2 adds an initially empty `accounts` table. It uses binary UUID v4 keys and a unique `NOCASE` index on ASCII usernames. Preserve the entered spelling for display. The account adapter validates names, IDs, roles and states on read. It serializes lifecycle changes with `BEGIN IMMEDIATE` so the check for another active administrator and the requested change see the same state.

The migration does not create a default administrator or authorize setup. The first-administrator operation guards against competing account inserts; it is **not** a persistent setup-completion check. Enrollment must ultimately commit the first credential and setup completion with the account. No credentials, sessions or invitation tokens are stored by this migration. Account records and any backups containing them are private. Version 1 binaries reject version 2; use the [rollback procedure](#restore-and-rollback) rather than dropping the table.

## Session schema

Version 3 adds `sessions` for ordinary sign-ins. The indexed key is a SHA-256 hash of a random bearer token. A separate opaque device ID identifies the session for revocation; it is not a credential. Store the account reference, creation and last-activity times, and role revision. The session lookup checks current active membership. Role changes increment the revision even if an earlier role is later restored. Disablement and credential reset delete the account’s sessions in the account transaction; deletion cascades. Ordinary sign-in creates a new row. Rotation updates the existing hash conditionally on the previous hash and role revision.

The adapter prunes expired records on sign-in, allowing for the five-minute activity checkpoint interval. Access checks enforce expiry independently of pruning. Memory-only state, including anonymous sessions, is never restored from a snapshot. A restored database can contain previously revoked session hashes: keep the installation offline and invalidate restored sessions before returning to service. Version 2 binaries reject version 3. The synthetic server still does not open a database.

## Password storage

Schema 4 stores Argon2id PHC verifiers, credential revisions and failure counters. Active account IDs key the account counters. HMAC-SHA-256 protects source addresses and unknown usernames with separate prefixes. The installation's random 32-byte key must persist outside database backups. Configure `[storage].throttle_key` for a separate restricted file; provisioning and explicit key replacement are installation operations, not a response to startup errors. Replacing the key resets address and unknown-name histories, not stored credentials. Previous binaries reject schema 4.

The offline blocklist derives from [SecLists 10k most common](https://github.com/danielmiessler/SecLists/blob/913b327317496d062bcc7cace524aaad8a693be2/Passwords/Common-Credentials/10k-most-common.txt) ([MIT notice](../src/adapters/passwords/LICENSE-SecLists)). Source SHA-256: `68782d6a4a19a4768d5f15dd66bd534e7a33055cc755411e33f16d18c50fdcce`. To reproduce `src/adapters/passwords/common.bin`, split UTF-8 lines, discard empty lines, normalize NFC, lowercase and SHA-256 each UTF-8 value. Concatenate the unique 32-byte digests in byte order. This public lookup data updates with releases; it is not an account verifier.

## Passkey storage

Schema 5 stores WebAuthn public credential records keyed by globally unique credential ID with account-scoped labels, creation and last-use times. Private keys remain with authenticators. A verified assertion updates the credential only if the same record still exists on the active account. Revocation checks remaining allowed methods in the write transaction. Account reset or deletion removes the credentials; disabling an account does not. Ceremony state never goes into backups. Earlier binaries reject schema 5.

## Installation state

Schema 6 adds a singleton phase and optional local CA digest. Only `ourpanel init` creates the awaiting-setup row. A missing marker, a missing throttle key or inconsistent account state fails closed. A migration never grants first-claim eligibility. Older executables reject schema 6.

Schema 7 adds the household origin, passkey domain and authentication policy. Only a single immediate transaction can advance the awaiting marker, save the policy, create the active administrator and insert the matching credential. A failed insert rolls everything back. Missing configuration after completion is an error, not a reason to run setup. Earlier executables reject schema 7.

## Enrollment records

Schema 8 stores one enrollment record per account, with a unique token hash, purpose and expiry. Replacement overwrites the previous hash. Changing state or role invalidates the link; deletion cascades. Redemption checks expiry, identity and allowed methods inside the transaction that activates the account and inserts its first credential. A failed insert rolls back activation and link consumption. Policy changes invalidate elevated grants through the existing session revision. Invalidate outstanding links as well as sessions before returning a restored database to service.

## Household panel registrations

Schema 9 stores only an opaque listing ID, a unique hash of the independently random browser token, optional display name and registration time. The listing ID cannot be used as a device cookie. There is no account foreign key and no drawing data. Restoring an old backup can revive revoked registrations. Review or remove registrations before reopening access.

## Calendar windows

Schema 11 retains up to 12 recent date-range and timezone projections in SQLite, each limited to 2,048 events and 1 MiB of display JSON. Treat the database, sidecars and every snapshot as private calendar data. They contain event text, not raw CalDAV resources or Apple credentials. Disconnect and replacement clear the current cache transactionally and reject late writes from a retired revision. This is not secure erasure of earlier backups.

A complete read replaces its window, including deletions. Failure and incomplete reads record their own attempt and outcome without advancing the successful sync time or discarding the last complete result. Before the first complete read, usable partial events may be shown with an incomplete warning. Cache age is evaluated on each read. Offline browsing is limited to available windows and still requires a reachable OurPanel server.

## Calendar artwork

Schema 14 adds up to 256 household rules and a shared revision for rejecting stale edits. Rules store display choices, civil schedules or opaque event references separately from replaceable calendar windows. Old projections remain readable; refresh to obtain event identifiers. Disconnecting a source clears its projections, not its artwork rules. Event references depend on the calendar reference, UID and original recurrence identity. Changed identifiers do not automatically reattach. Back up the database before upgrading; older executables cannot open schema 14.

## Local calendar events

Schema 15 adds a shared local Family Calendar, owner-scoped personal calendars and versioned iCalendar resources. Local events, exceptions and icon overrides are authoritative application data, not part of the replaceable provider cache. Up to 23 local calendars (one additional slot reserved for iCloud), 2,048 local series and 4 MiB of local calendar text per installation; individual resources are limited to 64 KiB. Local mutations check destination permissions and expected version within the write transaction. Back up before upgrading. Restoring the database cannot undo changes made at a provider.

## Shared photos

Schema 16 stores a household collection in `household_photos`. Photos and previews are included in the normal private SQLite backup and restore. They are not static assets. The browser resizes supported local images (24 MiB and 50 megapixels maximum) before sending a JPEG of at most 1 MiB. A bounded server decoder checks dimensions (1920 pixels per edge), re-encodes without source metadata and creates a preview of at most 64 KiB. Only signed-in members may change the collection. Deletion and restore use revision checks; permanent removal requires a current deleted entry. Up to 100 entries and 40 MiB of image bytes including trash are admitted atomically. Allow additional space for SQLite overhead, journals, migration snapshots and simultaneous backup and restore copies. Permanent deletion does not erase older backups.

## Personal iCloud subscriptions

Schema 17 stores the optional Family login association, independently staged personal secret references and revision-checked calendar selections. Up to 23 local and selected personal calendars combined, plus the connected Family slot. The Family secret stays active when its personal link is removed. Replacing the Family login detaches dependent selections. Independent personal logins retire through the existing cleanup queue. Back up database and secret-store configuration together.

Personal projections use a separate in-memory cache of up to 48 source/range entries, 1 MiB each, refreshed on demand after five minutes. Visibility is checked before projection assembly. Never downgrade an upgraded database in place.

## Upgrade and backup behavior

Provision an unused database path explicitly. Opening an existing installation never creates a missing file or initializes an empty one. The caller may supply a separate backup root; otherwise the adapter uses `backups/` alongside the database. The [bootstrap configuration](bootstrap.md) accepts `storage.backups`; the server does not yet open the database.

Startup validates `user_version` and each recorded SQL script. A current database needs no upgrade backup. Before applying pending migrations, the writer takes a SQLite `BEGIN IMMEDIATE` transaction. A separate reader copies the committed state, including WAL contents, through SQLite's backup API. This is not a raw copy of a live database file.

The adapter reopens the standalone copy and checks integrity and foreign keys. It publishes successful copies in `automatic/` as `upgrade-<20-digit Unix timestamp in nanoseconds>.sqlite3`. This filename pattern is reserved; use other names for live files, restore destinations and manual snapshots. Keep the new snapshot and the four newest prior automatic snapshots. Manual snapshots are separate and have no automatic expiry. Failure to create, verify, publish or rotate a required backup blocks the upgrade. Investigate leftover `.partial` files with the service stopped; do not treat them as verified backups. If a migration fails, the entire pending batch rolls back, including version and history changes. A verified backup may remain after a failed upgrade.

Upgrade snapshots are not scheduled disaster recovery. Keep independent protected backups outside the host's failure domain. Treat copies as private data, including credential records and session state. Back up the secret manager and its required configuration separately. Never put database files or backups in source control, images, telemetry or CI artifacts.

## Restore and rollback

1. Stop the service and preserve the current database directory intact, including sidecars. Confirm the snapshot belongs to this installation and that compatible application and secret-manager state are available.
2. Restore through the adapter to an **unused path in a fresh private directory**. Existing destinations are refused. The adapter checks the saved schema history and verifies the copied database. Restore itself does not run upgrades or switch the running service.
3. Test the restored copy in isolation using a compatible release. Check expected initialization, permissions and data, reconcile any secret references and address credentials or sessions revoked since the snapshot. Account for lost writes before authorizing a cutover.
4. Select the restored directory explicitly, start one server and verify readiness and persistence. Preserve the prior state until recovery is confirmed. Do not mix sidecars from different copies.

There is no automatic restore or schema downgrade. Reverting the executable alone is safe only when the prior release accepts the saved schema and configuration. An older binary that rejects the schema requires a compatible release or an explicit recovery decision.
