# OurPanel implementation plan

OurPanel is a self-hosted family dashboard for a wall-mounted touchscreen browser. Use **OurPanel** in prose and `ourpanel` for package, executable, repository and image identifiers.

**Status:** the runnable HTTP/template foundation has passed hosted CI. A release decision gates the touch shell, its synthetic Today calendar, temporary local Whiteboard and embedded assets. The [local development stack](development.md#local-development-stack) includes the application, Collector and Aspire Dashboard. Live calendar synchronization, shared drawing persistence, setup and production deployment tooling remain planned. The exploratory skill and command wrapper exist; browser runtime validation is pending. See [development.md](development.md) for the current executable and [christmas-release.md](christmas-release.md) for progress.

## Product scope

### Christmas release

Deliver two usable pages for in-home dashboards:

- **Today:** a full, read-only family iCloud calendar with Month, Week and Day views.
- **Whiteboard:** one persistent drawing surface per designated LAN panel browser profile, restored after navigation and restart.

Include three scheduled custom themes: Christmas in December, New Year’s in January and a personalized birthday theme on a configured annual date. All three are required for release, including day and night appearances.

Include first-run setup, protected calendar connection settings, passkey-capable administration, kiosk operation and recovery from ordinary service/network failures. The release targets home-network access. Existing calendar applications continue to serve phones.

Portrait is the Christmas acceptance baseline. Start responsive checks with the browser harness and develop both layouts as Today and Whiteboard gain real content. Full landscape support across the in-home application is a Christmas stretch goal, not a release blocker. Carry any incomplete landscape work into the next milestone.

Ship the account icon and initials with access protection. [Profile pictures](#account-identity-and-profile-pictures) are a separate, lower-priority Christmas deliverable, ahead of weather. The final Christmas stretch goal is a [weather indicator, detail panel and idle animation](#weather-and-idle-display). Try it before release only if the required household experience is ready. It must not delay sign-off.

### Subsequent releases

Extend the same application with personal mobile access, [personal and shared calendars, holidays, icons and editing](calendar-roadmap.md), lists, richer shopping lists, meal planning, expanded weather features and an idle photo display. Small-screen layout work does not enable remote access or change the trust model. Detailed behavior will be specified before those features are implemented.

These first-party features run in process. Optional specialized integrations, including a Protect camera view, can use out-of-process HTML-island extensions. The core owns layout, navigation, access policy and routing; an extension owns its domain behavior, persistence and external access. The extension protocol is a later deliverable.

Mobile access will distinguish personal browsers from enrolled in-home dashboards using explicit authenticated identities and capabilities. Screen size, source IP and hostname alone do not establish trust.

### Installable web app

Home Screen installation on phones and tablets is independent of remote access. An installation must work over trusted HTTPS on the home network without a public endpoint. Installing the app grants no additional access and does not enroll the device as a dashboard.

- Share one [manifest](../web/public/assets/ourpanel.webmanifest) and [Home Screen metadata](../templates/app-identity.html) across all pages. The installed name is **OurPanel**, independent of browser titles. Use `/` for identity, launch and scope; do not include page-specific account links or query strings. See [installation instructions](household.md#add-ourpanel-to-your-home-screen). Verify installation and relaunch on iOS and Android.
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

Today (`/`) is a dashboard, not just a calendar. Keep the clock in the shared header, leaving the calendar its full working area. Group time, time zone and date on the left. Center weather independently in the header when space permits, wrapping the date on narrower screens. Whiteboard (`/whiteboard`) hosts the local drawing surface. The header and navigation persist across enhanced navigation. Keep document links usable without JavaScript. The default shell places navigation at the bottom in portrait and moves it to a left rail in landscape at widths of at least 35rem. Center the main pages and place Admin separately at the right end of the bottom bar or the bottom of the rail. Narrower split windows retain the bottom bar to preserve working width. Expanding the calendar or drawing surface reclaims the navigation space.

Treat theme identity, day/night choice and orientation as independent. Let themes override layout, typography and background imagery for any combination without requiring four complete designs. Use viewport media queries for the shell and container queries where individual components need to adapt. A short landscape phone and a large landscape dashboard need not use the same content density. Changes in layout must preserve the active page, focus, form values and unsaved drawings.

The [default theme](themes.md) uses native CSS grid, component typography variables, local fonts and a separate background layer. The preview swaps the page region with HTMX. Installed dashboard pages use same-origin cross-document transitions. Both reveal the image and wordmark without delaying the request. Respect reduced motion. Vite and TypeScript run during development and compilation only. The built-in theme is embedded in the binary.

Non-sensitive display preferences belong to each browser, not shared application settings. Day/night selection is independent of theme selection. Automatic mode uses the effective display timezone; future inputs may include sunset calculations, external services or a light sensor. Themes may use no photograph, one shared image or distinct day and night images.

The header gear opens Settings (`/settings`) for local display mode and preferred theme. [Theme packages](themes.md) use metadata-only TOML, CSS and local assets. Discover them beside the executable on startup, on entering Settings after five minutes and on a missing theme request. Deduplicate top-level packages by stable ID. Packages supply artwork, never calendar schedules. Keep personal dates, names and artwork out of shared defaults.

Keep the browser default separate from a temporary override with an inclusive end date. Between override and default, apply the [household schedule](themes.md#household-schedules-and-calendar-icons) from SQLite, independently of the single Month icon. Only signed-in members may edit household artwork. External event annotations are local, never provider writes. Use the effective display timezone and existing clock/wake handling. Preserve the selected display mode and active work across changes. D05c supplies optional operator-installed packages. Custom JavaScript and other executable extensions require a separate trust and lifecycle decision. No external HTML templates.

### Weather and idle display

An optional [Open-Meteo configuration](bootstrap.md#optional-weather) adds a compact weather button to the header, for example **☂ 12° · Light rain**. Keep the touch target generous even when space requires a shorter label. Give it an accessible name including the condition, temperature and unit. This is the sole entry to weather details; do not add a navigation item. Closing the panel restores focus and leaves the calendar position or drawing intact. Distinguish stale or unavailable observations from current conditions.

**Deferred: idle animation.** Prove that a theme can respond to changing conditions without executable theme code. Give CSS only the display state it needs, not coordinates, credentials or provider responses. Examples include wind-blown snow drifting in from an edge, raindrops tracing the margins or a leaf crossing the display in a gust. Keep text legible and the clock, calendar and drawing usable without effects.

After roughly three to four minutes without direct interaction, allow a short, non-interactive effect. Never start during a held gesture, drawing or an open dialog. Stop on the first input without consuming it, respect reduced motion and skip hidden or sleeping displays. A background refresh is not user input. Treat presence separately from interaction: someone standing nearby may be watching without touching the panel. The idle photo display takes precedence over weather effects. Weather effects do not reset the inactivity clock.

**Sleep mode (installed preview).** A corner moon opens a full-screen photo display without navigation. A held press opens the same collection editor as Settings. The inactivity default is five minutes on designated panels and manual elsewhere. Pause entry while hidden, during pointer gestures or with a dialog open. Sleep covers the current page; the wake tap dismisses only the photo display. It is not a security lock or hardware power state. Shuffle [bundled photographs](photos.md) once in memory per sleep session. Advance every 30 seconds and use the same circular order for swipes and arrow keys. Hide the wake prompt after 1½ seconds and respect reduced motion. Store only the delay and excluded stock IDs in this browser. Removing all photos gives a dark display. Signed-in members can add, delete and restore [shared household photos](storage.md#shared-photos) from a phone. Poll the local collection every 30 seconds while visible. Changes to available photos refresh the slideshow. Only designated LAN panels may show these photos without a signed-in user. Remote access is independent of the slideshow.

The server requests current modeled conditions every 15 minutes using an approximate operator-supplied location, with one shared cache and the standard outbound policy. The browser polls only the local endpoint while visible. Report simulated and live verification separately. The versioned CSS interface and exact idle timing remain open for the later animation deliverable.

### Functional design and dependency rejection

Domain functions receive already-fetched values and return results or decisions. They do not receive service clients, configuration readers, flag providers or telemetry objects. Application orchestration performs effects through adapters.

Closures and higher-order functions may compose behavior or partially apply immutable inputs. A closure that performs a hidden provider lookup is still a dependency; it is not a substitute for passing resolved data.

Use structs for combinations and enums for alternatives. Put required data inside the variant that needs it. Validate constrained values at boundaries and preserve their invariants during deserialization. Model valid state transitions explicitly.

### Errors

Return typed `Result` errors carrying variants and structured data. Compose different errors through operation-specific sum enums and explicit conversions. Format text at presentation or telemetry boundaries; callers must not parse error messages to make decisions.

Recoverable input and I/O failures produce results, not routine panics. Diagnostics must not expose credentials, private calendar content or raw sensitive upstream responses.

## Tasks and chores

Installed LAN dashboards share one household list at `/tasks`. Anonymous viewers can read the list; signed-in household members and designated panel profiles can make changes without administration. Recheck authorization on every write. Assignees are optional household labels, not account references or proof of who completed a task. Do not expose the account directory. The `tasks` release decision gates navigation, page and data routes under `application_shell`.

Group open tasks by overdue, today, upcoming and undated. Filter by person and show a separate recent completion list. Use civil dates, interpreting today in the completing display's time zone with the server clock. A one-off task may be undated. A daily, weekly or monthly chore requires a date and has just one open occurrence. On completion advance to the first scheduled date after both its due date and today, skipping missed periods. Clamp short months without losing the original day. No midnight background writer or notifications are needed.

SQLite schema 13 keeps up to 250 open items and the latest 100 completions. New opaque revisions guard edits, deletion, completion and undo. Repeating completion and successor creation share one transaction. Undo restores the old task only if any successor is still untouched. Poll visible lists every 30 seconds and on return; never silently retry failed changes or replace an open editor's draft. Shared task content is private household data, including backups.

## Calendar

Use Jiff for server-side date and timezone calculations. Use FullCalendar 7.1.5 Standard, bundled locally with Vite, to lay out the month grid and week/day timelines. Keep provider data and calendar rules independent of FullCalendar. OurPanel owns the controls, event details and day/night styling.

- Open on the current month by default. Provide a touch-friendly Month / Week / Day segmented control, not a dropdown. Preserve the selected date across view changes. Returning from Whiteboard in the same tab restores the browsed date and active view, including Day opened by tapping a date. If the calendar was showing today, follow the current day on return.
- Provide previous, Today and next buttons. Tapping a date opens Day view. Keep crowded dates usable with a visible overflow control rather than shrinking tap targets.
- Mark recurring event titles with ↻ and an accessible recurrence label. In the details panel, describe the series in plain language and identify any change specific to that occurrence. Leave single events unmarked. Use series metadata rather than inferring repeats from similar titles or dates.
- Tapping an event opens a read-only panel with the full title, date, time, location and description when available. Support dismissal by close button, outside tap or Escape. Return focus to the calendar.
- Allow expansion and restoration within the application viewport, independent of kiosk or browser presentation.

### Post-release event editing

The [calendar editor](calendar-roadmap.md#creating-and-changing-events) is opt-in. When enabled, supplement the read-only release behavior with local Family and personal calendars, [per-member iCloud selection](household.md#choose-icloud-calendars), conditional edits to authorized calendars and household artwork. Require fresh sign-in for personal connection management and elevated administration for an explicit association with the Family login. Keep provider credentials in OpenBao. Use the disposable installed demo for review, not live data.

### Calendar browsing

Allow navigation into the past and future without a fixed cutoff. Load events that overlap the visible date range, including leading and trailing dates from adjacent months in the month grid. With live sync, prefetch neighboring periods in the background. Bound each query and recurrence expansion to the requested period. Never fetch the entire calendar history.

### Display timezone

Default to the device timezone. Tapping the timezone in the header opens a searchable picker with local times. Use the browser’s `Intl` APIs for timezone choices and formatting. Show the current device zone as a distinct option, for example `Central Time * (device)`. The header shows `Central Time *` in device mode and `Central Time` when pinned. Convey the distinction in accessible names too.

Remember the choice per browser. Selecting a named IANA zone pins it even if it matches the device zone. Only device mode follows timezone changes during travel. Apply changes immediately and recheck the device zone on wake. Use the same effective zone for the clock, date, calendar and midnight rollover. Supply its IANA identifier to the server for validation and projection with Jiff. Keep all-day dates unchanged.

### Calendar connection and refresh

The development preview serves only synthetic events. Its manual refresh reloads samples and shows a temporary sample timestamp. The following synchronization policy applies to installed Today.

- Connect privately to iCloud using an Apple Account and app-specific password held by the secret manager.
- Discover the principal and calendar home, list event-capable calendars and select one family calendar. Use read-only CalDAV PROPFIND and calendar-query REPORT requests with exclusive UTC range ends. Resolve relative hrefs against the responding endpoint. Before authenticating any request, including a read from saved metadata, require HTTPS on effective port 443 and exactly `caldav.icloud.com` or `p` followed by ASCII digits and `-caldav.icloud.com`. Reject user information, queries and fragments. Do not follow HTTP redirects. Apply the shared read-only outbound policy separately to each PROPFIND and REPORT, including the response body. Never log URLs, credentials or provider text.
- Decode UTF-8 multistatus documents using `roxmltree` 0.21.3 with DTDs disabled. Bound a response to 4 MiB, 50,000 XML nodes and 2,048 members. Match namespace URIs and property-specific status rather than prefix spelling. Reject invalid envelopes and ambiguous discovery results. A failed calendar-data member makes the read incomplete, not an empty calendar.
- Read events on the server; keep provider credentials out of the browser after submission.
- Fetch outside page-request latency and cache the last successful result. The server refreshes the connected calendar every five minutes, even with no browsers open. Navigation and manual refreshes do not reset the schedule. Share in-flight work across overlapping scheduled and manual requests for the same data.
- Provide a 48 × 48 CSS pixel refresh button in the calendar toolbar. Indicate progress in place, respecting reduced motion. Keep stale or failed status visible. Show the last successful sync time in a compact status overlay, not in the button or a dedicated toolbar column. Make status accessible by touch and keyboard without relying on hover. Status changes must not move or widen controls.
- Show clear unconfigured, fresh, stale and failure states. An upstream outage must not erase cached events or prevent the rest of the app from working.
- Normalize bounded iCalendar resources locally with `vparser` 1.2.2 and `occur` 0.2.1. Preserve civil all-day ranges and exclusive ends. Resolve floating times in the display zone and named times using bundled IANA data. Expand secondly through yearly series only for the window plus bounded overlap. Match exceptions by UID and original start, including moves into or out of view and cancelled instances.
- Keep valid events when a sibling is malformed or unsupported. Report incomplete synchronization without exposing private content or raw parser diagnostics. The [normalizer](../src/adapters/ical.rs) limits each resource to 1 MiB, 512 event components and 512 visible instances. Limit each series to 10,000 recurrence steps and at most 366 days of duration lookback plus a time-zone margin. Omit unsupported sub-day schedules, custom-only time zones, range exceptions and ambiguous or invalid intervals instead of inventing times.
- Update the Today projection at date rollover even if upstream data has not changed.
- Replacing credentials must not destroy a working connection before the replacement has been validated. Disconnecting or changing the selected calendar must have explicit cache semantics.

Connection settings provide credential entry/replacement, connection testing, calendar selection, sync status, retry and disconnect. Never redisplay a stored app-specific password. Local disconnection and password revocation at Apple are distinct operations.

Installed Today reads [cached event windows](storage.md#calendar-windows), not the provider directly. A single worker shares queued and active work for the same range and display zone. Keep at most 16 waiting windows. First visits also request the preceding and following equal-length date ranges. Every five minutes refresh the four most recently viewed ranges and the current UTC day, starting immediately and resuming from recent cached ranges after restart. Skip missed ticks rather than replaying them. Use the shared [outbound policy](#resilience) for calendar requests. Visible browsers check local state every 30 seconds, more frequently during a refresh. Manual refresh uses a protected POST; ordinary navigation never changes the server timer.

## Whiteboard

Each explicitly designated LAN panel browser profile has one board for everyone using that profile. Other profiles have independent boards. Never expose a board remotely or associate it with an individual account.

### Local interaction

- The authoritative drawing is an ordered sequence of pen and eraser strokes with a tool, width, pen color where applicable and sampled points. Draw incrementally with Pointer Events on white paper against a theme-colored surround. Ignore repeated coordinates. Cancel interrupted gestures without consuming ink.
- A fresh sheet fills the available space. The first stroke fixes its logical dimensions at the current aspect ratio with 1800 units on the longer side. On resize, rotation, expansion or restore, center and uniformly scale the entire sheet, including blank margins. Surrounding space is not drawable. Undoing every stroke keeps the sheet for redo; confirmed clear releases its dimensions. Cap the backing canvas at 2560 pixels on the longer side.
- Place drawing tools below the paper in portrait and on the right in landscape. Expansion hides the shell and drawing tools, retaining the active brush, undo, redo, clear, restore and low-ink feedback. Restore to change brushes.
- Offer black, red, orange, yellow, green, blue, purple and brown, with fine, medium and broad widths for each tool. Tap the illustrated pen to flip between drawing and erasing. Keep the last ink color on the nib and reservoir, and retain each tool’s width independently. On entry and confirmed clear, select fine black ink with a medium eraser.
- Bound the local drawing to 250,000 ink units: 16 per stroke plus one per retained point, including eraser strokes. Warn at 10% remaining. Exhaustion prevents new marks without dropping existing work. Undo removes a stroke and refunds ink. Redo remains available in memory until a new stroke is committed. Confirmed clear refills the reservoir and discards both histories.
- The synthetic preview explicitly marks drawings as temporary. Keep strokes in document memory across enhanced navigation, including browser history swaps. Remove inactive event handlers. Never include strokes in URLs, telemetry or network requests.

### Panel persistence (D07–D08)

Store a single compact version 1 JSON document in IndexedDB (`ourpanel.whiteboard`, store `boards`), keyed by its positive integer revision. A missing record means fresh paper, revision zero. Store sheet dimensions and ordered strokes with brush settings and integer coordinate pairs. Allow pointer capture outside the paper up to ±32,767 units per axis. Limit serialized data to 4 MiB and apply the same ink accounting as live input. Reject malformed or unsupported records without overwriting them. Within one read-write transaction compare the prior revision, remove it and add its successor. Undo survives reload; redo remains in memory.

A Web Lock permits one editor, with secondary tabs read-only. Save immediately after each stroke, undo, redo and confirmed clear; checkpoint continuous strokes every five seconds. Coalesce pending edits behind a single write. Retry transient failures after 2, 5, 15, 30 and then 60 seconds, giving backoff precedence over new edits. Stop on permanent errors. Keep work available and show unobtrusive failure feedback with manual retry. Finish pending saves before same-window navigation, never relying on unload. Request persistent storage where supported; retain a persistent browser profile. Clearing site data or losing that profile can lose the board. No server backups, cross-device synchronization or export.

## Persistence and configuration

SQLite is the default structured store. Storage adapters own their schemas and migrations and must preserve the application's atomicity and concurrency contracts. Domain APIs describe operations, not SQL.

Application settings have one async-safe, UI-writable source of truth. Resolve stored configuration into validated immutable snapshots for an operation; avoid holding locks or transactions across network calls.

Release toggles have a separate configuration/provider boundary and need not be stored with application settings. Each value has one authoritative owner, not competing file and UI definitions.

First-run setup initializes settings through a browser while the server remains headless. Minimal startup defaults or inputs establish the data location, optional backup root, listener and bootstrap connectivity. The [listener configuration](bootstrap.md) defines file precedence, origin rules and TLS operations. The operator runs `ourpanel init` once before serving a storage-backed installation. Normal startup never provisions a missing database.

The [SQLite adapter](../src/adapters/sqlite.rs) uses `tokio-rusqlite` 0.11.0 with its `rusqlite` 0.44.0 re-export, bundled SQLite and native backup support. Keep the database and WAL on a local filesystem, including for persistent container volumes. Use one writer and two reader connections, each with a dedicated worker thread. Enable WAL journaling and full synchronous durability. Run each transaction on one worker without awaiting external operations.

Bound admission before submitting work to the library’s unbounded queues. Hold capacity until the worker finishes, even if the caller disconnects. Track outstanding operations, stop admitting new work on shutdown and bound the drain. A canceled caller is not evidence that a write rolled back.

SQLite stores panel registration metadata, not drawings. Test native SQLite backup and restore alongside recovery of required secret-manager configuration.

### SQLite migrations

Embed ordered, numbered SQL files in the executable. Use SQLite’s `PRAGMA user_version` and a migration history table recording each applied version and its SQL source, normalized to LF line endings. Released migrations are immutable; make corrections in a new migration. History comparison detects changes to applied scripts, not arbitrary changes to database contents.

Before serving requests, check that the schema version and history agree with the embedded sequence. Reject newer versions, missing or changed history and inconsistent state. Distinguish a new database from an existing database with missing metadata. Never reopen initial setup because validation, backup or migration failed.

Before upgrading an existing database, create and verify a timestamped SQLite backup. Use a writable persistent `backups/` directory beside the database by default; allow a separate backup root through bootstrap configuration. Keep five automatic snapshots, never rotate manual backups and restore only to an unused path. Follow the [storage and deployment checklist](storage.md#filesystem-and-container-checklist). Apply the entire pending batch, including history and version updates, in one transaction. On failure roll back the batch and stop startup. A current database needs neither a migration nor an upgrade backup.

Prefer additive changes and document the supported rollback window for each release. Never automatically downgrade a database or restore a backup over subsequent writes. A previous executable that rejects the new schema is not a safe automatic rollback target.

## Secrets, authentication and setup

### Secret management

Use OpenBao as the initial secret-manager integration, behind a narrow secret-store adapter. Other managers can implement the same application contracts.

Run OpenBao separately from the application. Support both connecting to an existing shared manager and provisioning a dedicated instance through clear setup documentation/tooling.

- Store opaque secret references and connection metadata in application configuration.
- Authenticate with a scoped service token supplied by the operator in a read-only file. Never retain a root token or copy service tokens into SQLite. Read the file anew for each access; a missing or invalid replacement must not fall back to an old token. The operator owns issuance, renewal, rotation and revocation.
- Define replace/delete/unavailable behavior and handle partial cross-store updates honestly.
- Document initialization, seal/unseal, persistent storage, restart behavior, identity rotation and backup responsibilities.
- Keep integration credentials out of logs, traces, images, browser storage and example configuration.

Use [OpenBao KV v2](openbao.md) with a dedicated installation prefix, fresh UUID references, create-only writes and read-back verification. Publish a replacement with a SQLite revision check; queue old and abandoned secrets for removal. Dedicated managers use operator-managed unseal; existing managers retain their established seal policy. Secret-manager availability must not be mistaken for application initialization state.

### Passkeys and installed dashboards

The [access design](access.md) defines the planned D06 security boundary. Allow anonymous ordinary household use on the LAN listener; require authentication for remote household access. Enforce permissions on the server. Use separate built-in-style documents for account, setup, settings and administration flows, without losing pending Whiteboard work.

Support [passkeys, passwords or either](access.md#authentication-methods). Configure the canonical HTTPS origin, RP ID and compatible origins before enrollment. Keep [ordinary sessions, personal reauthentication and administrative elevation](access.md#sessions-and-activity) distinct. External device presence is a later extension, not an authentication method.

### Account identity and profile pictures

**D06 — account control.** Place My Account beside the Settings gear in the dashboard header. Use a local person font icon labeled “Sign in” when anonymous. For a signed-in user, show their initials as text in a circular background, falling back to the person icon if initials are unavailable. Use CSS for contrast in day and night themes; do not generate or store initials images. Keep the control's accessible name (“My Account”), focus indicator and touch target independent of its contents. A small shield badge and accessible status indicate active administrative elevation, not simply the administrator role. Administration remains a separate navigation item visible only to administrators.

**D16a — optional profile picture.** My Account uses built-in styling and offers Change picture and, when applicable, Remove picture. A saved photo replaces the initials in the same header control. Missing, unavailable or removed pictures fall back to initials without shifting the header. Removal restores initials across sessions. No external avatar or image-processing service is involved.

**Choosing the crop**

1. Choose a local image or take a picture where supported. Respect image orientation. Show a large circular selection with the surrounding area dimmed. Drag to reposition the image and pinch or use a labeled zoom slider to scale it. Provide keyboard-operable positioning and zoom controls. Keep the circle inside the image bounds.
2. Show a separate, continuously updated **header-size preview** beside or below the editor. Render at the actual account control's CSS size (target about 48 CSS pixels), not at the editor or stored image size. Show it against light and dark backgrounds, including any normal badge placement. Keep the preview visible while adjusting on narrow screens. The editor and preview use the same crop; the preview must show the final downsampling and edge treatment, not just a scaled copy of the original photo.
3. Locally extract the selected square using Canvas, resize to 128 × 128 pixels, then apply an anti-aliased circular mask. Clear all pixels outside the circle, including hidden color data. Use that result for both the live preview and the PNG submitted on Save. Do not bake in a theme background. No image data leaves the device while choosing or adjusting a crop.
4. Save replaces the current picture only after server confirmation. Cancel discards the draft without uploading. On failure, keep the previous picture and allow retry or cancellation without reselecting the image. Release local image resources on replacement or exit. Only the cropped result is retained; a new crop from the original requires selecting it again.

**Storage and privacy.** Accept changes only for the authenticated account over HTTPS with CSRF protection. Bound the request before decoding, verify PNG format and dimensions, limit decoder memory and work, enforce the circular boundary and re-encode without metadata. Preserve partially transparent edge pixels without applying the mask twice. Store only the normalized PNG as a SQLite BLOB with the account. Protect reads, avoid stale or cross-account pictures after replacement or sign-out, and exclude image data and filenames from telemetry. The local chooser accepts JPEG, PNG and WebP up to 12 MiB, rejecting decoded images above 32 megapixels. Only a 128×128 non-interlaced RGBA8 PNG up to 64 KiB crosses the network. Use `png` 0.18.1 with two blocking worker slots and a 512 KiB decoder budget. Schema 12 stores a normalized BLOB and a fresh revision per replacement. Account and revision checks, no-store responses and same-origin tab notifications prevent reuse of cached pictures across account changes.

### Initial setup and reset

[Provision storage](bootstrap.md#provision-an-installation) explicitly with `ourpanel init`. Complete [first claim](access.md#first-claim) before external exposure. Require HTTPS for all installed browser access, including anonymous LAN use, and commit initial administration atomically. Never reopen setup on dependency failure. Subsequent [invitations and recovery](access.md#users-and-recovery) require administrator authorization or explicit host recovery when all administrators lose access.

### External access

Optional remote deployment uses the [remote listener](access.md#listeners-and-trust) with HTTPS and application-owned authentication, independent of tunnel or proxy provider. Never publish the anonymous LAN listener. Telemetry and secret-manager administrative interfaces remain private. Installation-specific network choices belong in private local notes; optional community deployment recipes belong in the [hardware and hosting guide](hardware.md).

## Release toggles and trunk-based development

Use short-lived PR branches and keep trunk buildable and deployable. Gate unfinished behavior with runtime release toggles at routes, actions and relevant background work.

- Centralize identifiers, defaults and resolution.
- Pass feature-specific decision types to functions that need them.
- Use nested types for parent/subfeature decisions and model real dependencies between features explicitly.
- Keep decisions consistent within an operation.
- Test enabled and disabled behavior by passing values directly.
- Track purpose, default and removal criteria; remove retired toggles and dead paths.
- Treat release state, authorization, configuration and health as separate concepts.

The [release adapter](development.md#release-toggles) uses OpenFeature with a startup-only TOML provider. Read `toggles.toml` beside the executable. Absence enables the shell, tasks and weather but not opt-in calendar editing and decorations; a present file enables only explicitly enabled entries. Invalid or unreadable configuration fails startup. Providers own refresh policy. A future live provider must publish coherent snapshots and supply one per operation rather than freezing a startup value. Flat keys are independent of Rust type names; disabling a parent suppresses its children. No external flag service is required. Release toggles do not reverse schema changes.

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

Plan both a standalone executable and a project-maintained OCI image using the same server and [bootstrap format](access.md#listeners-and-trust). Support a non-root container with a read-only root filesystem and [writable persistent mounts](storage.md#filesystem-and-container-checklist). Public image distribution requires separate release approval. Provide a reference Podman/Quadlet deployment and community hosting recipes in [hardware.md](hardware.md). These examples do not restrict supported hosting to one platform. Persistent data and secrets remain outside replaceable images. Updates need health verification, revision tracking and rollback documentation.

Registry selection and deployment automation are open decisions. Routine app updates do not require access to the hosting platform's management interface.

Development tasks start/stop the local stack, report readiness and show logs. Normal teardown preserves data; destructive reset is explicit. Keep development bindings local by default and use synthetic data.

### Administrator-initiated updates (post-Christmas)

Plan for an operator-enabled update path for the main server executable only. Support standalone installations and containers that start the executable from a persistent, writable **directory**. A single-file bind mount does not support replacing that directory entry. Do not infer permission from writability. Immutable deployments can report an available version but leave installation to their deployment manager. Never require a container runtime socket.

Require elevated administration to install. Show installed and available versions and release notes. Select a compatible GitHub Release artifact and verify its signature against a trusted release key before use. Check schema and configuration compatibility, drain work with a bounded deadline, retain the previous version and replace the executable atomically on the same filesystem. Keep themes, settings, credentials and data outside the replacement boundary.

A stable launcher or external supervisor must be able to detect a failed start independently of the new executable. Check readiness and revision before declaring success. Roll back automatically only when the previous version can safely read the resulting state; otherwise stop and provide recovery instructions. Define the release signing and key rotation process, supervisor contract, target platforms and rollback window before implementation. This does not authorize artifact publication or deployment.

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
