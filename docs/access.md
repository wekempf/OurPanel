# Setup and access protection

This is the design for [D06](christmas-release.md#d06--setup-and-access-protection), not a description of protection in the current server. Keep unfinished behavior gated. Do not expose a deployment or enable private data on the assumption that a release toggle enforces access control.

## Listeners and trust

The optional executable-adjacent [`bootstrap.toml`](bootstrap.md) defines infrastructure, not household settings: database location, optional [backup root](storage.md), listener bindings, transport, certificate and key paths, trusted proxy boundaries and an optional setup-code file. Without it, default to loopback and retain the explicit `OURPANEL_LISTEN` override. With the file present, reject a simultaneous `OURPANEL_LISTEN` rather than merging sources. Omit the remote listener to disable it. Resolve relative paths against the file's directory. Restart to apply configuration changes except certificate renewal. Reject invalid configuration with redacted diagnostics before serving requests. The setup UI owns installation addresses, authentication policy and accounts.

Use the same configuration format for a standalone executable and an OCI container. Paths and bind addresses refer to the process's filesystem and network namespace. Container deployments supply mounts and host port mappings separately. Binding a wildcard inside a container exposes that port to peers on every attached network, even if the host never publishes it. Isolate untrusted peers from the LAN listener.

Distinguish LAN and remote access by the listener accepting the connection, never by a client IP, hostname, forwarded header or viewport. Keep the LAN listener off public routes and tunnels. Only the remote listener may serve an external deployment. The initial release installation remains LAN-only.

| Transport | Requirements |
| --- | --- |
| HTTP | LAN only. Allow non-sensitive setup guidance and anonymous household use after initialization. No credentials, enrollment, account sessions or administration. Prefer HTTPS even here: HTTP exposes displayed content and interactions to the network. |
| Native HTTPS | Operator-provided certificate chain and key. No automatic fallback to HTTP. |
| Trusted proxy | Accept connections only from explicitly trusted peers on a protected backend path. Require evidence of original HTTPS from a proxy that overwrites forwarding headers. Reject missing, contradictory or untrusted metadata. |

In `trusted_proxy` mode, require a nonempty `trusted_proxies` list of individual IP addresses or CIDR networks. Match the immediate socket peer, never a forwarded client address. Trust a subnet only when every peer in it is authorized to proxy requests. Require the proxy to replace client forwarding headers with a single `X-Forwarded-Proto: https` and a single `X-Forwarded-Host` matching an authorized authority. Reject missing, ambiguous or contradictory forwarding information.

Validate the effective host and origin against configured addresses. Ignore forwarding headers outside trusted-proxy mode. Keep transport trust independent of the listener's access policy. Direct-origin requests cannot bypass either check. Before initialization, use the listener's `bootstrap_origins` allowlist. If omitted on loopback, allow only localhost and loopback addresses with the actual listener scheme and port. Require explicit origins for non-loopback setup. Match scheme, hostname and effective port exactly; use the browser-facing origin, which may differ from the container binding. Never derive an allowed origin from request headers. After initialization only the UI-managed installation origins grant access; bootstrap entries are not a fallback.

Use `axum-server` 0.9.2 with Rustls 0.23.49 and Tokio Rustls 0.26.6 for native TLS. Bound handshakes, request startup and shutdown. Periodically check for changed files. Validate a candidate's chain, validity, configured hostnames and key pairing before atomically publishing that same candidate for new connections. Keep established connections open. On failed renewal retain the last good configuration, report safe diagnostics and warn before expiry. Never serve plaintext as recovery. Certificate issuance and renewal remain external. Validate the server certificate against the operating system trust store by default. An explicit per-listener `trusted_ca` PEM bundle replaces rather than supplements system roots. Reject empty or invalid explicit bundles without fallback. Supply public trust roots in the OCI image and mount private CA bundles read-only. Clients must independently trust the issuer; OurPanel never installs client trust. Configure TLS operations only in the optional `[tls]` section of `bootstrap.toml`, never through the application UI. `reload_interval` defaults to `"5m"` and `expiration_warning` to `"30d"` across native HTTPS listeners. Changing these settings requires a restart; renewing certificate, key or explicit CA bundle files does not.

Keep the five-second handshake timeout and urgent (seven days) and critical (24 hours) expiry thresholds fixed. Report the highest applicable severity without repeating warnings on every check. Retry more frequently after a failed reload or expiry. Refuse new handshakes on an expired certificate while continuing to monitor for valid replacements; recover without restarting or downgrading to HTTP.

### Interim listener protection (D06c)

Until server-side authentication and authorization are implemented and enabled, serve the synthetic dashboard only on the LAN listener, subject to the application shell release decision. On the optional remote listener permit only liveness at `/health`; return `503 Service Unavailable` for otherwise valid application requests, including assets and data routes. Enforce listener transport, authority and proxy checks before routing on both listeners. Neither listener may serve private application data during this phase. Remove the temporary remote restriction only when the protected routes enforce the full access policy.

## First claim

1. While uninitialized, serve only bootstrap functions and operational liveness. Start setup on the LAN listener. Recommend completing setup before external exposure: without a setup code, the first eligible LAN visitor can claim the installation. Operators may require a setup code from a mounted secret file. Never accept that code over HTTP.
2. Configure local and external addresses as applicable, a canonical authentication origin, policy and first administrator. Require a trusted HTTPS endpoint to finish. For an HTTP start, allow only non-sensitive steps; continue via a short-lived, single-use handoff to HTTPS with independent host confirmation. A link or QR code shown over HTTP must not itself authorize enrollment. The remote listener cannot start a claim. Resolve the handoff and confirmation protocol before D06h.
3. Expire incomplete attempts. Commit the winning administrator, usable credentials, policy and initialization state atomically. Reject concurrent losers. Close initial setup permanently on success. Database, migration and secret-manager failures never reopen it. Recovery is separate from setup.

## Access and identity

| Capability | Anonymous LAN | Signed-in member or administrator | Elevated administrator |
| --- | --- | --- | --- |
| Read household calendar, use shared Whiteboard, change device appearance | Yes | Yes | Yes |
| Manage own profile, credentials and sessions | No | Yes | Yes |
| Manage users, invitations, installation policy, integrations and calendar connections | No | No | Yes |

Remote household access always requires sign-in. Allow only the necessary unauthenticated entry points such as sign-in and authorized enrollment, not household data. Model explicit permissions separately from the Member and Administrator roles. Check them at each server operation, including reads and direct requests. Custom roles and personalized views are later work.

Every login starts in ordinary mode. Put **My Account** beside the device **Settings** gear as specified in [account identity](plan.md#account-identity-and-profile-pictures). Show **Administration** in main navigation only to users with that role. Selecting it requires fresh authentication unless elevation remains valid. Provide an explicit exit and an elevation indicator.

Use independent, built-in-styled documents for setup, sign-in, enrollment, recovery, My Account, Settings and Administration. They may use HTMX internally but must not inherit the dashboard document's custom stylesheet. Preserve day/night mode. Appearance may show static package previews; custom styling applies on the dashboard. No theme-supplied JavaScript. Preserve pending Whiteboard work across document boundaries; do not replace enhanced navigation with a destructive reload before preservation is in place. Coordinate this with D08 without making D06 depend on D08.

### Users and recovery

Each account has a permanent UUID v4 stored as 16 bytes in SQLite. Credentials, sessions and ownership refer to this identifier, so renaming an account does not change those associations. Where a URL needs an account identifier, encode the same bytes as 22 unpadded Base64url characters. An identifier never grants access. Invitations and recovery use separate single-use tokens.

Usernames are unique ignoring ASCII case and contain 1–32 ASCII letters, digits, periods, hyphens or underscores. Display names contain 1–80 Unicode scalar values, may include spaces and accents, and need not be unique. Reject whitespace-only names and control characters.

Invited and disabled accounts reserve their usernames. An expired invitation link does not release the name; an administrator can resend the invitation or cancel it to remove the pending account. Renaming or permanently deleting an account releases the old username immediately. Reusing a name never transfers the former owner's identity, access or data.

- After setup, only an elevated administrator can invite someone. Supply username, display name and role; require explicit confirmation for administrator invitations. Offer a revocable, single-use link and QR code with a 24-hour lifetime. Enroll over HTTPS without public registration, email infrastructure or temporary passwords.
- Persist three states: invited, active and disabled. Only active users may sign in. A credential reset returns an active account to invited and must not remove the last active administrator. Permanent deletion removes the account row rather than adding a fourth state.
- Disablement blocks authentication and revokes sessions but preserves credentials and preferences for reactivation. Promotion and demotion invalidate existing elevation immediately. Never disable, delete or demote the last active administrator. The same rule permits self-demotion, self-disablement or self-deletion only when another active administrator remains. Invited and disabled administrators do not count. Evaluate the domain rule against current account state inside the same immediate SQLite transaction as the change, so concurrent requests cannot remove the last active administrator.
- Permanent deletion requires explicit confirmation and fresh administrative authentication. Remove credentials, sessions, avatar and personal preferences; preserve shared content. Prevent outstanding invitations or reset links from restoring deleted access.
- An elevated administrator can reset another account, including another administrator. Invalidate prior credentials and sessions and issue a single-use, 24-hour re-enrollment invitation. Preserve identity, preferences and shared data. If no administrator can sign in, require explicit host authorization for temporary administrator recovery. Define the host command and scope of invalidation before D06j. Never disclose old secrets or leave a permanent reset endpoint open.

## Authentication methods

Offer passwords only, passkeys only, or both. In mixed mode either method suffices; recommend passkeys and allow the user to choose one or both. Do not silently downgrade policy. Every active account must retain at least one permitted method. Reject policy changes or removals that would lock out users; explicit reset enters re-enrollment instead.

### Passkeys

Use `webauthn-rs` 0.6.3. Configure one installation-specific RP ID, a canonical HTTPS authentication origin and an explicit list of additional compatible HTTPS origins before enrollment. Incompatible LAN addresses can use the anonymous dashboard and open the canonical address for sign-in. Never transfer a secure session to HTTP or an unrelated origin. Document hostname changes and when re-enrollment is required.

Use stable opaque user handles, multiple labeled credentials per account, individual revocation, user verification and short-lived, single-use server-side challenges bound to the intended operation. Store public credential records and update verified credential state in SQLite. Support username-first sign-in and offer username-free selection where supported. Confirm the discoverable-credential flow against the library's supported APIs before D06g. Simulated backup flags do not establish interoperability with real synchronized credential managers.

### Passwords

- Default to an eight-character minimum, configurable upward, with a 128-character maximum. Allow spaces, Unicode, paste and password managers. Offer visibility controls. No routine expiry or history. Advanced switches for uppercase, lowercase, numbers and special characters default off. Local common-password rejection defaults on. Apply changes on creation or change, not retroactively. Decide Unicode counting, blocklist source and licensing before D06f.
- Use RustCrypto `argon2` 0.6.0, Argon2id v19, 64 MiB, three iterations, four lanes, 32-byte output and a fresh random salt per verifier. Store PHC verifiers in SQLite, not OpenBao. Bound stored parameters before verification and upgrade outdated verifiers after successful authentication. Never send password-derived data to external services.
- Admit at most two concurrent hashing operations across all flows. Bound waiting, keep blocking work off the async executor and hold capacity until work finishes even if a request is canceled. Do not hold database transactions during hashing.
- Throttle password failures by account and source, returning generic failures without exposing account existence. Failures 1–3 introduce no delay; after failures 4, 5, 6, 7 and 8+ wait 30 seconds, 1 minute, 2 minutes, 5 minutes and 15 minutes respectively. Recover automatically without permanent lockouts. Preserve passkey access and existing sessions. Define accounting windows, reset behavior and trusted source attribution before D06f.

## Sessions and activity

Use random opaque session identifiers in `Secure`, `HttpOnly`, `SameSite=Lax` cookies; persist only token hashes and session metadata in SQLite. Rotate identifiers on authentication and privilege transitions. Ordinary sessions survive restart, expire after 90 days of inactivity and support individual device revocation and sign-out everywhere. On expiry, return LAN users to anonymous access and conceal remote household data until sign-in; preserve pending work without exposing it to a different user.

| Authorization | Lifetime and renewal |
| --- | --- |
| Personal account reauthentication | Five minutes after fresh authentication. Required to add or remove credentials, set or change passwords or revoke other sessions. Not required to view credential labels, change display name/preferences or sign out locally. Does not grant administration. |
| Administrative elevation | Two minutes of administrative inactivity by default. Retain across navigation until expiry, explicit exit, revocation or server restart. Only deliberate administrative interactions renew it. Make the timeout configurable, including zero to end elevation on leaving Administration. Confirm the upper limit (proposed 15 minutes) and the in-page idle bound for zero before D06e. Ordinary login remains valid after elevation ends. |

Direct input, navigation, drawing and manual refresh renew ordinary activity. Coalesce database updates. Background requests, automatic synchronization, clock ticks and theme changes do not renew sessions. Distinguish inactivity for security from the shorter [display animation timer](plan.md#weather-and-idle-display).

### External presence (post-Christmas)

Plan for a device-scoped, authenticated, idempotent presence update from an automation platform such as Home Assistant. Keep sensors outside OurPanel. Report present or absent on transitions and automation startup; renew presence while occupied. Bound presence by a lease (proposed five minutes, renewed every two). Expiry or server restart means unknown. While present suspend ordinary inactivity expiry for that device; absence starts the countdown and unknown falls back to direct activity. Neither presence nor its loss authenticates a user, renews elevation or affects unrelated devices. Use revocable, narrowly scoped integration tokens, not browser sessions.

## Browser request protection

Require CSRF tokens for browser state changes including anonymous LAN mutations. Supply them to forms, HTMX and handwritten modules. Validate request origins against the installation allowlist, including scheme and port. Keep GET free of mutations. Cookies are additional protection, not a substitute for origin and CSRF validation. Apply input limits, server-side authorization and redacted diagnostics. Never include credentials, invitation secrets, session tokens or private payloads in logs or test artifacts.

## Secure development and testing

D06a provides isolated loopback HTTPS, separate listener and proxy simulations and synthetic data, independent of production configuration. Generate disposable test certificates with `rcgen` 0.14.12. Give Chromium a private NSS database via `certutil` and an isolated browser environment. Test trusted, untrusted and wrong-host certificates without bypass flags. Use Playwright virtual authenticators for registration and assertions; D06g adds real server verification. Keep browser and infrastructure dependencies out of fast unit tests.

Use pinned `mkcert` 1.4.4 for interactive development only. Installing a local trust root requires explicit operator action. Never modify host trust during automated tests. Keep keys, profiles and temporary trust databases out of Git and artifacts and clean them up on failure as well as success. Test real mobile passkey providers, kiosk persistence and deployment trust separately.
