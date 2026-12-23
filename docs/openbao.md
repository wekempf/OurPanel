# OpenBao for calendar credentials

The operator provisions and maintains OpenBao. Household administrators manage the calendar in OurPanel. OpenBao is not required for setup, sign-in or the Whiteboard. The calendar uses one KV v2 document containing the Apple Account and app-specific password per connection revision. SQLite stores the selected calendar's private name and URL, a revision and opaque UUID, never the credentials or service token. Protect both systems and their backups.

## Existing manager

1. Choose an isolated application prefix on an existing KV **v2** mount or enable a new KV v2 mount. Use a different prefix for each installation, including tests. Do not reuse it after resetting the database while a previous application can still run.
2. Provide a private HTTPS API endpoint with a valid certificate for the configured host. Allow the application to reach that listener, not the manager's cluster or administrative interfaces. Do not route through a redirect or an untrusted proxy.
3. Apply a narrowly scoped policy like the following, replacing the example `kv` mount and `ourpanel/calendar` prefix consistently. Use the operator's existing OpenBao administration workflow. OurPanel never needs to mount engines, list keys, change policies or retain a root token.

```hcl
path "kv/data/ourpanel/calendar/*" {
  capabilities = ["create", "update", "read"]
}
path "kv/metadata/ourpanel/calendar/*" {
  capabilities = ["delete"]
}
```

4. Issue a dedicated service token with only that policy. The operator or a managed agent renews or replaces it before expiry. Deliver it as an owner-readable file in a restricted directory, read-only to the application. Do not place the value in arguments, environment variables, TOML, shell history, images or logs. Restrict access to the application's runtime identity, including UID mapping for containers.
5. Add the optional table below to [bootstrap.toml](bootstrap.md). Paths are relative to the executable unless absolute. Mount the directory, not an individual replaceable file. A private CA bundle is optional when the endpoint uses system trust. The service token is read anew for each access. To rotate it, atomically rename a replacement in that directory, confirm access, then revoke the previous token. Configuration and CA changes require a restart. The token must be one nonempty visible ASCII line of at most 8 KiB, optionally ending in LF or CRLF. A missing or malformed file fails closed without using an old value.

```toml
[openbao]
address = "https://secrets.example.test:8200"
mount = "kv"
prefix = "ourpanel/calendar"
token_file = "/run/ourpanel-secrets/service-token"
trusted_ca = "/run/ourpanel-secrets/ca.pem"
```

## Dedicated instance

Deploy a separate supported OpenBao service or container with TLS, a persistent integrated storage directory owned by its runtime UID, a private service network, and a tested backup location. Pin the chosen release and verify its provenance before deployment. No development mode, shared application data volume or publicly published manager port. A single integrated-storage node needs a stable node ID, API and cluster addresses and persistent Raft state. It is not highly available.

1. From a trusted operator terminal with TLS verification enabled, check `bao status`. Initialize **only a confirmed new, empty manager** using `bao operator init` with a deliberate key-share and threshold plan. For example, three separately protected shares with a threshold of two. Secure the output immediately, outside application storage and backups. Do not record the terminal. Never initialize again to recover a sealed or missing volume.
2. Use `bao operator unseal` interactively with the required distinct shares. Do not pass shares on the command line. Establish normal operator authentication and recovery access, enable `bao secrets enable -path=kv kv-v2`, then follow the existing-manager procedure. Revoke the initial root token after verifying independent operator access. Keep no root token in the application.
3. Start OpenBao before OurPanel. With manual unseal, each manager restart requires threshold unseal before calendar credentials are available; assign someone to perform it. Existing managed auto-unseal can instead follow the manager's own recovery process. Restarting OurPanel must not initialize or unseal the manager.
4. Use the manager's supported Raft snapshots, for example `bao operator raft snapshot save` to a protected operator-only destination. Protect snapshots separately from unseal material. Test restoration on an isolated host with no access to the production prefix. Coordinate snapshots with [SQLite backups](storage.md); an older database may refer to a credential version that was subsequently destroyed. After restoration verify references, replace the service token and reconnect if needed. Do not replay a restored cleanup queue against a shared live manager.

## Connect the family calendar

Sign in as an administrator and open **Administration → Family calendar**. Enter an Apple Account email and an app-specific password, not the normal account password. Test and choose a calendar within five minutes. The test does not change the active connection. Save checks read access and stores the replacement only if the previous settings revision is still current. A successful save is not confirmation that Today has synchronized. Selecting another calendar can reuse the saved account without showing its credentials. If testing fails, check the account, connectivity and operator configuration, then start a new test.

## Replacement and removal

Validate the replacement against the provider first. Reserve a fresh UUID in SQLite, create the new secret with `cas=0`, read it back, then activate the selection only if its original revision is still current. Never hold a database transaction during network I/O. A failed or interrupted replacement leaves the old selection intact. An uncommitted candidate becomes eligible for cleanup after one hour; an old selection is queued atomically on replacement or disconnect. Only retired entries can be deleted. KV metadata deletion permanently removes all versions for that UUID. Retry cleanup after an outage; a failed cleanup does not roll back the current connection.

Disconnect removes the local selection. It is **not** revocation at Apple. To invalidate an exposed password, revoke it at Apple as well. For a sealed manager, missing token, expired certificate, denied policy or unavailable network, restore operator access rather than repeating household setup. Never paste raw provider errors, secret values, URLs or manager responses into diagnostics.
