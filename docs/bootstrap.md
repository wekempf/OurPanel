# Configuring listeners

The server can run without a configuration file. For explicitly configured listeners, put a UTF-8 `bootstrap.toml` beside the executable. Use the same file format on a standalone host and in a container. Resolve paths relative to the executable directory, not the current working directory. Restart after edits. Certificate material is the only exception.

For a household installation use the [LAN-only runbook](hardware/installation.md). **The dashboard is readable by every client on its trusted network.** Without `[storage]`, LAN serves the anonymous synthetic preview when enabled. With `[storage]`, the server requires an explicitly provisioned installation and browser-facing HTTPS. When the shell is enabled, the LAN address opens the first-run wizard before serving Today. The remote listener defaults to liveness only. Keep the preview private.

## Remote household access

After setup, optionally configure `[remote]` at a separate HTTPS socket with the **same canonical origin** and trusted certificate as `[lan]`. For example, copy the native HTTPS listener settings under `[remote]`, change `listen` to `127.0.0.1:4443` on a bare host and point the external connector only to that socket. For containers, bind the internal socket separately and publish that port only on host loopback. Preserve the original Host and HTTPS scheme, verify the certificate against the canonical name, and bypass intermediary caching. Use private DNS for the LAN path. Never publish the LAN listener, vault, setup or administration. A TLS-terminating connector can see household data; treat it as trusted infrastructure. The peer address may be shared for password throttling.

Enable `remote_access` and `application_shell` explicitly in `[release]` and retain other desired flags. Test the [remote boundary](access.md#listeners-and-trust) before routing traffic. An unauthenticated `/` should redirect to `/account`; `/album`, `/calendar/window` and `/tasks/data` must not return private data, and `/whiteboard` and `/setup` must be absent. Test again on a separate network. Disconnect the connector first to withdraw public access. The release flag alone does not create a listener, DNS record or tunnel.

## Start locally

1. With no file or environment override, run `mise run run` and open `http://127.0.0.1:3000/health`. Expect `ok` (HTTP liveness only).
2. For a file-based configuration, copy [standalone.toml](../deploy/bootstrap/standalone.toml) as `bootstrap.toml` next to the executable (`target/debug/` for a normal debug build). Remove `OURPANEL_LISTEN` from the environment. Run again. The example keeps only a loopback HTTP listener.
3. For HTTPS, change the transport to `https`, set the certificate and key paths, and list the exact browser origins covered by the certificate. The [container example](../deploy/bootstrap/container.toml) shows the fields. Use a trusted issuer and check the returned certificate from an actual client. Do not disable certificate validation.

With no file, `OURPANEL_LISTEN` still selects the legacy synthetic HTTP binding, including the development Compose stack's wildcard bind. Loopback checks use the actual bound port. The legacy non-loopback override is not a setup or deployment mode: it has no configured host allowlist. A present file and an environment override conflict, even if their values agree. Invalid input, unreadable files, dangling links, unknown fields and files larger than 64 KiB fail startup. No application requests are served until all configured listeners and certificates are ready.

## Listener fields

`[lan]` is required in the file. Omitting `[remote]` disables the second listener. Both require a numeric `listen` IP and port (`[::1]:3000` for IPv6; port `0` requests an assigned port) and a `transport`:

| Transport | Required additional fields | Behavior |
| --- | --- | --- |
| `http` | None | LAN only. Direct HTTP, never credential transport. |
| `https` | `certificate`, `private_key` | Native TLS. Optional `trusted_ca` replaces system roots. |
| `trusted_proxy` | `trusted_proxies` | Private HTTP backend; a trusted reverse proxy must terminate browser HTTPS. |

- `bootstrap_origins` is a nonempty array of exact browser-facing origins. Include the scheme and any nondefault port, not paths, wildcards, credentials or queries. Use canonical IP addresses or ASCII DNS names. On loopback, omission permits `localhost` and the bound loopback IP with the actual port; native TLS must cover both names unless an explicit list narrows them. Other bindings require an explicit list. Use `https` origins for both TLS and proxy modes.
- Check the effective host and port on every request, including `/health`. A supplied `Origin` must match the request's effective origin. Missing or ambiguous authority and invalid forwarding evidence are rejected. Direct listeners ignore forwarding headers. Liveness probes must use an allowed authority. After first-run setup, installed application routes also require the saved household origin.
- On a proxy listener, allow only immediate peers in `trusted_proxies`, using literal IPs or network CIDRs with no host bits set. Unrestricted `/0` ranges are invalid. Never trust a shared bridge subnet by default. If NAT makes unrelated clients look like the proxy, isolate the backend network before using this mode.
- Configure the proxy to discard client forwarding metadata, send a single `X-Forwarded-Proto: https` and a single `X-Forwarded-Host` containing the original authority including any nondefault port. The backend `Host` can differ. Omit `Forwarded`; if `X-Forwarded-Port` is set it must agree. Request targets must use origin form (`/path`). For password throttling, replace rather than append `X-Forwarded-For` with a single client IP (no port or list). A missing or ambiguous IP leaves password authentication unavailable, not other login methods. The forwarded client address is not evidence of proxy trust.

## Optional weather

Weather is **off without a location**. For a private, noncommercial installation, review [Open-Meteo's terms](https://open-meteo.com/en/terms) and [attribution requirements](https://open-meteo.com/en/licence) before enabling. The server contacts `api.open-meteo.com` over HTTPS. That service sees the server's outbound IP and coordinates rounded to one decimal place. Use the approximate center of a nearby town, not a street address. No browser location permission, external scripts, API key or direct browser request to the provider is needed. Do not commit your coordinates.

In the installed server's private `bootstrap.toml` add the following section, replacing the synthetic decimal coordinates. Choose `metric` (°C, km/h) or `imperial` (°F, mph). Restart after edits.

```toml
[weather]
latitude = 0.0
longitude = 0.0
units = "metric"
```

If using `toggles.toml`, enable **both** `application_shell` and `weather` in its `[release]` table. Omit `[weather]` from bootstrap or disable the release toggle to stop all weather requests on restart. The ordinary preview never contacts a weather service. Installed clients see only conditions and time, not the configured coordinates. The server checks every 15 minutes and keeps the most recent reading in memory. A failed check or a reading 45 minutes old shows an out-of-date warning; after three hours or a restart without a successful check it shows unavailable. Calendar and drawing do not depend on weather.

## Native certificates

Supply a PEM chain with the leaf first and its intermediates, and one matching unencrypted PEM private key. Keep private keys out of source control and restrict access to the service identity. Use system trust roots or supply the listener's `trusted_ca` PEM bundle. Each input must be a regular file no larger than 4 MiB. The server verifies the chain, time validity and every configured hostname/IP before accepting it. Clients still need their own trust configuration. Use managed certificates or the [optional local CA](#optional-local-ca). OurPanel never changes client trust.

The optional file-only `[tls]` section applies to native listeners. Values are positive whole numbers followed by `s`, `m`, `h` or `d`:

| Setting | Default | Maximum |
| --- | --- | --- |
| `reload_interval` | `"5m"` | `"1d"` |
| `expiration_warning` | `"30d"` | `"365d"` |

The server revalidates material periodically and atomically switches new handshakes to a changed, verified chain. A failed update leaves the last working configuration in place; retries run at half the interval, bounded to 1–30 seconds. Expiry blocks new handshakes, not existing connections. A valid replacement restores service without restarting. Handshakes have a five-second limit. Configured listeners limit the wait for the initial request to ten seconds and share a ten-second graceful shutdown deadline.

Monitor stderr or the `ourpanel.tls.*` OpenTelemetry events. Warnings escalate at seven days (`urgent`), 24 hours (`critical`) and expiry regardless of the configurable early warning. A repeated state does not emit an alert on every check. For `reload_failed`, check service permissions, PEM formatting, key pairing, chain, trust roots, time and configured names. `renewed` indicates activation of a new chain; `recovered` indicates successful validation after a failure with no chain change.

## Provision an installation

Configure an HTTPS LAN listener or a trusted HTTPS proxy, with explicit `bootstrap_origins`. Add `[storage]` with a new `database` path. Prepare private writable directories first. Unset `OURPANEL_LISTEN`. Run `ourpanel init` once without exposing any ports. This creates the SQLite database, a random 32-byte `throttle.key` beside it (override with `[storage].throttle_key`) and finally the awaiting-setup marker. Existing files are never replaced. A failed command may leave incomplete files: inspect them offline and use fresh destinations rather than deleting an installation. Never run init to repair missing mounts.

For a container, use a one-shot invocation of the same executable and image with the same user, configuration and data mounts. Keep normal service stopped during provisioning. If the throttle key is lost, check the mount first. With the service stopped, `ourpanel replace-missing-throttle-key` exclusively creates a replacement and clears address and unknown-name delays without changing passwords or account delays. Protect the key separately from SQLite backups.

## Complete setup

Start the provisioned server without arguments. Open the intended LAN HTTPS address before anyone else can reach it. **The first successful claim wins.** For an optional extra check set `[setup].code_file` to a regular file containing a random secret (up to 4 KiB, trailing line endings ignored). Distribute it privately. A configured but unreadable or empty code blocks initial startup. After setup the file is no longer needed. The remote listener cannot claim an installation.

If two browsers finish setup together, only one creates an administrator. The other reports that setup is complete. If a request times out, reload the household address to check whether setup finished before trying again. If nobody you trust completed setup, isolate the installation and investigate before entering any more credentials. Do not delete the database or rerun `init` to reopen setup.

1. Verify the stable browser address. The current HTTPS origin becomes the household address. Keep that hostname and port in the configured listener allowlist. A different address will not inherit the session, credentials or local browser storage. The suggested passkey domain is the current hostname; override it only for a compatible parent domain under your control.
2. Choose passkeys, passwords or both. Either method suffices in mixed mode. If a domain or WebAuthn support is unavailable, choose passwords only. Never proceed through an invalid certificate warning.
3. Create the initial administrator with one permitted credential. A setup attempt lasts 15 minutes; a passkey challenge lasts five. After success, Today opens with an ordinary session and no connected calendar. A reload or restart cannot reopen setup. Select the account control beside Settings or open `/account` to sign out, sign in or manage personal credentials and devices. Administrators can confirm their identity again under **Administration** to manage users and sign-in rules. Use synthetic accounts during development.

To add someone, select **Invite someone**, choose a username, display name and role, then share the private link or show the QR code to that person. Use a signed-out browser on their own device with access to the same trusted LAN HTTPS address. A link works once for 24 hours. To withdraw access before enrollment, revoke the link; to send a new one, replace it. Deleting an invitation's account also releases its username. Never send a link through a public channel.

## Designate a LAN panel

Use the actual kiosk browser, not a second device. Sign in as an administrator, open **Settings → Administration · Household panels**, confirm administrator access and select **Use this device as a household panel**. Optionally name it. After signing out, anyone using this browser can use its Whiteboard. Do not designate a public or untrusted browser. A build without the persistent editor refuses drawing rather than accepting temporary marks.

Use a persistent browser profile, including a writable profile volume if the browser itself runs in a container. Allow cookies and IndexedDB. Never start the kiosk in private browsing or clear site data on exit. If persistent storage is unavailable the browser may evict data. Keep the same browser-facing HTTPS scheme, hostname and port: changing any of them can strand the original drawing. Changing the display's IP or the server's IP behind the same hostname does not move the board.

A board belongs to this profile. Server backups do not contain it. Another tab can view a snapshot but must wait for the editing tab to close before editing. Wait for save errors to clear before closing the browser. On a failure keep the tab open, check free space and storage permissions, then retry. Removing a panel registration hides access without wiping local data. Re-designating the same profile at the same origin can restore access if that data remains.

## Recover administrator access

If another administrator can sign in, ask them to reset the affected account. Otherwise use a private terminal on the installation host. Run `ourpanel recover-admin USERNAME` as the service identity, with the installed executable and bootstrap file. In a container use `podman exec -it CONTAINER /usr/local/bin/ourpanel recover-admin USERNAME` against the running service with its normal mounts. Access to this command and its database is equivalent to administrator access. Do not use a recorded terminal, job log, or shared shell session.

The command prints a single private HTTPS link to standard output for an existing active administrator only. Open it within 30 minutes in a signed-out browser that trusts the configured household address. Check the account shown and enroll one permitted credential. Running the command again replaces the link. Never paste the link in tickets, chat, or diagnostics. If exposed, replace it immediately and check the account and device list.

Issuing a link does not sign anyone out. Successful enrollment removes the account's old passwords, passkeys and sessions, consumes the link and signs in the recovering browser. Other accounts, household settings and browser drawings are untouched. Remove obsolete passkeys separately in the password manager. If the final response is lost, try the new credential before requesting a replacement link. Recovery does not repair damaged storage, missing keys or an untrusted certificate.

## Optional local CA

For a native HTTPS LAN listener with no existing certificates, configure `certificate`, `private_key` and `trusted_ca` at distinct unused paths. Instead of plain init, run `ourpanel init --local-ca /operator/signing.key`. The command-line path is relative to the operator's working directory unless absolute. Use an isolated operator-only directory, never mounted into the running service. The command creates a ten-year CA, a 90-day LAN certificate, and separate keys. Back up the signing key offline. The operator must retain the printed public CA SHA-256 fingerprint independently of the web service.

Give the service read-only access to the LAN certificate directory, not the signing key. Schedule `ourpanel renew-cert --local-ca /operator/signing.key` monthly with the operator mounts and write access to that directory. Run as an identity whose newly created owner-only files remain readable by the service (for example, the same container UID with the signing-key volume mounted only for this job). Renewal verifies the CA key and atomically replaces only the leaf certificate, reusing the server key. Monitor the job and replace the CA before it has less than 90 days left. Managed certificates and proxy installations skip these commands.

Transfer **only the public CA certificate** through a trusted channel. Compare its SHA-256 fingerprint with the operator's copy before granting trust. A trusted CA can authorize sites other than this application. Do not click through a browser warning to enter credentials.

- Windows: import into the current user's Trusted Root Certification Authorities.
- macOS: import into Keychain Access and set trust for SSL.
- Linux: follow the distribution's local trust-anchor instructions and check the browser's own certificate store.
- iOS/iPadOS: install the downloaded profile in Settings, then enable full trust under General → About → Certificate Trust Settings.
- Android: use Security settings → Install a certificate → CA certificate. Some apps and managed devices disallow user-added roots.

## Containers

The [container example](../deploy/bootstrap/container.toml) assumes a browser-facing LAN port of 443 mapped to container port 3443, plus an isolated proxy backend. Replace the example origins and peer address. This is a configuration example, not a production image or a verified hosting recipe.

- Mount `bootstrap.toml` read-only beside the executable. The development image uses `/usr/local/bin/ourpanel` and its Compose configuration already sets `OURPANEL_LISTEN`; remove the override before supplying a file. Do not mount over the entire binary directory.
- Mount the certificate **directory** read-only, not individual files, so renewal by atomic replacement is visible. Verify the non-root UID can traverse the directory and read the key, chain and CA bundle. Supply public system roots in the image if not using an explicit bundle.
- Bind host ports deliberately. `0.0.0.0` exposes a listener on every attached container network even without host publication. Isolate the anonymous LAN listener from external forwarding and untrusted peers; do not expose the proxy backend publicly. Use interface-specific binds or network controls as needed.
- The optional `[openbao]` table supplies a private HTTPS address, KV v2 mount and prefix, a token file and optionally a trusted CA bundle. See [OpenBao setup and rotation](openbao.md). Omit it when no calendar connection is needed.
- The optional `[storage]` table takes `database` and optionally `backups` and `throttle_key`; `[setup]` takes `code_file`, not the code itself, for browser setup. Plan [writable persistent data and backup directories](storage.md) separately from read-only secret mounts.
