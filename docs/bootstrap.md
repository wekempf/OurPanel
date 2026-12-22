# Configuring listeners

The server can run without a configuration file. For explicitly configured listeners, put a UTF-8 `bootstrap.toml` beside the executable. Use the same file format on a standalone host and in a container. Resolve paths relative to the executable directory, not the current working directory. Restart after edits. Certificate material is the only exception.

**This is not a protected household deployment yet.** The LAN listener serves the anonymous synthetic preview when the application shell is enabled. The remote listener serves liveness only; valid requests to application routes return `503`. Setup, credentials and persistent household data are not enabled. Keep the preview private.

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
- Check the effective host and port on every request, including `/health`. A supplied `Origin` must match the request's effective origin. Missing or ambiguous authority and invalid forwarding evidence are rejected. Direct listeners ignore forwarding headers. Liveness probes must use an allowed authority. After first-run setup is implemented, the installation's saved origins will supersede these bootstrap entries.
- On a proxy listener, allow only immediate peers in `trusted_proxies`, using literal IPs or network CIDRs with no host bits set. Unrestricted `/0` ranges are invalid. Never trust a shared bridge subnet by default. If NAT makes unrelated clients look like the proxy, isolate the backend network before using this mode.
- Configure the proxy to discard client forwarding metadata, send a single `X-Forwarded-Proto: https` and a single `X-Forwarded-Host` containing the original authority including any nondefault port. The backend `Host` can differ. Omit `Forwarded`; if `X-Forwarded-Port` is set it must agree. Request targets must use origin form (`/path`). For password throttling, replace rather than append `X-Forwarded-For` with a single client IP (no port or list). A missing or ambiguous IP leaves password authentication unavailable, not other login methods. The forwarded client address is not evidence of proxy trust.

## Native certificates

Supply a PEM chain with the leaf first and its intermediates, and one matching unencrypted PEM private key. Keep private keys out of source control and restrict access to the service identity. Use system trust roots or supply the listener's `trusted_ca` PEM bundle. Each input must be a regular file no larger than 4 MiB. The server verifies the chain, time validity and every configured hostname/IP before accepting it. Clients still need their own trust configuration. OurPanel neither issues certificates nor installs trust.

The optional file-only `[tls]` section applies to native listeners. Values are positive whole numbers followed by `s`, `m`, `h` or `d`:

| Setting | Default | Maximum |
| --- | --- | --- |
| `reload_interval` | `"5m"` | `"1d"` |
| `expiration_warning` | `"30d"` | `"365d"` |

The server revalidates material periodically and atomically switches new handshakes to a changed, verified chain. A failed update leaves the last working configuration in place; retries run at half the interval, bounded to 1–30 seconds. Expiry blocks new handshakes, not existing connections. A valid replacement restores service without restarting. Handshakes have a five-second limit. Configured listeners limit the wait for the initial request to ten seconds and share a ten-second graceful shutdown deadline.

Monitor stderr or the `ourpanel.tls.*` OpenTelemetry events. Warnings escalate at seven days (`urgent`), 24 hours (`critical`) and expiry regardless of the configurable early warning. A repeated state does not emit an alert on every check. For `reload_failed`, check service permissions, PEM formatting, key pairing, chain, trust roots, time and configured names. `renewed` indicates activation of a new chain; `recovered` indicates successful validation after a failure with no chain change.

## Containers

The [container example](../deploy/bootstrap/container.toml) assumes a browser-facing LAN port of 443 mapped to container port 3443, plus an isolated proxy backend. Replace the example origins and peer address. This is a configuration example, not a production image or a verified hosting recipe.

- Mount `bootstrap.toml` read-only beside the executable. The development image uses `/usr/local/bin/ourpanel` and its Compose configuration already sets `OURPANEL_LISTEN`; remove the override before supplying a file. Do not mount over the entire binary directory.
- Mount the certificate **directory** read-only, not individual files, so renewal by atomic replacement is visible. Verify the non-root UID can traverse the directory and read the key, chain and CA bundle. Supply public system roots in the image if not using an explicit bundle.
- Bind host ports deliberately. `0.0.0.0` exposes a listener on every attached container network even without host publication. Isolate the anonymous LAN listener from external forwarding and untrusted peers; do not expose the proxy backend publicly. Use interface-specific binds or network controls as needed.
- The optional `[storage]` table takes `database` and optionally `backups`; `[setup]` takes `code_file`, not the code itself. These paths are parsed and resolved only. No database is opened or setup code read in this phase. Plan [writable persistent data and backup directories](storage.md) separately from read-only secret mounts.
