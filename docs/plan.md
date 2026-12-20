# OurPanel implementation plan

OurPanel is a self-hosted family dashboard for a wall-mounted touchscreen browser. Use **OurPanel** in prose and `ourpanel` for package, executable, repository and image identifiers.

**Status:** the runnable HTTP/template foundation has passed hosted CI. A release decision gates the touch shell, its synthetic Today calendar, temporary local Whiteboard and embedded assets. The [local development stack](development.md#local-development-stack) includes the application, Collector and Aspire Dashboard. Live calendar synchronization, shared drawing persistence, setup and production deployment tooling remain planned. The exploratory skill and command wrapper exist; browser runtime validation is pending. See [development.md](development.md) for the current executable and [christmas-release.md](christmas-release.md) for progress.

## Product scope

### Christmas release

Deliver two usable pages for in-home dashboards:

- **Today:** a full, read-only family iCloud calendar with Month, Week and Day views.
- **Whiteboard:** one shared persistent drawing surface, restored after navigation and service restart.

Include three scheduled custom themes: Christmas in December, New Year’s in January and a personalized birthday theme on a configured annual date. All three are required for release, including day and night appearances.

Include first-run setup, protected calendar connection settings, passkey-capable administration, kiosk operation and recovery from ordinary service/network failures. The release targets home-network access. Existing calendar applications continue to serve phones.

Portrait is the Christmas acceptance baseline. Start responsive checks with the browser harness and develop both layouts as Today and Whiteboard gain real content. Full landscape support across the in-home application is a Christmas stretch goal, not a release blocker. Carry any incomplete landscape work into the next milestone.

### Subsequent releases

Extend the same application with personal mobile access, additional calendar sources and editing, tasks/chores, lists, richer shopping lists, meal planning, weather, photos and idle display. Small-screen layout work does not enable remote access or change the trust model. Detailed behavior will be specified before those features are implemented.

These first-party features run in process. Optional specialized integrations, including a Protect camera view, can use out-of-process HTML-island extensions. The core owns layout, navigation, access policy and routing; an extension owns its domain behavior, persistence and external access. The extension protocol is a later deliverable.

Mobile access will distinguish personal browsers from enrolled in-home dashboards using explicit authenticated identities and capabilities. Screen size, source IP and hostname alone do not establish trust.

### Installable web app

Plan Progressive Web App (PWA) installation on phones and tablets independently of remote access. An installation must work over trusted HTTPS on the home network without a public endpoint. Installing the app grants no additional access and does not enroll the device as a dashboard.

- Provide a web app manifest, local icons and platform-specific installation instructions. Verify installation and relaunch from the home screen on iOS and Android.
- Request `standalone` display mode. Keep controls clear of system bars, cutouts and gesture areas. Preserve ordinary browser use and the separate wall-panel kiosk configuration.
- Expanding the calendar hides OurPanel’s header, navigation and other widgets within the available viewport. Do not request browser fullscreen. Restoring the dashboard preserves the calendar view, selected date and scroll position.

Installation does not imply offline support. The app still needs the server and network. Offline access and persistent caching of private content require a separate decision.

## Hardware and hosting requirements

The display client needs a maintained browser with canvas/Pointer Events support, suitable input, reliable power and network access to the application server. A touchscreen is the primary wall-display interaction. Minimum resource and resolution requirements will be established through testing, not assumed from one device.

The host needs a compatible executable or OCI image, writable persistent storage, access to the secret manager and outbound connectivity for configured integrations. Hosting is independent of any particular hypervisor, NAS or container runtime. Keep supporting-service resources separate from application requirements.

See the community-maintained [hardware and hosting guide](hardware.md) for device configurations, hosting options and PR contribution instructions. Reports distinguish planned setups from tested compatibility.

Support rotation, window resizing and split-screen use without a reload or orientation lock. Use available viewport and component dimensions rather than physical device orientation. Support mixed inputs such as a touchscreen with a keyboard and mouse.

## Architecture

### Package and module boundaries

Use one Rust package with:

- **Domain:** validated values, algebraic state models and pure functions.
- **Application:** use-case orchestration, effect sequencing and explicit decisions.
- **Adapters:** HTTP, storage, calendar integration, secret management and other external mechanisms.
- **Telemetry:** strongly typed observability operations and their implementation.

Use Tokio, Axum and server-rendered Askama templates. Use HTMX where it simplifies interaction and small TypeScript modules compiled to browser JavaScript where direct client interaction is necessary. Serve assets locally.

Follow ports and adapters without adding abstractions that have no immediate purpose. Keep adapter/library-specific types out of domain APIs.

### Application shell and themes

Today (`/`) is a dashboard, not just a calendar. Leave room for a larger page-specific clock and weather panel later without duplicating information in the compact shared header. Whiteboard (`/whiteboard`) hosts the local drawing surface. The header and navigation persist across enhanced navigation. Keep document links usable without JavaScript. The default shell currently uses bottom navigation. Its adaptive layout will keep navigation at the bottom in portrait and move it to a left rail in landscape to preserve vertical space.

Treat theme identity, day/night choice and orientation as independent. Let themes override layout, typography and background imagery for any combination without requiring four complete designs. Use viewport media queries for the shell and container queries where individual components need to adapt. A short landscape phone and a large landscape dashboard need not use the same content density. Changes in layout must preserve the active page, focus, form values and unsaved drawings.

The [default theme](themes.md) uses native CSS grid, component typography variables, local fonts and a separate background layer. HTMX swaps the page region; native transitions reveal the image and wordmark without delaying the request. Respect reduced motion. Vite and TypeScript run during development and compilation only. The built-in theme is embedded in the binary.

Non-sensitive display preferences belong to each browser, not shared application settings. Day/night selection is independent of theme selection. Automatic mode uses the effective display timezone; future inputs may include sunset calculations, external services or a light sensor. Themes may use no photograph, one shared image or distinct day and night images.

The header gear opens Settings (`/settings`) for local display mode and preferred theme. [Theme packages](themes.md) use metadata-only TOML, CSS and local assets. Discover them beside the executable on startup, on entering Settings after five minutes and on a missing theme request. Deduplicate by stable ID; allow a single distinct package in each month or annual date directory. Scheduled packages are also manual choices. Keep personal dates, names and artwork out of shared defaults.

A manual choice takes precedence for the rest of that displayed date and becomes the lasting preference. Otherwise choose the annual day, month or preferred theme in order, with a built-in fallback. Use the effective display timezone and existing clock/wake handling. Preserve the selected display mode and active work across changes. D05c supplies optional packages; installation and scheduling are operator decisions. Custom JavaScript and other executable extensions require a separate trust and lifecycle decision. No external HTML templates.

### Functional design and dependency rejection

Domain functions receive already-fetched values and return results or decisions. They do not receive service clients, configuration readers, flag providers or telemetry objects. Application orchestration performs effects through adapters.

Closures and higher-order functions may compose behavior or partially apply immutable inputs. A closure that performs a hidden provider lookup is still a dependency; it is not a substitute for passing resolved data.

Use structs for combinations and enums for alternatives. Put required data inside the variant that needs it. Validate constrained values at boundaries and preserve their invariants during deserialization. Model valid state transitions explicitly.

### Errors

Return typed `Result` errors carrying variants and structured data. Compose different errors through operation-specific sum enums and explicit conversions. Format text at presentation or telemetry boundaries; callers must not parse error messages to make decisions.

Recoverable input and I/O failures produce results, not routine panics. Diagnostics must not expose credentials, private calendar content or raw sensitive upstream responses.

## Calendar

Use Jiff for server-side date and timezone calculations. Use FullCalendar 7.1.5 Standard, bundled locally with Vite, to lay out the month grid and week/day timelines. Keep provider data and calendar rules independent of FullCalendar. OurPanel owns the controls, event details and day/night styling.

- Open on the current month by default. Provide a touch-friendly Month / Week / Day segmented control, not a dropdown. Preserve the selected date across view changes. Returning from Whiteboard in the same tab restores the browsed date and active view, including Day opened by tapping a date. If the calendar was showing today, follow the current day on return.
- Provide previous, Today and next buttons. Tapping a date opens Day view. Keep crowded dates usable with a visible overflow control rather than shrinking tap targets.
- Mark recurring event titles with ↻ and an accessible recurrence label. In the details panel, describe the series in plain language and identify any change specific to that occurrence. Leave single events unmarked. Use series metadata rather than inferring repeats from similar titles or dates.
- Tapping an event opens a read-only panel with the full title, date, time, location and description when available. Support dismissal by close button, outside tap or Escape. Return focus to the calendar.
- Allow expansion and restoration within the application viewport, independent of kiosk or browser presentation.

### Calendar browsing

Allow navigation into the past and future without a fixed cutoff. Load events that overlap the visible date range, including leading and trailing dates from adjacent months in the month grid. With live sync, prefetch neighboring periods in the background. Bound each query and recurrence expansion to the requested period. Never fetch the entire calendar history.

### Display timezone

Default to the device timezone. Tapping the timezone in the header opens a searchable picker with local times. Use the browser’s `Intl` APIs for timezone choices and formatting. Show the current device zone as a distinct option, for example `Central Time * (device)`. The header shows `Central Time *` in device mode and `Central Time` when pinned. Convey the distinction in accessible names too.

Remember the choice per browser. Selecting a named IANA zone pins it even if it matches the device zone. Only device mode follows timezone changes during travel. Apply changes immediately and recheck the device zone on wake. Use the same effective zone for the clock, date, calendar and midnight rollover. Supply its IANA identifier to the server for validation and projection with Jiff. Keep all-day dates unchanged.

### Calendar connection and refresh

D04 serves only synthetic events. Its manual refresh reloads samples and shows a temporary sample timestamp. The following synchronization policy applies to live data in D13.

- Connect privately to iCloud using an Apple Account and app-specific password held by the secret manager.
- Discover available calendars and select one family calendar.
- Read events on the server; keep provider credentials out of the browser after submission.
- Fetch outside page-request latency and cache the last successful result. The server refreshes the connected calendar every five minutes, even with no browsers open. Navigation and manual refreshes do not reset the schedule. Share in-flight work across overlapping scheduled and manual requests for the same data.
- Provide a 48 × 48 CSS pixel refresh button in the calendar toolbar. Indicate progress in place, respecting reduced motion. Keep stale or failed status visible. Show the last successful sync time in a compact status overlay, not in the button or a dedicated toolbar column. Make status accessible by touch and keyboard without relying on hover. Status changes must not move or widen controls.
- Show clear unconfigured, fresh, stale and failure states. An upstream outage must not erase cached events or prevent the rest of the app from working.
- Handle all-day events, timezones, recurring events, exceptions, moved occurrences and cancellations.
- Update the Today projection at date rollover even if upstream data has not changed.
- Replacing credentials must not destroy a working connection before the replacement has been validated. Disconnecting or changing the selected calendar must have explicit cache semantics.

Connection settings provide credential entry/replacement, connection testing, calendar selection, sync status, retry and disconnect. Never redisplay a stored app-specific password. Local disconnection and password revocation at Apple are distinct operations.

Calendar parsing libraries and cache policy remain implementation gates in the release tracker. Use the shared [outbound policy](#resilience) for calendar requests.

## Whiteboard

Maintain one shared board, without per-person ownership or a gallery.

### Local interaction

- The authoritative drawing is an ordered sequence of pen and eraser strokes with a tool, width, pen color where applicable and sampled points. Draw incrementally with Pointer Events on white paper against a theme-colored surround. Ignore repeated coordinates. Cancel interrupted gestures without consuming ink.
- A fresh sheet fills the available space. The first stroke fixes its logical dimensions at the current aspect ratio with 1800 units on the longer side. On resize, rotation, expansion or restore, center and uniformly scale the entire sheet, including blank margins. Surrounding space is not drawable. Undoing every stroke keeps the sheet for redo; confirmed clear releases its dimensions. Cap the backing canvas at 2560 pixels on the longer side.
- Place drawing tools below the paper in portrait and on the right in landscape. Expansion hides the shell and drawing tools, retaining the active brush, undo, redo, clear, restore and low-ink feedback. Restore to change brushes.
- Offer black, red, orange, yellow, green, blue, purple and brown, with fine, medium and broad widths for each tool. Tap the illustrated pen to flip between drawing and erasing. Keep the last ink color on the nib and reservoir, and retain each tool’s width independently. On entry and confirmed clear, select fine black ink with a medium eraser.
- Bound the local drawing to 250,000 ink units: 16 per stroke plus one per retained point, including eraser strokes. Warn at 10% remaining. Exhaustion prevents new marks without dropping existing work. Undo removes a stroke and refunds ink. Redo remains available in memory until a new stroke is committed. Confirmed clear refills the reservoir and discards both histories.
- D05 explicitly marks drawings as temporary. Keep strokes in document memory across enhanced navigation, including browser history swaps. Remove inactive event handlers. A reload or new tab starts empty; never put strokes in browser storage, URLs or telemetry.

### Shared persistence (D07–D08)

Persist sheet dimensions alongside the ordered strokes so the composition and undo survive a restart. Redo remains session-only. Choose the versioned wire/storage encoding and validation limits before D07. Restore on entry, save after two idle seconds and periodically during continuous input, and request an immediate save on navigation without blocking it. Do not depend on an unload request. Expose saving, saved and failure states. Preserve pending strokes in memory on failure and allow bounded automatic retries and manual retry. Prevent older saves from overwriting newer content; clearing must persist an empty board. Decide the continuous-save interval and conflict protocol before D08.

## Persistence and configuration

SQLite is the default structured store. Storage adapters own their schemas and migrations and must preserve the application's atomicity and concurrency contracts. Domain APIs describe operations, not SQL.

Application settings have one async-safe, UI-writable source of truth. Resolve stored configuration into validated immutable snapshots for an operation; avoid holding locks or transactions across network calls.

Release toggles have a separate configuration/provider boundary and need not be stored with application settings. Each value has one authoritative owner, not competing file and UI definitions.

First-run setup initializes settings through a browser while the server remains headless. Minimal startup defaults or inputs establish the data location, listener and bootstrap connectivity. Exact bootstrap details remain to be specified.

Choose the SQLite library, migration tooling and whiteboard storage layout before their deliverables. Backups must cover persistent state and the required secret-manager configuration. Schema changes must preserve the documented deployment rollback window.

## Secrets, authentication and setup

### Secret management

Use OpenBao as the initial secret-manager integration, behind a narrow secret-store adapter. Other managers can implement the same application contracts.

Run OpenBao separately from the application. Support both connecting to an existing shared manager and provisioning a dedicated instance through clear setup documentation/tooling.

- Store opaque secret references and connection metadata in application configuration.
- Give the app a scoped service identity, not a retained root token.
- Define replace/delete/unavailable behavior and handle partial cross-store updates honestly.
- Document initialization, seal/unseal, persistent storage, restart behavior, identity rotation and backup responsibilities.
- Keep integration credentials out of logs, traces, images, browser storage and example configuration.

Authentication method, policies, seal strategy and setup tooling remain design gates. Secret-manager availability must not be mistaken for application initialization state.

### Passkeys and installed dashboards

Use an established WebAuthn implementation for passkeys. Support multiple labeled passkeys with individual revocation and explicit behavior when removing the last credential.

Each installation configures its own relying-party ID and allowed HTTPS origins. Establish these before enrollment; do not hardcode a deployment domain or derive authorization from arbitrary request headers. LAN and external hostname differences require an explicit origin and kiosk-session design.

Use an explicit limited dashboard session/device identity and separate authorization for credential administration. Enforce policy on server routes and actions, not just visible controls. Final session, enrollment and any password-fallback design remain open.

### Initial setup and reset

Provide a low-friction bootstrap-only web UI. Recommend completing initial setup before publishing external access; an exposed first-claim endpoint can be claimed by another visitor.

- Claim initial administration atomically.
- Persist completion and close initial setup afterward.
- Do not reopen setup on database or secret-manager failure.
- Require an explicit host-authorized reset to enable re-enrollment.
- Reset replaces access and invalidates the specified old credentials/sessions; it does not reveal or recover old secrets.

The exact reset/enrollment authorization mechanism remains to be designed.

### External access

Subsequent mobile access supports optional remote deployment with application-owned authentication and authorization. No particular tunnel or proxy provider is required. Keep private data protected on both proxied and direct-origin paths, with HTTPS and explicitly configured allowed origins. Trust forwarded headers only through a controlled proxy boundary. Telemetry and secret-manager administrative interfaces remain private. Installation-specific network choices belong in private local notes; optional community deployment recipes belong in the [hardware and hosting guide](hardware.md).

## Release toggles and trunk-based development

Use short-lived PR branches and keep trunk buildable and deployable. Gate unfinished behavior with runtime release toggles at routes, actions and relevant background work.

- Centralize identifiers, defaults and resolution.
- Pass feature-specific decision types to functions that need them.
- Use nested types for parent/subfeature decisions and model real dependencies between features explicitly.
- Keep decisions consistent within an operation.
- Test enabled and disabled behavior by passing values directly.
- Track purpose, default and removal criteria; remove retired toggles and dead paths.
- Treat release state, authorization, configuration and health as separate concepts.

The [release adapter](development.md#release-toggles) uses OpenFeature with a startup-only TOML provider. Read `toggles.toml` beside the executable. Absence enables all release features; a present file enables only explicitly enabled entries. Invalid or unreadable configuration fails startup. Providers own refresh policy. A future live provider must publish coherent snapshots and supply one per operation rather than freezing a startup value. Flat keys are independent of Rust type names; disabling a parent suppresses its children. No external flag service is required. Release toggles do not reverse schema changes.

## Resilience

The [outbound adapter](../src/adapters/outbound.rs) combines Tower Resilience retry and circuit-breaker layers with Tokio deadlines and a semaphore. Create one `Connection` per configured upstream connection and share clones across operations. Separate accounts and OpenBao have independent budgets. The telemetry exporter retains its own bounded transport policy; never nest retry layers.

`Policy::default()` is the central, code-level policy. Integrations may override it at connection construction, not per call. The execution order is:

1. Start a **15 s** logical deadline. An open circuit never waits for capacity. Otherwise limit each connection to **four** concurrent operations, including backoff. Waiting consumes the deadline but a queue timeout does not count against the breaker.
2. Check circuit admission after obtaining capacity. Three consecutive failed logical operations open the circuit for **30 s**. The next eligible call is the only half-open probe and gets one attempt. Success closes the circuit; a transient failure or active operation deadline reopens it. Cancellation and terminal errors are neutral and release the probe slot.
3. Allow **three attempts** in total for `ReadOnly` and explicitly guaranteed `IdempotentWrite` operations. Use `Once` for all other writes: a timeout may follow a successful write. Each attempt has **5 s**, including response processing. The total deadline wins. Dropping the future cancels waits and work; adapters must not detach attempts.
4. Retry timeouts, connection resets/refusals, confirmed temporary DNS failures and HTTP 408, 429, 500, 502, 503 or 504. Other failures, including authentication, certificate, malformed response and unclassified transport errors, are terminal. Use `outbound::client()` without automatic retries or redirects and `Failure::check` before discarding response headers. Map provider-specific failures using typed evidence, never error strings.
5. Start exponential backoff at **250 ms**, doubling with ±25% jitter, capped at **2 s**. A valid `Retry-After` (seconds or HTTP date) is a minimum even above that cap. Return the original failure if the requested wait exhausts the remaining budget.

Record operations and individual attempts as nested telemetry scopes, with bounded outcome and error categories. Breaker transitions emit `ourpanel.outbound.breaker`. No connection identifiers, request data or upstream error strings enter telemetry.

Keep background tasks tracked and shut them down deliberately. Bound CPU-heavy/blocking adapter work separately from async I/O. Pure policy tests use supplied inputs and deterministic time; no real sleeps or services.

## Observability

Use OpenTelemetry logs, traces and metrics through a central typed module. Feature code calls semantic operations rather than scattering message strings, attribute keys or SDK calls.

Operation wrappers record outcome, duration and context consistently. Async instrumentation must propagate span context correctly; guard destruction must not imply success. Keep observability outside the pure domain.

Use bounded export work and bounded shutdown flush. Sink failure must not block normal operation indefinitely. Avoid secret/private payloads and high-cardinality metric labels.

- **Development:** application, OTEL Collector and standalone Aspire Dashboard, orchestrated with mise and Podman Compose.
- **Reference production:** local Collector, Grafana, Loki, Tempo and Prometheus, with persistent storage and bounded retention.

The typed operation API uses native OpenTelemetry Rust 0.33.x with no-op defaults. The executable supports [opt-in OTLP/HTTP protobuf export](development.md#otlp-export) with bounded batches, retries and shutdown. The rootless development stack uses the project-pinned `podman-compose` provider and bounded, in-memory Aspire telemetry. Production backend storage limits and retention remain implementation decisions. Standard OTLP interfaces allow alternative backends. Unit tests need neither collectors nor containers.

## Delivery and operations

GitHub hosts the repository; GitHub Actions builds and verifies changes. Keep untrusted PR jobs separate from deployment authority and homelab access.

Provide an executable and OCI build, with a reference Podman/Quadlet deployment and community hosting recipes in [hardware.md](hardware.md). These examples do not restrict supported hosting to one platform. Persistent data and secrets remain outside replaceable images. Updates need health verification, revision tracking and rollback documentation.

Registry selection and deployment automation are open decisions. Routine app updates do not require access to the hosting platform's management interface.

Development tasks start/stop the local stack, report readiness and show logs. Normal teardown preserves data; destructive reset is explicit. Keep development bindings local by default and use synthetic data.

## Testing and acceptance

- Unit tests are extremely fast and isolated from external services. Test pure behavior with values, not mock-service orchestration.
- Aim for comprehensive meaningful coverage without percentage or duration gates. [Review reports](development.md#coverage) combine individual JUnit timings with per-file Rust, Python and frontend coverage. Keep GitHub artifacts independent of Codecov's base comparisons and test history. Only trusted default-branch code may update test comments.
- Adapter integration tests use local fake servers and temporary stores; live iCloud checks are opt-in.
- Keep local checks and pre-commit limited to formatting, lint and fast unit tests. CI runs the full integration, acceptance and coverage suites separately.
- [Acceptance tests](acceptance.md) use Gherkin with playwright-bdd and Playwright Test in Chromium. The standalone Rust fixture serves the real shell on loopback without production integrations. Publish Cucumber HTML with step outcomes and JUnit scenario results.
- `/explore` uses Playwright CLI against the same fixture for adaptive, time-boxed browser exploration. It reports reproducible observations separately from scripted tests.
- Physical acceptance verifies representative dashboard performance, portrait touch, drawing, startup and outage behavior. Verify landscape touch mapping, rotation and readability on representative hardware before claiming full landscape support. Record tested hardware/software versions and limitations without making one installation mandatory.
- Validate backups/restoration and credential reset before release.

## Documentation and implementation decisions

Keep the root README a concise entry point. Detailed specifications, setup, testing and operations belong in `docs/`. Document current behavior and the plan, not conversation history or rejected alternatives. This plan is a maintained project specification, not a personal deployment checklist. Optional, Git-ignored `local/installation.md` supplies private installation context for local work; it is not required to contribute and must not be published.

Unresolved choices are tracked explicitly in [christmas-release.md](christmas-release.md). They must be resolved before the affected implementation, not silently promoted into requirements. The project is licensed under the [MIT License](../LICENSE). Review third-party dependency and asset licenses and preserve required notices before distribution.
