# OurPanel Christmas release tracker

Deliver the in-home Today/calendar page and panel-local persistent whiteboard described in [plan.md](plan.md). Follow [development guidelines](../AGENTS.md) for implementation and review.

**Status:** The runnable foundation and typed operation scopes are merged. [PR #8](https://github.com/wekempf/OurPanel/pull/8) added opt-in OTLP export and the local development stack. Hosted checks pass with strict branch protection. Typed runtime release decisions are merged. Outbound resilience is merged. Today previews a read-only synthetic calendar. Whiteboard supports temporary local drawing. Live calendar integration, installed board wiring and production deployment tooling remain unimplemented. Exploratory-testing instructions exist; browser tooling and runtime validation remain incomplete.

## Post-release contextual pages — Household review

- [x] Keep Admin navigation through transient identity failures, return to verification after inactivity, and clear private invitation material on lock. A disposable Chromium check simulated consecutive 503 responses and idle expiry, verified removal of the link and QR, then reentered Administration and replaced the invitation.
- [x] Explain the home connection requirement and support reopening a different invitation in the same tab. A mobile WebKit fixture checked a missing link, rejected the replaced link and enrolled a new member with the replacement. The public listener still denies enrollment.
- [x] Household confirmed wall-panel connectivity after local DNS correction. A clean Edge session reached the LAN enrollment document with normal name resolution.
- [x] Bundle 63 built-in calendar icons independently of installed emoji fonts. The disposable household check verified local Cheer practice artwork on Family and iCloud events. Month screenshots at 1080×1920, 1920×1080 and 390×844 confirmed the megaphone. The updated trial passed 346 Rust tests, 77 frontend tests, five Python checks and 19 browser scenarios, plus an isolated rollout rehearsal and LAN/public artwork checks.
- [x] Confirmed the updated calendar icons display correctly on the physical wall panel.
- [ ] Verify a physical phone camera handoff and independently explore the committed build.
- [x] Replace weather, time zone, calendar visibility, details, entry editor, My calendars, picture crop and Sleep & photos dialogs with in-document pages. Keep installed Settings over the originating view without storing private drafts in history.
- [x] Edit a task in its list, with one Save and a separate Revert action. Keep sign-in policy, usernames and passkey names read-only until edited. Save Event and Day independently. Disposable Chromium checks at five sizes verified rotation, conflict handling, task drafts under Settings and that a failed Day save never resubmits a successful event write.
- [x] Apply valid temporary theme choices and display names without a separate Save. Keep explicit actions for publication, sharing, credentials and destructive changes.
- [x] `mise run check`, calendar and appearance scenarios, and synthetic Chromium navigation through nested pages at six sizes from 320×640 to 1920×1080. Mobile WebKit checked sign-in, Settings → Sleep & photos, rotation, browser Back and time zone navigation.
- [x] Use one destructive confirmation with explicit actions, Cancel focused first and tap-outside dismissal. Verified task, Whiteboard, calendar and passkey confirmations at five viewport sizes, including rotation. Keep non-destructive permission reviews inline.
- [x] Provide sign-in recovery independent of the account script. The disposable two-browser check blocks the account script once and verifies recovery using the HTML reload link. A separate synthetic 1080×1920 touch check blocked the session module, recovered, elevated, checked administrator grant validation and created a member invitation.
- [x] Final verification: `mise run check` (268 fast tests), 25 HTTP tests, 19 Playwright scenarios, the two-browser disposable household check and a mobile WebKit task add/edit/revert check passed. Rehearsed the schema-compatible image, verified encrypted restore and checked access restrictions after trial publication.
- [ ] Verify sign-in recovery on physical hardware. A blocked module reproduces the loading symptom, but the cause on the device is unconfirmed.
- [ ] Review on physical devices, including keyboard layout, draft handling, account returns across document loads and persistence exceptions.

## Post-release calendar follow-up — In progress

The [calendar editing](calendar-roadmap.md#creating-and-changing-events) and [artwork](themes.md#household-schedules-and-calendar-icons) review builds on D04, D05b/c and D13. The opt-in editor adds provider writes outside the Christmas release scope.

- [x] Separate browser default and expiring choice. The focused appearance scenario verifies midnight rollover without losing the drawing.
- [x] Exercise SQLite schedules, independent date and series icons, an occurrence exception, multi-weekday repeats and signed-out editing denial in the disposable fixture. `mise run demo -- --check` verifies separate theme and icon choices after reload.
- [x] Disposable browser check: create weekly events, override and delete an occurrence, delete a series, hide private events on sign-out and add a Family event from a designated panel. Local and loopback CalDAV sources only.
- [x] `mise run check` and `mise run demo -- --check` passed locally. The disposable browser returned 409 for stale deletes against both sources, 403 for an ordinary guest mutation, and no horizontal overflow at 320, 915, 1080 and 1920 CSS pixels.
- [x] Combined Event and Day editor: a synthetic dentist appointment and independent cake icon survived a single save and reload. Both icon grids scrolled vertically with Save visible at four viewport sizes.
- [x] Cross-view refresh regression: warm Day, create an all-day appointment in Month and open it in Day without manual refresh. Disposable Chromium, four calendar cache integration tests and `mise run check` passed. Expiry retains the last successful data during provider outages.
- [x] Disposable demo: edit an existing simulated iCloud event after signing out on a registered panel, then verify read-only access without the panel cookie. Coalesce concurrent session proof reads and retry a transient 503 once, never the calendar mutation.
- [x] Synthetic browser verification: link a Family login, select a private calendar, save an event and filter it across the dashboard. A second account could see it only when shared, with read-only access. Separate login, disconnection and five viewport checks passed. WebKit accepted both the passkey challenge and password sign-in after the origin-policy fix.
- [x] Chromium: checked the compact header, weather alignment and Month event dots at eight sizes from 320×640 through 1920×1080. Verified adjacent dates and the night time marker with computed colors. The cross-tab time-zone scenario passed; installed floating and all-day details stayed consistent. Narrow Week still scrolls hour labels out of view.
- [ ] Household review, PR checks and opt-in provider verification. Keep `calendar_editing` disabled by default.

## Post-release sleep mode and remote access — Household review

Depends on the installed shell and panel designation. The `sleep_mode` gate defaults off. [Household controls](household.md#sleep--photos) · [Photo credits](photos.md)

- [x] Bundle 24 local photographs with source and redistribution terms; inspect portrait crops.
- [x] Verify tap, long press, keyboard, adjustable idle entry, slide changes, deletion, restoration and empty collection with disposable Chromium. Check held gestures, event drafts, expanded calendar and whiteboard ink across sleep and wake.
- [x] Local `mise run check` (182 Rust, 77 frontend and five Python tests), acceptance TypeScript and demo check passed. Seven viewport sizes from 320×640 to 1920×1080 including 1080×1920. Verify brief wake prompt and reversible touch swipes in Chromium; exercise duplicate-free shuffle and stable wraparound in unit tests.
- [x] Add a private shared photo collection, schema 16, bounded JPEG normalization, multi-select uploads and reversible removal. Verify duplicate-free swiping, photo metadata removal and size limits. Final fast checks: 186 Rust, 77 frontend, five Python.
- [x] Exercise two loopback HTTPS listeners with the same canonical origin, separate browsers and a synthetic passkey. Verify remote sign-in, anonymous household denial, absent LAN-only routes, phone uploads, panel visibility, delete and restore. Rehearse migration on an isolated copy before upgrade.
- [x] Share one standalone app identity, Apple Home Screen title and icons across documents without changing browser titles. Three targeted HTTP tests and Chromium manifest checks on Today, Settings and Whiteboard passed. Verified served metadata and icon bytes over HTTPS.
- [x] iPhone Home Screen installation and app identity confirmed.
- [x] Verify HTTPS and sign-in redirection off-network, denial of anonymous household data and exclusion of LAN-only management routes. Confirm navigation to Tasks from the installed phone app on cellular data.
- [ ] Confirm Android installation, live photo synchronization, physical touch and household acceptance before removing any release gate. PR checks pending.

## Release scope

- Three required scheduled themes: December Christmas, January New Year’s and a configurable annual birthday override. These are not contingent on landscape support.
- Portrait-optimized, touch-friendly Today and Whiteboard pages for in-home dashboards. Responsive checks start with D03. Full landscape support is a Christmas stretch goal: prioritize it as time permits without blocking the portrait release. Carry unfinished work forward. See [hardware.md](hardware.md) for community compatibility-report guidance; personal validation targets stay in private local notes.
- One private, read-only family iCloud calendar with cached data and honest sync status.
- Persistent shared drawing, including failure feedback and protection against lost/stale saves.
- First-run setup, protected calendar settings, passkey-capable administration and authorized reset.
- Local deployment, startup/restart behavior, observability, resilience and verification.
- Include the account icon and initials in D06. Schedule [D16a profile pictures](#d16a--profile-pictures) separately after required work, before weather; photo uploads do not block release.
- Last priority, time permitting: [D17 weather and idle animation](#d17--weather-and-idle-animation-christmas-stretch). Attempt after required work is ready but before final sign-off. Defer without blocking Christmas if necessary.

[PWA installability](plan.md#installable-web-app) is a separate planned deliverable, not a Christmas release requirement. It does not depend on remote access. Personal mobile access, additional organizer features and extension infrastructure follow in subsequent releases. Cached data still requires the application server and local network.

## Tracking

- `[ ]` means incomplete; `[x]` means accepted and complete.
- Status is `Not started`, `In progress`, `Blocked`, `In review`, or `Done`.
- Each PR updates its checklist and records verification evidence. Code existing is not sufficient evidence of completion.
- Split large deliverables using suffixes such as `D10a` and `D10b`; preserve dependencies and references.
- Dependencies determine readiness. Independent work may proceed in parallel.
- Resolve the relevant implementation decisions before choosing libraries or protocols. Obtain approval for architectural changes and scope changes.

| Done | ID | Deliverable | Depends on | Status | PR / evidence |
|---|---|---|---|---|---|
| [x] | D01 | Runnable foundation and fast checks | A1, A12 (D01 decisions resolved) | Done | [PR #2](https://github.com/wekempf/OurPanel/pull/2); [hosted build and coverage](https://github.com/wekempf/OurPanel/actions/runs/49651264023) |
| [x] | D01a | Typed telemetry API and operation scopes | D01, A8 | Done | [PR #7](https://github.com/wekempf/OurPanel/pull/7); [local verification](#d01a--typed-operation-scopes) |
| [x] | D01b | OTEL export and lifecycle | D01a, A8 | Done | [PR #8](https://github.com/wekempf/OurPanel/pull/8); [local verification](#d01b--otlp-export-and-lifecycle) |
| [x] | D01c | Local container stack and tasks | D01b, A7, A9 | Done | [PR #8](https://github.com/wekempf/OurPanel/pull/8); [local verification](#d01c--local-stack) |
| [x] | D01d | Typed runtime release decisions | D01, A11 | Done | [PR #10](https://github.com/wekempf/OurPanel/pull/10); [hosted checks](https://github.com/wekempf/OurPanel/actions/runs/49822292550); [local verification](#d01d--release-profile-verification) |
| [x] | D01e | Reusable outbound resilience | D01a, A14 | Done | [PR #11](https://github.com/wekempf/OurPanel/pull/11); [hosted checks](https://github.com/wekempf/OurPanel/actions/runs/49833993298); [local verification](#d01e--outbound-verification) |
| [x] | D01f | Conventional Commit enforcement | D01 | Done | [PR #9](https://github.com/wekempf/OurPanel/pull/9); [hosted verification](#d01f--commit-policy-verification) |
| [ ] | D01g | Request Dependabot rebases | D01f | In review | [Verification](#d01g--dependabot-rebase-requests) |
| [x] | D02 | Touch-first application shell | D01, D01d | Done | [PR #12](https://github.com/wekempf/OurPanel/pull/12), [hosted checks](https://github.com/wekempf/OurPanel/actions/runs/49860442289), [local verification](#d02--shell-verification) |
| [ ] | D02a | Review-focused test and coverage reporting | D02, A1 | In progress | [Verification](#d02a--reporting-verification) |
| [ ] | D03 | Fixture browser-test harness | D02a, A1 | In progress | [Acceptance guide](acceptance.md), [verification](#d03--harness-verification) |
| [ ] | D04 | Today page with synthetic events | D02 | In progress | [PR #17 merged](https://github.com/wekempf/OurPanel/pull/17), [verification](#d04--calendar-verification); remaining acceptance checks below |
| [x] | D05 | Local whiteboard interaction | D02, D03, A5 | Done | [PR #18](https://github.com/wekempf/OurPanel/pull/18), [Local verification](#d05--drawing-verification) |
| [ ] | D05a | Adaptive shell and landscape layouts (stretch) | D03–D05 | In review | [Shell layout](../web/assets/shell.css); physical checks pending |
| [x] | D05b | Theme system and appearance settings | D02, D03, A15 | Done | [PR #23](https://github.com/wekempf/OurPanel/pull/23), [verification](#d05b--theme-verification) |
| [x] | D05c | Christmas, New Year’s and birthday packages | D05b | Done | [PR #23](https://github.com/wekempf/OurPanel/pull/23), [verification](#d05c--seasonal-verification) |
| [ ] | D06 | Setup and access protection | D06a–D06j | In progress | [Design](access.md), [acceptance](#d06--setup-and-access-protection) |
| [x] | D06a | Secure development and test environment | D02, D03 fixture, A2 | Done | [PR #24](https://github.com/wekempf/OurPanel/pull/24), [verification](#d06a--secure-fixture-verification) |
| [x] | D06b | SQLite infrastructure and migrations | D01, A3 | Done | [PR #25](https://github.com/wekempf/OurPanel/pull/25), [verification](#d06b--sqlite-verification), [hosted checks](https://github.com/wekempf/OurPanel/actions/runs/50863084105) |
| [x] | D06c | Bootstrap configuration, listeners and TLS | D06a, A2 | Done | [PR #26](https://github.com/wekempf/OurPanel/pull/26), [configuration](bootstrap.md), [verification](#d06c--listener-verification) |
| [x] | D06d | User identity, roles and lifecycle | D06b, A2 | Done | [PR #27](https://github.com/wekempf/OurPanel/pull/27), [verification](#d06d--account-verification) |
| [ ] | D06e | Sessions, authorization and CSRF | D06c, D06d | In review | [Access design](access.md#sessions-and-activity), [local verification](#d06e--session-verification) |
| [ ] | D06f | Password authentication and throttling | D06e | In review | [Policy](access.md#passwords), [adapter verification](../tests/passwords.rs) |
| [ ] | D06g | Passkey enrollment and authentication | D06e, D06f | In review | [Passkeys](access.md#passkeys), [adapter checks](../tests/passkeys.rs) |
| [ ] | D06h | First-run setup and initial administrator | D06f, D06g | In review | [Provisioning](bootstrap.md#provision-an-installation), [CLI checks](../tests/installation.rs) |
| [ ] | D06i | Invitations, accounts and administration | D06h | In progress | [Personal account boundary](access.md#session-integration-boundary), [HTTP checks](../tests/account_http.rs), [enrollment checks](../tests/administration.rs) |
| [ ] | D06j | Recovery and operational verification | D06i | In progress | [Recovery procedure](bootstrap.md#recover-administrator-access), [transaction checks](../tests/administration.rs) |
| [x] | D07 | Whiteboard storage adapter | D05, A5 | Done | [IndexedDB adapter](../web/assets/board-storage.ts), [format tests](../web/tests/board-storage.test.ts) |
| [ ] | D08 | Whiteboard save/restore | D05, D06, D07 | In review | [Save coordinator](../web/assets/board-save.ts), [tests](../web/tests/board-save.test.ts), [panel access](../tests/panel_http.rs) |
| [ ] | D09 | Calendar normalization and recurrence | D04, A4 | In review | [Normalizer](../src/adapters/ical.rs), [synthetic checks](../src/adapters/ical/tests.rs) |
| [ ] | D10 | Private CalDAV discovery/read adapter | D09, D01e, A4 | In review | [XML codec](../src/adapters/caldav.rs), [transport](../src/adapters/caldav/icloud.rs), [loopback checks](../tests/caldav.rs) |
| [ ] | D11 | Protected calendar configuration storage | D06, A3 | In review | [Service token reader](../src/adapters/openbao.rs), [file checks](../tests/openbao.rs) |
| [ ] | D12 | Calendar connection settings | D03, D10, D11 | In review | [Connection UI](../web/assets/connection.ts), [synthetic server](../examples/calendar_fixture.rs) |
| [ ] | D13 | Refresh/cache and live Today wiring | D04, D09–D12, A3, A4 | In review | [Worker](../src/application/feed.rs), [cache](storage.md#calendar-windows); live verification pending |
| [ ] | D14 | Exploratory testing skill | D03, A6 | In progress | [CLI dry-run](acceptance.md#interactive-exploration) passed; interactive prompt reload pending |
| [ ] | D15 | Deployment and kiosk runbook | D06, A2, A7 | In review | [Runbook](hardware/installation.md); host checks pending |
| [ ] | D16 | Physical acceptance and release | D01a–D01e, D05c, D08, D13–D15 | In progress | [Household guide](household.md); synthetic checks only |
| [ ] | D16a | Profile pictures with live crop preview | D06, A17 | In review | [Design and limits](plan.md#account-identity-and-profile-pictures), [editor](../web/assets/crop.ts) |
| [ ] | D17 | Weather indicator and details | D05c, D08, D13, A16 | In review | [Optional weather](bootstrap.md#optional-weather); idle effects deferred |

## Implementation decisions to resolve

These are concrete implementation questions, not competing architecture proposals. Record their resolution here before the affected work begins.

| ID | Established direction | Remaining decisions |
|---|---|---|
| A1 | D01 resolved: standard Cargo/rustfmt/Clippy commands, cargo-llvm-cov 0.9.4, separate hosted Linux check/coverage jobs; no percentage gate. D01f: Lefthook 2.3.2, cocogitto 7.0.0, shared Python-standard-library policy/check scripts, explicit mise-based installation | D02: mise-managed Node.js, npm lockfile, Vite and TypeScript; [embedded default theme](themes.md). D02a: Nextest, unittest-xml-reporting and Node JUnit, LLVM, coverage.py and V8 line coverage, GitHub summaries, isolated test comments and Codecov. D03 resolved: Playwright Test, playwright-bdd, a standalone Rust fixture and a separate Chromium CI job. Acceptance tests are a required branch check. |
| A2 | [Access design](access.md): separate LAN and remote listeners, HTTPS authentication, WebAuthn and Argon2id policy, persistent sessions, elevation, CSRF and authorized recovery | Resolve the implementation questions in each [D06 slice](#d06--setup-and-access-protection) before starting that work. |
| A3 | [Bundled SQLite via tokio-rusqlite](plan.md#persistence-and-configuration), one writer and two readers, bounded admission, WAL and full synchronous durability. [Native transactional migrations](plan.md#sqlite-migrations) with embedded SQL and validated history. [Verified pre-upgrade backup and restore to a fresh path](storage.md). UI-owned settings, OpenBao adapter, alternate-store boundary. | Stroke layout before D07, manager authentication/policies, bootstrap schema and coordinated secret-store recovery |
| A4 | Private read-only CalDAV, normalized events, bounded queries/recurrence. D04: Jiff for server-side time calculations and FullCalendar 7.1.5 Standard for display. [Device timezone by default, optional per-browser pin](plan.md#display-timezone). [Unrestricted browsing with bounded queries](plan.md#calendar-browsing). Server-owned [five-minute and manual refresh](plan.md#calendar-connection-and-refresh) in D13. D09: `vparser` 1.2.2, `occur` 0.2.1 and [bounded partial reads](plan.md#calendar-connection-and-refresh). D10: `roxmltree` 0.21.3 for bounded XML. [Validated HTTPS destinations](plan.md#calendar-connection-and-refresh) with automatic redirects disabled. | [Bounded projections](storage.md#calendar-windows), five-minute server schedule |
| A5 | D05 resolved: [ordered strokes on adaptive white paper](plan.md#whiteboard), eight colors, three widths, flip-to-erase pen, bounded ink, undo/redo, confirmed clear, expansion and in-memory navigation. [Panel storage](plan.md#panel-persistence-d07d08): bounded versioned JSON in IndexedDB, atomic revision checks, Web Locks, immediate saves and five-second checkpoints. | D08: verify storage failures, persistence and secondary-tab behavior. |
| A6 | Adaptive Playwright CLI exploration through `/explore` | CLI/package/version, fixture launch commands and runtime verification |
| A7 | Portable executable/OCI deployment; rootless development containers with a read-only non-root app; reference Podman/Quadlet tooling | D15: production permissions, LAN hostname/TLS, startup, kiosk management and reference-host details |
| A8 | Native OpenTelemetry Rust 0.33.x; [typed scopes](development.md#typed-telemetry) and [opt-in OTLP/HTTP protobuf export](development.md#otlp-export) | D01a and D01b decisions resolved |
| A9 | [Local stack](development.md#local-development-stack): mise, podman-compose 1.6.0, Collector and in-memory Aspire Dashboard | Production backend configuration, resource limits and retention |
| A10 | GitHub Actions builds and OCI deployment support | Operator-controlled local builds and rollback; no registry publication or automatic deployment |
| A11 | [Release profiles](development.md#release-toggles): OpenFeature, startup-only TOML beside the executable, missing file uses feature defaults, omitted keys in a present file disabled, parent wins, invalid input fails startup | Resolved for D01d. Future deployment tooling must require the safe profile. |
| A12 | D01 resolved: Tokio, loopback default, typed startup/serve errors, SIGINT/SIGTERM with 10-second graceful drain; no application jobs | Job supervision, integration cancellation, blocking execution and broader error boundaries deferred to affected operations |
| A13 | Rust 1.97.1 pinned for D01; locked dependencies and reproducible application builds; MIT project license recorded in `LICENSE` and Cargo metadata | Broader support policy, dependency/asset checks and release artifact policy |
| A14 | [Outbound policy](plan.md#resilience): Tower Resilience, Tokio deadlines and capacity, one breaker per connection counting logical operations | Resolved for D01e. Paused Tokio time and zero-duration recovery tests; separate loopback HTTP verification. |
| A15 | Resolved: [trusted CSS packages](themes.md), metadata-only TOML, local assets, stable IDs, month and annual day containers, event-driven discovery. Browser-local preference overrides the day and month schedule on the selection date. Use the effective display zone independently of day/night. | D05c supplies three optional packages. Future executable themes and multi-package scheduling need separate decisions. |
| A16 | Centered header weather separate from the time and date, no navigation item; weather-responsive CSS only during inactivity | Open-Meteo, operator-supplied approximate location and units, shared 15-minute refresh with A14. Theme state and idle timing deferred. |
| A17 | Browser-local crop, live header-size preview, transparent 128 × 128 PNG, private SQLite storage | `png` 0.18.1, two bounded workers, 64 KiB upload, account-specific revision reads. See [limits](plan.md#account-identity-and-profile-pictures). |

## Definition of done for every PR

- [ ] Narrow purpose, short-lived branch, independently buildable/testable result.
- [ ] Relevant decisions resolved; architecture/scope changes approved.
- [ ] Unfinished behavior gated at server/action/job boundaries where necessary; both release states tested and removal criteria recorded.
- [ ] Formatting/linting and fast offline unit tests pass.
- [ ] Meaningful behavior/error/invariant tests added; coverage reviewed without a numeric gate.
- [ ] Adapter/browser checks use isolated resources and synthetic data; live-provider checks remain opt-in.
- [ ] Secrets and private content excluded from code, diagnostics and test artifacts.
- [ ] Observable operations use the typed telemetry API once available.
- [ ] Data compatibility, error behavior and operational changes documented where relevant.
- [ ] Tracker updated with PR reference and verification commands/results.

## Acceptance checklists

### D01 — Runnable foundation and fast checks

- [x] Create one Rust package with minimal Axum server, Askama page and health endpoint.
- [x] Document toolchain and local build/run/check commands in [development.md](development.md).
- [x] Add GitHub Actions build/check workflow without deployment credentials or homelab access for PR jobs; syntax and commands verified locally.
- [x] Distinguish pure unit tests from HTTP adapter tests; unit path performs no network I/O.
- [x] Produce a coverage report and record baseline unit runtime without a numeric gate.
- [x] Keep initial scope to executable composition, page/health behavior and quality checks.
- [x] Review the implementation and resolve identified D01 issues.
- [x] Observe the hosted workflow after publication before marking D01 Done.

### D01a — Typed telemetry API

- [x] Define semantic operations/outcomes and centralize names, attributes, severity, units and bounded labels.
- [x] Instrument startup and a representative operation; other features adopt the API as they land.
- [x] Keep domain behavior independent of telemetry effects.
- [x] Correctly propagate async context and distinguish success, failure and cancellation.
- [x] Test observable telemetry semantics with isolated in-memory/no-op facilities.

### D01b — OTEL export

- [x] Configure logs, traces and metrics explicitly, including correlation and service identity.
- [x] Keep standard OTLP destination/auth/resource configuration outside domain code.
- [x] Bound queues, retries and shutdown flush; unavailable sinks do not indefinitely block app operation.
- [x] Redact private data and constrain metric cardinality.
- [x] Verify actual signals using a controlled receiver in separate integration tests.

### D01c — Local containers and tasks

- [x] Provide mise tasks for app, Collector and Aspire Dashboard through Podman Compose with an explicit provider.
- [x] Build an OCI image without private configuration or secrets; define runtime data/identity permissions.
- [x] Pin compatible versions and surface readiness failures clearly.
- [x] Use synthetic development data and local-only bindings by default.
- [x] Verify all three telemetry signals in the development backend.
- [x] Preserve persistent data during normal teardown; provide a separate explicit reset action.
- [x] Document ports/resources; keep bare app and unit tests independent of the stack.

### D01d — Runtime release decisions

- [x] Resolve A11 before selecting provider/configuration implementation.
- [x] Use distinct feature-specific types, explicit defaults and valid parent/subfeature combinations.
- [x] Pass resolved values into pure functions; test behavior without providers.
- [x] Independently test provider resolution, malformed/missing data and refresh behavior.
- [x] Preserve consistent decisions within requests/operations.
- [x] Demonstrate disabled server routes/actions/jobs, not just hidden navigation.
- [x] Document purpose/default/removal criteria and safe versus upcoming release profiles.

### D01e — Outbound resilience

- [x] Select maintained components against A14 and keep their composition narrow/reusable.
- [x] Implement typed classification, attempt/total deadlines, bounded backoff/jitter and cancellation.
- [x] Define shared breaker scope, limited half-open probes and attempt/operation accounting.
- [x] Prevent retry amplification and unsafe write replay.
- [x] Emit typed outcome/state telemetry without private payloads.
- [x] Use deterministic unit tests and separate local-server tests for actual timeout/failure behavior.

### D01f — Conventional Commit enforcement

Developer-workflow follow-up to D01, separate from application functionality.

- [x] Select lightweight validation tooling and define the accepted Conventional Commit format consistently with `AGENTS.md`.
- [x] Provide versioned commit-message validation and an explicit, documented local hook installation command; do not silently change contributors' Git configuration.
- [x] Validate accepted/rejected messages with fast isolated tests and actionable error feedback.
- [x] Configure the same policy in CI; define merge-commit/PR policy explicitly.
- [x] Verify installation and a real local commit rejection in an isolated temporary repository.
- [x] Restore strict required checks and verify branch protection through GitHub's API.
- [x] Observe hosted workflow checks before claiming end-to-end enforcement.

### D01g — Dependabot rebase requests

[Rebase requests](development.md#keeping-dependabot-prs-current) avoid generated branch-update merge messages under strict up-to-date checks. A read-only comparison against hosted PRs selected behind PR #21 and skipped #20. Live verification requires the maintainer secret and a push to `main` after publication.

- [x] Check bot and repository identity, stale runs, head changes and duplicate requests locally.
- [ ] Verify an automated comment triggers a Dependabot rebase and fresh PR checks without merging the PR.

### D02 — Application shell

- [x] Render Today/Whiteboard navigation and shared layout server-side.
- [x] Provide readable portrait-optimized layout, generous controls, semantic labels and keyboard focus. Keep layout structure adaptable rather than encoding one device's dimensions/orientation into domain behavior.
- [x] Serve local assets with only necessary TypeScript-generated JavaScript.
- [x] Support clean drawing-component mount/unmount behavior during navigation.
- [x] Establish coherent empty/loading/error presentation.

### D02a — Test and coverage reporting

- [x] Use the same Nextest command locally and in CI; compare warm checks and retain doctests.
- [x] Report individual Rust, Python and frontend outcomes, timings, slowest tests and failure/skip diagnostics once per suite.
- [x] Generate per-file HTML and LCOV, including untouched application files, without coverage or duration gates.
- [ ] Verify hosted summaries and one updated test comment, isolated from PR code.
- [ ] Verify Codecov flags, base and patch comparisons, highlighted lines, test analytics and the coverage comment against a recorded base.

### D03 — Browser-test harness

- [ ] Start/stop an isolated fixture-backed application through the approved browser runner.
- [ ] Cover navigation in portrait and landscape with Chromium smoke checks. Resize the same session without reloading, including narrow phone widths and short landscape heights.
- [ ] Keep test state separate from developer data and production credentials.
- [ ] Wait for observable states rather than arbitrary sleeps; retain only safe artifacts.
- [x] Keep browser installation/execution separate from the fast unit suite, including pre-commit.
- [x] Document Gherkin contributions and the reusable step vocabulary.
- [ ] Verify Cucumber HTML with step outcomes, JUnit scenario timings and failure-only diagnostics in CI.

### D04 — Fixture-backed Today page

- [x] Model timed/all-day events explicitly; pure projection takes supplied time/timezone.
- [ ] Verify the header timezone picker, `* (device)` choice and `*` header marker. Pin the current zone, then change the device zone. Only device mode should follow the change. Keep the clock, date, calendar and rollover consistent without shifting all-day dates.
- [x] Render realistic, clearly identified synthetic events.
- [x] Distinguish single events, weekly repeats and modified occurrences in the sample calendar. Show the schedule and any exception in event details.
- [ ] Demonstrate manual refresh with sample data only. Verify progress and sample refresh time without resizing or shifting toolbar controls, including on narrow screens. Never report a live sync.
- [x] Open on the current month. Verify past and future navigation and events overlapping the visible grid, including dates from adjacent months. Switch between Month, Week and Day with touch-friendly segmented controls. Navigate periods, open a date and return to today.
- [ ] Show full event details in a dismissible, read-only panel. Cover empty days, crowded dates, long titles and overlapping events.
- [ ] Expand and restore the calendar without browser fullscreen or losing the selected date, view or scroll position.
- [x] Unit-test sorting, midnight, all-day/multi-day boundaries and DST-relevant dates.
- [ ] Verify all three calendar views with realistic event density in both orientations. Check long titles, scrolling, readable text and access to navigation on narrow and short screens.

### D05 — Local drawing

- [x] Implement approved small tool set with smooth local pointer input.
- [x] Avoid per-movement network calls and continuous idle rendering.
- [x] Rotate and resize after drawing. Preserve unsaved strokes and logical dimensions, verify new strokes land under the pointer and keep tools reachable.
- [x] Suppress drawing gestures only on the canvas; handle pointer cancellation.
- [x] Clean up listeners on navigation and explicitly indicate temporary drawings until D08.
- [x] Browser-test visible strokes/tools and navigation; retain physical touch checks for D16.

### D05a — Adaptive shell and landscape layouts (Christmas stretch)

- [x] Use the populated Today and Whiteboard pages to tune spacing, header height and content density. Move default navigation between a portrait bottom bar and a landscape left rail without reloading.
- [ ] Verify day and night in both orientations, including background crops, transitions, reduced motion and dynamic resize. Preserve the selected scheme, active page, focus and unfinished work.
- [ ] Check large dashboards, narrow phones, short landscape viewports and split windows. Avoid clipped controls and horizontal page scrolling; keep touch targets usable.
- [ ] Apply the same checks to setup, settings and other later screens as they land. Record remaining limitations for D16; shell navigation alone does not establish full landscape support.

Chromium resized the same document between 1080×1920, 1920×1080, 640×320, 320×640, 768×1024 and 1024×768. Month, Week, a marked Whiteboard and appearance settings switched navigation without horizontal page overflow. Calendar and pen focus survived resizing with reduced motion; the board retained undo and expanded without a rail. Long settings pages still require scrolling. These synthetic day and night checks do not establish physical touch mapping or complete account-screen coverage.

### D05b — Theme system and appearance settings (required)

- [x] Discover optional CSS packages at startup, on stale Settings requests and on missing IDs. Deduplicate copies and links by stable ID and reject ambiguous schedules.
- [x] Move display mode to Settings, offer a preferred theme picker with previews and show the active theme and reason.
- [x] Preserve preferences locally and apply day, month and preferred fallback in the display timezone. Verify a manual override through midnight without losing work.
- [x] Verify missing and malformed package fallback and recovery, timezone changes and wake.

### D05c — Seasonal packages (required)

- [x] Provide distinct Christmas, New Year’s and personalizable birthday designs without rebuilding the executable. Document installation and retain asset licenses.
- [x] Apply Christmas throughout December and New Year’s throughout January. On the configured birthday, override the monthly theme for that day only. Use the base theme outside scheduled dates.
- [x] Use supplied dates and synthetic personalization to test the year boundary, birthday override, next-day restoration and fallback. Verify rollover on a running dashboard and after waking from sleep.
- [x] Check all three designs in day and night modes on Today and Whiteboard, including readability, navigation, reduced motion and preservation of unsaved work.

### D06 — Setup and access protection

Use the [access design](access.md). Keep each slice independently reviewable. Gate incomplete behavior, including routes and background work. Never expose private data through a disabled protection path. Verify the combined policy before marking D06 complete.

#### D06a — Secure development and test environment

- [x] Provide a documented loopback-only interactive HTTPS task with explicit developer trust setup. Keep bare startup and fast tests independent of certificate tools and containers.
- [x] Exercise synthetic LAN, remote and proxy paths with disposable certificate trust and a Chromium virtual authenticator locally and in CI. Verify registration, assertion, untrusted CA and wrong-host rejection without bypassing TLS validation.
- [x] Verify cleanup on failure, no system trust changes and no keys or sensitive browser state in retained artifacts.

#### D06b — SQLite infrastructure and migrations

- [x] Establish the SQLite adapter. Verify bounded admission, concurrent claims, cancellation during writes, shutdown and backup restoration.
- [x] Exercise [native migrations](plan.md#sqlite-migrations) on new, current and older databases. Verify pre-upgrade backup, full batch rollback including history and version, and safe startup refusal on failed backup, altered or missing history, and newer schemas.

#### D06c — Bootstrap configuration, listeners and TLS

- [x] Settle bootstrap schema, pre-setup host validation, proxy headers, TLS trust roots and reload intervals. Verify safe defaults, invalid input, listener isolation and direct-origin rejection.
- [x] Test native TLS renewal, invalid replacement, handshake limits, expiry reporting and bounded shutdown with both listeners running.

#### D06d — Identity, roles and lifecycle

- [x] Verify role permissions, invitation, activation, disablement, reactivation and deletion. Protect the last active administrator under concurrent changes. Keep shared content intact.

#### D06e — Sessions, authorization and CSRF

- [x] Confirm [elevation bounds](access.md#sessions-and-activity) and [kiosk navigation sequencing](access.md#access-and-identity). Keep dashboard navigation unchanged until D08.
- [x] Verify server-side access, origin and CSRF checks on direct requests, forms, HTMX and scripted actions, including anonymous mutations. Reject untrusted forwarding and insecure account access.
- [x] Verify cookie policy, rotation, revocation, restart, personal reauthentication and expiry. Distinguish activity from background work. Keep remote private content unavailable pending authentication.
- [ ] Verify the integrated security documents and expiry UX with D06i and D08 before enabling dashboard links.

#### D06f — Password authentication and throttling

- [x] Resolve blocklist, character counting and throttle accounting. Test policy changes, generic failures, backoff and recovery without disabling passkeys.
- [x] Verify production-cost Argon2id parameters, salt independence, verifier bounds, rehash and shared concurrency limits in focused adapter tests.

Local evidence: `mise run check` (121 Rust, 43 Node, five Python) and `cargo test --test passwords` (three focused integrations). Password checks are independent of sessions and passkeys. Browser sign-in and mixed-policy verification follow when the installed routes are available.

#### D06g — Passkeys

- [x] Confirm discoverable credential support. Test server-verified enrollment and sign-in, user verification, RP ID and origin restrictions, replay rejection and username-first fallback.
- [x] Verify multiple labeled credentials, individual revocation and last-permitted-method protection under each policy.

Local evidence: 128 Rust, 43 Node and five Python fast checks, four focused passkey integrations. An isolated Chromium 160 virtual CTAP2 probe against the server adapter verified two enrollments, required resident keys and user verification, discoverable and account-bound assertions, an allowed alternate origin, rejected replay and unlisted origin, simulated backup flags and rejection after revocation. Installed UI, real devices and password managers remain separate checks.

#### D06h — First-run setup

- [x] Explicitly provision the database, throttle key and awaiting-setup marker. Verify refusal to overwrite, missing-key recovery and optional local CA issuance and renewal. Six executable/storage checks passed locally.
- [x] Verify bootstrap-only access, optional setup code, HTTPS completion, attempt expiry and rejection of unauthorized remote claims. No HTTP claim or handoff.
- [x] Verify atomic single completion including policy, addresses and first administrator, and no reopening after restart or dependency failure. Document first-claim risks and hostname changes.

[Wizard checks](../tests/setup.rs) exercise simultaneous browser claims, missing code, CSRF and missing configuration. A local Chromium pass with disposable HTTPS trust verified password and virtual passkey setup, common-password rejection, resizing, ordinary sign-in and restart. [Remote listener](../tests/listeners.rs) remains liveness-only. Real authenticators and device trust are still physical acceptance tasks.

#### D06i — Invitations, accounts and administration

- [x] Provide `/account` directly on installed LAN HTTPS. Local Chromium verified profile editing, passkey sign-in, fresh personal verification, adding a password, password sign-in, passkey rename and global sign-out. Installed full-page navigation keeps the Whiteboard gated until persistent editing is available.

- [ ] Verify isolated security and Settings documents exclude custom styles independently of dashboard navigation. Verify expiry hides remote household content and preserves pending work without revealing it to another user.

- [x] Place [My Account](plan.md#account-identity-and-profile-pictures) beside Settings. Chromium verified anonymous icon, signed-in initials, elevation badge, role-gated Administration and built-in Settings isolation across dashboard theme changes.
- [ ] Verify touch-friendly profile, credential and device management, session revocation, administrator elevation and exit. Exercise policy transitions, role changes and permanent deletion.
- [x] Verify link replacement, expiration, revocation, username reservation, policy lockout prevention and concurrent single-use redemption using independent SQLite handles. Chromium verified passkey elevation, link and QR display, member enrollment, replay rejection, document-only access and session invalidation on disable.
- [ ] Verify administrator confirmation and scanning on a physical phone with a trusted LAN address.

#### D06j — Recovery and operational verification

- [x] Exercise `recover-admin` with an isolated HTTPS installation and Chromium virtual passkey. Verify 30-minute expiry, replacement, member refusal, single use, failed-write rollback, old credential and session invalidation and redacted event output.
- [ ] Exercise administrative reset and the complete loss-of-access procedure on the target installation with synthetic accounts.
- [ ] Document trusted HTTPS, kiosk sign-in, recovery and remaining physical-device checks for D15–D16. Verify the combined LAN/remote access matrix with synthetic data.

### D07 — Whiteboard storage

- [x] Store one board per browser profile in IndexedDB. D08 gates access on LAN panel designation.
- [x] Validate versioned sheet dimensions, stroke data, brushes and coordinates; bound size, strokes and points. Twenty format tests cover round trips and invalid input.
- [x] Verify empty storage, simultaneous writers, rollback after a simulated quota failure, full-ink reload and clear in isolated Chromium. A 249,984-point synthetic drawing used 3,874,851 bytes.

### D08 — Persistent drawing

- [x] Implement [server-side LAN panel designation](access.md#household-panels), separate from user sessions, with a hashed device token, administrator listing and revocation. [SQLite checks](../tests/panels.rs) cover restart and independent profiles. [HTTP checks](../tests/panel_http.rs) verify navigation and direct access before and after revocation.

- [x] Verify LAN expiry returns to anonymous access without discarding pending strokes or replaying unsafe requests. In isolated Chromium, restart the service with an expired synthetic session while a quota error blocks saving; verify guest identity and retry the pending drawing.
- [x] Verify same-window account and Settings navigation saves pending drawings before leaving, restores them on return and stays on the board after a failed save. Do not depend on new tabs or unload delivery.
- [x] Load saved state, request persistent storage and show failures with manual retry. Restrict drawing to one editor via Web Locks.
- [x] Prevent older in-flight saves from overwriting newer work. Isolated Chromium verified one editor, read-only second tab, handoff, reload and quota failure blocking navigation until retry.
- [x] Save immediately on completed strokes, undo, redo and clear. Checkpoint active strokes every five seconds. Coalesce while saving and respect retry backoff. Tested with controlled timers and an isolated editor fixture.
- [x] Activate only for server-designated LAN panel profiles. Verify enrollment, revocation, persistence across sign-out and storage availability on the installed dashboard.
- [x] Restore ordered strokes for undo across reloads. Keep redo session-only. Persist clear so reload cannot restore an older drawing.
- [x] Browser-test reopen/reload, service restart, failed save and retry.
- [x] Preserve current unsaved work and report failures honestly.

Local verification used the installed HTTPS executable and its embedded assets, a disposable Chromium profile and a virtual passkey. It covered absent storage before designation, anonymous drawing, navigation, clear after rotation, undo across documents, second-tab handoff and hiding an open board on revocation. Browser storage retention across a physical kiosk reboot remains a deployment check.

### D09 — Calendar normalization

- [x] Convert provider data into validated domain events.
- [x] Cover timezone/all-day handling, recurrence, exceptions, moved instances, cancellations and multi-day spans. Preserve the series schedule and occurrence-specific changes for display.
- [x] Bound expansion and apply explicit malformed/unsupported-data behavior.
- [x] Use synthetic fixtures with independently specified expected occurrences.
- [x] Verify display-window edges, day rollover and DST deterministically.

`cargo test --locked --offline --lib adapters::ical` exercises eight synthetic cases, including a six-week query over a decades-old series. D10 supplies provider resources; D13 connects incomplete reads to Today. No live account is needed for D09.

### D10 — Private CalDAV adapter

- [x] Build read-only PROPFIND and bounded calendar-query REPORT bodies. Decode namespace-aware multistatus documents, ignore failed optional properties and distinguish empty, partial and invalid results. Nine synthetic XML tests passed with `cargo test --offline --locked --lib adapters::caldav`. No network or credentials used.

- [x] Discover principal/calendar home and calendars; read a selected calendar without writes.
- [x] Supply app-specific credentials through [connection orchestration](../src/application/provider.rs), including reuse of a stored account without redisplaying credentials.
- [x] Bound requests/responses and validate authenticated redirect/discovery destinations.
- [x] Test authentication failures, discovery, event changes/deletions, malformed responses and outages with a local fake server.
- [x] Apply the approved resilience policy and cancellation behavior. Keep requests inside the shared `Connection::run` future with no detached attempts.
- [x] Document [opt-in live verification](development.md#optional-icloud-verification) without private artifacts.

Eleven focused unit checks and four HTTPS loopback tests passed with `cargo test --locked --offline --lib adapters::caldav` and `cargo test --locked --offline --test caldav`. The fixture resolves all destinations to its own ephemeral socket, disables proxies and trusts only its synthetic certificate. Live provider behavior is unverified.

### D11 — Configuration and secret integration

- [x] Persist selected calendar and connection metadata with explicit configured/unconfigured states.
- [x] Store integration credentials through the OpenBao adapter and opaque secret references.
- [x] Use scoped runtime identity and document initialization/unseal/backup responsibilities.
- [x] Provide [existing-manager and dedicated-instance onboarding](openbao.md) for separate app/manager containers.
- [x] Handle unavailable manager and partial cross-store failures without falsely reporting success.
- [x] Keep secrets out of public views/diagnostics; preserve working configuration on replacement failure.
- [x] Verify restart behavior and document reset, disconnect and external revocation semantics.

Five token parsing checks and five [file](../tests/openbao.rs) and [connection](../tests/calendar_connection.rs) integrations passed, including a loopback HTTPS KV v2 fixture, replacement failure, stale revision refusal and cleanup after reopen. No live OpenBao deployment was used. UI and supervised cleanup are integrated separately.

### D12 — Connection settings UI

- [x] Accept Apple Account email and app-specific password without redisplaying saved secrets.
- [x] Provide test/discovery/selection/save/replace/disconnect/status actions.
- [x] Preserve working configuration after failed candidate validation.
- [x] Distinguish successful connection testing from completed event synchronization.
- [x] Browser-test success and actionable failures against the fake provider.

Isolated Chromium with a virtual passkey and the [loopback fixture](development.md#calendar-connection-fixture) verified rejected credentials, cleared fields, discovery, selection, save, failed replacement retaining the original selection, disconnect and exit. No live provider used.

### D13 — Live Today composition

- [x] Wire configuration, secret access, CalDAV, normalization, cache and Today rendering.
- [x] Refresh on the server every five minutes independently of browser count, with bounded retries and cancellation. Verify concurrent manual and scheduled requests share work and neither manual refresh nor navigation resets the schedule.
- [x] Verify last successful sync time without shifting controls at all target widths. A failed refresh must not advance that time.

The installed fixture retained its synthetic event and sync time across an unavailable manager token and browser reload. Restoring access allowed refresh again. During manual refresh the 48×48 control remained in position at 320×640, 390×844, 1080×1920, 1920×1080 and 640×320. The short landscape layout reserves space for the status rather than wrapping the button or covering the date.
- [x] Verify bounded visible-range queries and background prefetch of neighboring periods without loading the full calendar history.
- [x] Preserve cached events over restart/upstream failure and expose accurate freshness/error state.
- [x] Handle expired credentials, changed/deleted events and calendar switching/disconnection.
- [x] Update date projections independently of upstream changes.
- [x] Verify full fake-provider flow.
- [ ] Opt-in real iCloud synchronization.

[Worker checks](../src/application/feed/tests.rs) cover the independent clock, shared queued/active refresh and neighboring weeks over DST. [SQLite checks](../tests/calendar_cache.rs) cover restart, partial and failed attempts, deletion, replacement and disconnect. Chromium with the loopback HTTPS fixture displayed an all-day event, refreshed manually and retained it on resize from portrait to landscape. No live account used.

### D14 — Exploratory testing skill

- [x] Author `.pi/skills/explore/SKILL.md` and `.pi/prompts/explore.md` for focus/duration requests.
- [x] Require adaptive observation-driven play, honest elapsed-time reporting and safe evidence.
- [x] Report findings without automatically editing code or writing regression tests.
- [x] Protect production credentials and household state.
- [x] Select/document actual CLI and fixture-app commands.
- [x] Discover the skill and perform a documented fixture-backed dry-run. Playwright CLI 0.1.27 opened the ephemeral loopback fixture, found Whiteboard from Today, followed its link, resized to 390×844, captured a legible portrait screenshot and closed the named session. The 25-second runtime probe was not a QA assignment.
- [ ] Confirm `/explore` prompt expansion after reload in an interactive Pi session.

### D15 — Deployment and kiosk runbook

- [x] Verify the [LAN bootstrap](../deploy/bootstrap/lan.toml) with the same executable standalone and in a non-root container with a read-only root, mounted configuration and certificate directory renewal.
- [ ] Verify isolation from unintended peers and host interfaces on the target network.

A disposable loopback rehearsal used the same debug binary on the host and in the [runtime image](../deploy/Containerfile) with rootless Podman 4.9.3, UID 65532, `keep-id`, dropped capabilities and no new privileges. Python 3.13 strict HTTPS exposed a missing authority key identifier; after correction, liveness and setup redirects passed before and after container replacement, WAL creation and certificate hot reload passed. Seven installation integrations passed. The [Quadlet](../deploy/ourpanel.container) generated a user service in dry-run mode only. No deployment, registry push or system trust change.
- [x] Document portable executable/OCI requirements and the reference Podman/Quadlet deployment. Put host-specific permissions, persistence, LAN/TLS and startup instructions in the hardware/hosting guide or linked recipes.
- [x] Maintain PR-friendly compatibility-report guidance for display clients and Proxmox/NAS/other container hosting. Label untested paths honestly; no requirement to certify all listed platforms for Christmas.
- [ ] Resolve A10 and verify approved image/update/health/rollback flow. Split publication/deployment work into focused PRs as needed.
- [x] Document the executable/data layout, bounded shutdown, readiness and migration rollback window needed for [future administrator-initiated updates](plan.md#administrator-initiated-updates-post-christmas). Self-update is not required for Christmas.
- [ ] Deploy local persistent telemetry with explicit retention/resources and protected endpoints.
- [ ] Configure automatic Chromium startup and ordinary Wi-Fi/server restart recovery.
- [ ] Configure portrait display/touch mapping; document safe shutdown and power-on. Check landscape mapping too when targeting both orientations.
- [ ] Verify the [storage deployment checklist](storage.md#filesystem-and-container-checklist) as the runtime UID: writable persistent database and backup directories, WAL sidecars, rotation, capacity, mount availability and retention after container replacement. Rehearse restore and operational rollback.
- [ ] Verify the initial deployment remains LAN-only and keeps infrastructure interfaces private.

### D16 — Release acceptance

- [x] Verify all three scheduled themes on the release build using simulated dates. Confirm the birthday override and return to the monthly theme without publishing private details.

The optimized loopback preview in Chromium with a synthetic clock loaded Christmas by day, Birthday on a synthetic date, Christmas again at night and New Year’s in January. Resizing without reload at 1080×1920, 1920×1080, 320×640 and 640×320 produced no horizontal document overflow. This is not physical acceptance.

- [ ] Record landscape readiness separately. Before claiming full support, verify the complete household flow on physical hardware in both orientations, including touch mapping, rotation during use, readability, setup, settings and drawing. Track unfinished work without blocking portrait acceptance.

- [ ] Run formatting/linting, fast unit, adapter and browser suites; record coverage and runtime.
- [ ] Run time-boxed exploration and resolve blocking findings; record limitations.
- [ ] Verify physical portrait touch, readability, drawing and navigation on representative dashboard hardware; record versions, limitations and safe evidence. Publish a community report in [hardware.md](hardware.md) only with explicit authorization to share the installation details.
- [ ] Exercise reload, client/server restart, network failure and iCloud outage without losing saved state or misreporting status.
- [ ] Verify private calendar synchronization and protected credential replacement.
- [ ] Measure representative performance/thermals and check for excessive polling/uploads/listeners.
- [x] Provide a short [household operating guide](household.md).
- [ ] Rehearse backup/restore and authorized credential reset on the installation.
- [ ] Resolve A13 before public distribution.
- [ ] Obtain release acceptance for the actual Today/whiteboard experience.
- [ ] Record release revision/deployment evidence; repository publication actions require explicit authorization.

### D16a — Profile pictures

- [x] Add optional photo selection, replacement and removal in My Account. Verify initials fallback, including when a picture fails to load.
- [ ] Use synthetic portrait and landscape images to check orientation, circular selection, drag, pinch, keyboard controls and zoom limits. Keep live light and dark previews visible at header size during adjustments, including on narrow screens.
- [ ] Compare the preview with the saved header avatar for framing, downsampling, transparency and badge overlap. Confirm no original photo or filename is uploaded, no upload occurs before Save, and Cancel or failed Save preserves the current picture.
- [ ] Enforce account ownership, HTTPS and CSRF protections. Reject invalid or oversized payloads before costly processing. Verify normalized 128 × 128 PNG storage, cleared corners, smooth edges, metadata removal and persistence across restart.
- [ ] Check replacement, removal and sign-out on a shared display. Ensure no previous user's image appears. Repeat affected D16 checks if included; otherwise keep photo support disabled.

Synthetic Chromium with a virtual passkey covered portrait and landscape selections, cancel without upload, arrow positioning, pinch, failure and retry, header display, initials fallback on a failed read, removal and sign-out. PNG checks cover cleared corners, hidden colors, metadata stripping, partial alpha and wrong dimensions. Physical touch and camera orientation remain installation checks.

### D17 — Weather and idle animation (Christmas stretch)

The weather indicator and detail panel are independent of the deferred animation work. A loopback HTTPS substitute supplied light snow. Chromium checked six sizes from 320×640 through 1920×1080, including 640×320, without horizontal page overflow. Touch opened details, Escape restored focus and the Week position was unchanged. Injected stale and unavailable responses were distinguished. With an IndexedDB quota failure, a pending stroke survived opening and dismissing the weather panel and saved on retry. [Unit checks](../src/adapters/weather/tests.rs) cover units, unknown codes, expiry, failed refresh and query precision. No real location or live provider was used.

- [x] Keep unfinished behavior behind a release toggle, including background work. Confirm the dashboard remains usable without a weather source.
- [ ] Fit current conditions beside the existing clock without shrinking the calendar or crowding controls. Verify portrait and narrow layouts, touch and keyboard access, and an accessible compact label.
- [x] Open weather details only from the indicator. Show freshness and unavailable states honestly. Dismiss without losing focus, calendar position or unsaved ink.
**Deferred — idle animations**

- [ ] Demonstrate distinct CSS effects for changing weather, such as drifting snow and rain along the edges, without reloading the dashboard or running theme scripts. Verify at least one seasonal package; distinguish synthetic demonstrations from live observations.
- [ ] With controlled time, verify the proposed 3–4 minute delay, no interruption of active work, immediate cancellation without swallowing the first input, reduced motion and no animation while hidden. Reserve later idle time for photos; photo display is not required here.
- [ ] Check readability, frame responsiveness and thermal impact on the dashboard. If included, repeat affected D16 checks on the release build; otherwise leave the feature disabled and record remaining work.

### Additional deliverable — Tasks & Chores (in review)

- [x] [Shared list](plan.md#tasks-and-chores), optional assignment, date grouping, repeat schedules, edit/delete, completion and undo.
- [x] [Schedule checks](../src/tasks/tests.rs) and [SQLite checks](../tests/tasks.rs): missed dates, early completion, leap day, restart, stale edits, competing completion and protected undo.
- [x] Isolated Chromium exercised create, reload, filters, completion, undo, draft resize, rename and delete. A signed-out ordinary browser could read but received 403 on direct POST with valid CSRF; a designated signed-out panel could write. No horizontal overflow at 320×640, 390×844, 640×320, 1080×1920 and 1920×1080.
- [ ] Check on the physical installation. This additional page does not block the original two-page release.

### Developer preview — disposable household

- [x] [One-command signed-in demo](development.md#signed-in-household-demo): headed Chromium reached Ready and stopped on interrupt; headless check exercised setup, panel designation, synthetic calendar selection, task creation, drawing surface access and weekly event rendering. No production bypass or system trust change.

### Dashboard review — installed navigation

- [x] Chromium: time, zone and date stay grouped with separate weather across ten sizes. Weather dismissal returns focus. Main pages remain centered with Admin at the end of the bottom bar or rail at nine sizes from 320×640 to 1920×1080.
- [x] Chromium: installed page turns reveal the background and wordmark in portrait and landscape; reduced motion skips the effect. The headless household demo reached Ready.

## Milestones

1. **Visible demonstration:** shell, fixture-backed Today and local drawing.
2. **Persistent whiteboard:** protected access and reliable save/restore.
3. **Family calendar:** private connection settings, live refresh and cached display.
4. **Release-ready:** all three scheduled themes, deployment, resilience/telemetry, exploration, physical acceptance and recovery checks.

Investigate private calendar connectivity early after its decision gate is resolved. Preserve the release's actual calendar, persistence and security requirements when managing schedule; any scope reduction requires explicit approval.

## Implementation evidence

### D01 — foundation verification

Review branch: `feature/runnable-foundation`; [PR #2](https://github.com/wekempf/OurPanel/pull/2). Foundation commit: `b2a6283c61f43e1e2e6d14f02300914997a6303d`.

The [main workflow](https://github.com/wekempf/OurPanel/actions/runs/49651264023) passed build, lint, tests and coverage. The separate commit-policy failure is tracked in D01f.

- Rust 1.97.1; `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo build --locked` and `cargo test --locked --all-targets` pass locally.
- 17 tests pass: 4 pure unit tests, 5 in-memory HTTP tests, 4 loopback lifecycle tests and 4 executable-boundary tests (Linux).
- HTTP checks cover HTML/liveness responses, HEAD, 404 and method rejection. Lifecycle checks cover actual HTTP, graceful in-flight completion, forced drain deadline, structured signal failure, invalid/non-Unicode startup configuration, occupied port and real SIGINT/SIGTERM process exits.
- `cargo llvm-cov` 0.9.4 produces `target/coverage/lcov.info`: 83.21% line coverage without a percentage gate. Coverage includes application/executable code and excludes integration-test source files.
- Warm offline unit-command wall time: median 0.1068 seconds across five runs; pure harness under 0.01 seconds. See [development.md](development.md) for commands and limitations.
- Workflow syntax passes actionlint 1.7.7. No deployment credentials or homelab access are configured.
- Local Markdown links and whitespace checks pass. Gitleaks 8.24.3 finds no secrets in the tracked/new publishable file set; ignored installation notes and build outputs are excluded.
- Commit-hook enforcement is implemented separately in D01f below; D01 itself does not install hooks.
- Local implementation review found no blocking architectural issues in D01. Corrected loss of actionable I/O failure categories in startup/server diagnostics without printing raw error chains or configured addresses; strengthened the occupied-port executable test and documented the diagnostic rule in `AGENTS.md`.
- Post-review verification: formatting, offline locked Clippy (`--all-targets`, warnings denied), build and all 17 tests pass. Coverage and runtime figures above are the original baseline, not remeasured after the diagnostic changes.

### D01a — typed operation scopes

[PR #7](https://github.com/wekempf/OurPanel/pull/7) landed the reviewed [PR #3](https://github.com/wekempf/OurPanel/pull/3) changes on `main` with the current workflow pins.

- `cargo build --locked --offline` passes. All 31 Rust tests passed five consecutive offline runs with randomized incidental data. `mise exec -- python3 -m unittest discover -s scripts/tests` passed all 19 contributor-tool tests. The [coverage commands](development.md#coverage) report 89.26% line coverage overall and 98.97% in `telemetry.rs`.
- In-memory SDK checks cover startup start/end timestamps, elapsed seconds, bounded histogram attributes, failure redaction, cancellation and context across suspension. Router tests cover successful and unknown paths without capturing request input. Executable tests exercise the no-op path.

### D01b — OTLP export and lifecycle

`feature/otel-export` implements [opt-in export](development.md#otlp-export). No deployed collector, TLS endpoint or hosted runner was used for local verification.

- `cargo build --locked --offline` and `mise exec -- python3 scripts/guardrails.py check` passed: formatting, Clippy with warnings denied and 40 Rust tests. `mise exec -- python3 -m unittest discover -s scripts/tests` passed 23 Python tests. Line coverage: 92.57% overall and 97.69% in `telemetry/export.rs`.
- HTTP tests verify route-based span names, readable methods and statuses, and suppression of unknown paths, custom method text, queries, headers and bodies. The loopback OTLP test confirms `GET /health` exports without the query.
- `cargo test --locked --offline --test otlp` passed nine executable integration tests. A loopback receiver decoded protobuf signals, checked correlated startup timestamps, resource identity, headers, signal routing, bounded labels and redaction, and verified retry limits. Tests also covered disabled and invalid configuration, failed startup, graceful termination and a stalled collector.

### D01c — local stack

`feature/otel-export` includes the [local development stack](development.md#local-development-stack) with D01b. Verified on Linux with rootless Podman 4.9.3, netavark, mise 2026.10.25 and podman-compose 1.6.0.

- `mise install`, `mise run check`, `mise run coverage` and `mise exec -- actionlint .github/workflows/check.yml` passed. The native `mise run run` task returned `ok` from `/health` without the stack.
- `mise run dev` built the pinned OCI image. Inspected the build inputs, runtime UID/GID 65532, read-only app filesystem, internal network, memory limits and loopback bindings. The Aspire resources API reported logs, traces and metrics for `ourpanel`; logs and spans showed startup and HTTP operations.
- Verified `mise run dev:logs`, `mise run dev:down` and `mise run dev:reset` on the synthetic stack. The application has no persistent data yet. Tool tests check checkout scoping, volume removal only on reset and diagnostics for missing signals. Recheck actual data retention when persistent storage lands.

### D01d — release profile verification

`feature/runtime-release-decisions` implements [release profiles](development.md#release-toggles). `mise run check` passed formatting, Clippy and 54 Rust tests. `cargo build --locked --offline` and all 26 Python tests passed. Pure tests cover parent precedence. Executable tests verify startup diagnostics and restart-only changes. There are no shell actions or jobs yet; GET, HEAD and POST to the disabled route all return 404.

Native checks from a different working directory verified `/` returns 200 with no profile or the upcoming profile, and 404 with an empty file or the safe profile. `/health` returned 200 throughout. A directory in place of the file failed startup.

`mise run dev` verified all three signals. Podman confirmed the read-only `/usr/local/bin/toggles.toml` mount. Aspire reported the TOML source, `application_shell = true`, one enabled and zero disabled toggles. `mise run dev:down` removed the test stack. `mise run coverage` produced LCOV on retry after creating the missing output directory; line coverage was 89.47% overall and 100% in `application/release.rs`.

### D01e — outbound verification

`feature/outbound-resilience` adds the shared adapter, not a live provider or a background job. Tower Resilience 0.14.0 retry and circuit-breaker crates add five packages to the locked dependency graph. The HTTP client disables transparent retries and redirects.

`mise run check` passed formatting, Clippy and 77 Rust tests. Paused-clock tests cover classification, deadlines, backoff, cancellation, queueing, safe replay and operation accounting. Zero-duration recovery tests exercise half-open probes without sleeping on the breaker's system clock. In-memory telemetry verifies attempt parentage and correlated breaker transitions. [Loopback tests](../tests/outbound.rs) cover connection refusal, HTTP 503 recovery, HTTP 429 with `Retry-After` and an unresponsive server. All 26 Python tests and the offline locked build passed. `mise run coverage` reported 90.12% line coverage overall, 97.48% in `adapters/outbound.rs` and 85.54% in `adapters/outbound/failure.rs`.

### D02a — reporting verification

`mise run check`, the offline locked build, standard Cargo tests and actionlint passed. Four alternating warm checks measured a median 5.62 s before and 5.87 s with Nextest and doctests. `mise run coverage`, `mise run report:python` and `mise run report:web` generated HTML and LCOV. Rust covered 818/909 lines, Python 233/337 and JS/TS 80/179. The new baseline includes `build.rs` and unimported browser modules and excludes Rust test modules.

The [summary generator](../scripts/review.py) counted 80 Rust, 32 Python and eight Node cases. Codecov CLI 11.3.2's `test-results-parser` 0.6.1 read all 120 individual outcomes with the same summed durations. Separate synthetic probes preserved one failure and one skip per runner. Local tests cover missing reports, comment injection, stale heads and bot-only comment updates.

[PR #14](https://github.com/wekempf/OurPanel/pull/14) produced [hosted summaries and successful Codecov uploads](https://github.com/wekempf/OurPanel/actions/runs/49883438470/attempts/2). Replaying the [rebased push](https://github.com/wekempf/OurPanel/actions/runs/49886782201) in a fresh clone without the discarded tip validated the reporting commit against the main merge base. `mise run report:python` passed 36 tests including the forced-push regressions (243/347 lines). [PR #15](https://github.com/wekempf/OurPanel/pull/15#issuecomment-7785276089) confirmed Codecov base and patch comparisons. The [test comment publisher](https://github.com/wekempf/OurPanel/actions/runs/49900971242) received decoded JSON instead of bytes. Local replay of the same artifact rendered 132 tests from either representation. Verify hosted comment creation and updates after the fix reaches `main`, plus Test Analytics and fork isolation, before closing D02a.

### D03 — harness verification

The [D02a main run](https://github.com/wekempf/OurPanel/actions/runs/49888432237) passed all jobs, including four Codecov uploads. The [PR #15 run](https://github.com/wekempf/OurPanel/actions/runs/49900389288) reported five passing scenarios in the combined JUnit report and 26 passing steps in Cucumber HTML.

`mise run check` passed fast checks including 43 Rust unit tests. `mise run acceptance:generate` type-checked and generated the [navigation feature](../acceptance/features/navigation.feature). Playwright list-only discovery found four navigation examples and one same-session resize scenario. The fixture compiled offline. The hosted run above verified successful reports; failure-only diagnostics remain to be verified.

### D06e — session verification

`mise run check` passed formatting, Clippy and 156 fast tests. All 13 [session tests](../tests/sessions.rs) and three [loopback HTTP tests](../tests/session_http.rs) passed in targeted runs. These include version 2 upgrade, failed rotation, restart, device revocation, role changes, expiry, anonymous capacity, trusted proxy enforcement and direct requests. A separate Chromium probe against a synthetic endpoint verified native form, HTMX and scripted proofs, refresh without replay and clearing document proof on page hide. The synthetic dashboard does not mount session routes. Full document integration and pending-work behavior remain gated on D06i/D08.

### D06d — account verification

`mise run check` passed formatting, Clippy and 143 fast tests including 14 [identity tests](../src/identity/tests.rs). `mise exec -- cargo test --offline --locked --test accounts` passed all ten [SQLite account tests](../tests/accounts.rs). Independent writers raced first-administrator creation and concurrent demotion/deletion. The tests also cover migration from version 1, username reuse, malformed identities and preservation of a synthetic shared record. No account routes are enabled. Session and credential invalidation, enrollment links and administration UI remain follow-up work in D06e–D06j.

### D06c — listener verification

`mise run check` passed formatting, Clippy and 129 fast tests, including parsing both [bootstrap examples](bootstrap.md) and rejecting ambiguous origins and proxy metadata. All nine [listener integration tests](../tests/listeners.rs) passed with ephemeral loopback sockets and synthetic certificates. These cover redacted startup failures, LAN/remote isolation, proxy enforcement, certificate validation, failed and successful renewal, expiry and recovery, idle handshake cutoff and dual-listener shutdown. Both affected OTLP request tests also passed. The remote listener remains liveness-only. Actual container network isolation, deployed trust roots and mounted certificate renewal remain D15 checks.

### D06b — SQLite verification

`mise run check` passed formatting, Clippy and 113 fast tests. All 20 [file-backed SQLite tests](../tests/sqlite.rs) passed with `mise exec -- cargo test --locked --offline --test sqlite`. They cover bounded readers and writer, concurrent claims, cancellation and shutdown, migration history and rollback, backup verification and rotation, and restoration without overwriting existing state. An unusable backup directory prevented upgrade and left the previous schema usable. The adapter is not yet wired into normal server startup. Verify [persistent mounts and permissions](storage.md#filesystem-and-container-checklist) under the deployed service identity in D15.

### D06a — secure fixture verification

With a disposable mkcert CA, [interactive development](development.md#secure-development) served the synthetic dashboard and expected forwarding mode at all three URLs. Temporary leaf files were gone while serving and Ctrl+C closed the listeners. The four [secure browser scenarios](acceptance.md#secure-browser-fixture) passed locally with Chromium. An induced NSS initialization failure left no temporary browser home or certificate files. The failure trace contained no private keys or trust databases. No host trust installation was needed. [Hosted acceptance](https://github.com/wekempf/OurPanel/actions/runs/50851024826/job/156947786385) passed on the rebased PR. Production TLS, authorization and application verification of passkeys belong to later D06 slices.

### D05c — seasonal verification

An isolated executable discovered all three optional packages without warnings. With a synthetic schedule and reduced motion, Chromium advanced through New Year’s midnight, then simulated waking on a birthday, the next day and February 1. The active background followed Christmas → New Year’s → Birthday → New Year’s → embedded default. Each package loaded in both day and night on Today and Whiteboard. A stroke remained undoable after schedule changes, navigation and manual selection. Physical display checks remain part of D16.

### D05b — theme verification

Local unit checks cover schedule naming, cache age and preference precedence. Targeted temporary-directory HTTP checks verified duplicate IDs, conflicting schedules, late installation, linked packages and asset confinement. A Chromium scenario verified that the scheduled fixture stylesheet takes effect at midnight and retains a Whiteboard stroke across Settings. Synthetic Chromium checks covered a narrow phone, manual night selection and reload. With an isolated executable and theme directory, changing the pinned zone and simulating visibility after midnight updated the active stylesheet. A malformed manifest produced a warning, removal fell back to the embedded style, recovery bypassed custom CSS and a missing-ID request discovered the reinstalled package while the ordinary Settings cache was still fresh. Production artwork and physical acceptance remain separate.

### D05 — drawing verification

Local unit tests cover coordinate conversion, history, cancellation, capacity and clear. A fresh canvas fills the available space with tools below in portrait and alongside in landscape. Chromium checks confirmed the first stroke locks the sheet proportions through rotation, expansion, restore and undo to empty. Confirmed clear refits the paper to the available space. Expanded mode retains history controls and clear while hiding the brush palette. Targeted Chromium scenarios verified a stroke survives a trip to Today and browser Back, and that undo restores a mark erased after resizing to 640×320. The calendar Back and responsive navigation scenarios also passed. Separate synthetic Chromium checks exercised touch cancellation, tool selection and flipping, drawing after rotation, undo/redo, expand/restore, clear confirmation and reset, day/night modes and loss on reload. Drawing issued no network requests. Initial checks used cached Chromium. The [PR #18 acceptance run](https://github.com/wekempf/OurPanel/actions/runs/50173100781) exposed a missing single-tap erasure in Chromium Headless Shell 1259. Reproduced locally with that build; explicitly painting one-point strokes as disks restored tap behavior. All 13 acceptance scenarios then passed locally on 1259. Physical touch and stylus performance remain unverified (D16).

### D04 — calendar verification

The [compound assertion](development.md#compound-assertions) follow-up separates calendar status, cache policy, ordering, all-day dates and daylight-saving conversion. Local verification passed `mise run check:integration` (110 Rust tests including 60 unit tests, 19 frontend tests and five Python policy tests), full Python discovery (48 including policy tests) and ten publisher tests. Browser and coverage reruns are deferred to CI.

The [initial PR #17 run](https://github.com/wekempf/OurPanel/actions/runs/50070201005) reported 151 passing tests, including eight browser scenarios. Follow-up `mise run check` passed formatting, Clippy and 54 Rust, 15 frontend and five Python unit tests. Generation and discovery found nine scenarios, including four [calendar scenarios](../acceptance/features/calendar.feature). Targeted Chromium runs passed lesson details and pinning a zone across a month boundary. Separate checks verified repeat markers in all three views, the weekly lesson schedule, the soccer field exception and an unmarked single trip. Full reruns and updated coverage are deferred to CI.

Targeted Chromium checks against the isolated fixture exercised the three views at 1080×1920, 1920×1080, 320×640 and 640×320. Five- and six-week month grids fit without scrolling at 1080×1920, 900×1250, 800×1100, 768×1024, 720×960, 640×900, 390×844 and 320×640. At 768×1024, tapping a truncated lesson title showed the complete title. Manual review confirmed that compact landscape fits the month by marking dates with events instead of displaying inline titles. Tap a date to see the events in Day view. The refresh target remained 48×48 CSS pixels in place while the timestamp was visible. Checks also covered event details, overflow into Day, date navigation, expansion and restoration, returning from Whiteboard, a month rollover with a controlled clock, and a simulated device zone change while pinned. Physical touch verification remains part of D16.

On short landscape screens, Day and Week place controls beside the timeline. Targeted Chromium checks opened timed events at 640×320 and 844×390 without scrolling the header or navigation away. The short-screen Day regression scenario failed before the layout change and passed afterward. A Tokyo Saturday occurrence retained its Friday series label with Central Time identified; the Chicago response omitted the redundant qualifier.

Targeted Chromium checks verified calendar position on direct return and browser Back from Whiteboard. The Back regression scenario failed before restoration and passed afterward. The full 45-minute lesson time was readable in Day at 1080×1920 and Week at 1920×1080. At 320×640 a controlled minute advance updated the filtered zone previews without moving the focused row. Forced-colors emulation at 390×844 distinguished the active view and destination after focus moved; physical high-contrast checks remain outstanding.

### D02 — shell verification

`feature/application-shell` implements [the touch shell](plan.md#application-shell-and-themes) under `application_shell`. Both page routes and the embedded assets are absent when disabled. No drawing, provider, settings or persistence routes are introduced. D05 attaches the drawing component to the page lifetime.

- `mise run web:install`, `mise run check` and `mise exec -- cargo build --locked --offline` passed. The suite includes 80 Rust tests and four Node display tests. `mise exec -- python3 -m unittest discover -s scripts/tests` passed 26 tests. `mise run coverage` reported 90.44% line coverage overall and 100% in `adapters/http.rs`.
- Temporary Playwright checks in Chromium exercised the embedded build and Vite preview at 640 × 960, including retained header, link state, focus, both photographic transitions, history, persisted mode, reduced motion, failed navigation and no-JavaScript navigation. Checked narrow layout at 320 px. A delayed response verified loading state, removal of old page listeners and new listener activation with storage and View Transitions unavailable. The reusable browser harness remains D03; physical performance is not verified.
- A rootless Podman build and read-only loopback container smoke check verified `/whiteboard`, `/assets/app.js` and `/health` without a runtime Node installation.

### D01f — commit policy verification

The [PR #8 run](https://github.com/wekempf/OurPanel/actions/runs/49373142028) and [main run](https://github.com/wekempf/OurPanel/actions/runs/49651264023) failed message validation after hook tests passed. Cocogitto 7.0.0 aborted without a configured Git identity. With a temporary validator identity, local replay in an identity-free environment accepted the PR title, both PR commits, the squash commit and manual dispatch, and rejected an unknown type.

- `mise.toml` pins Lefthook 2.3.2 and cocogitto 7.0.0. Explicit `mise exec -- lefthook install` installed `pre-commit` and `commit-msg` in the current clone.
- `scripts/guardrails.py` is shared by hooks and CI. Pre-commit rejects index/working-tree discrepancies and non-ignored untracked files, then runs pure policy tests, formatting, offline locked Clippy and all Rust tests sequentially. No automatic formatting, staging or stashing occurs.
- Message policy requires lowercase standard type and scope, a nonempty description, and at most 72 summary characters. Merge/revert messages have no exemption; imperative wording remains a review rule. CI validates new commit ranges and PR titles, without shell interpolation of event text.
- `mise exec -- python3 -m unittest discover -s scripts/tests -v`: 25 tests pass, including identity-free validation, validator crash diagnostics, real Lefthook installation and successful/rejected Git commits in isolated temporary repositories, unchanged index/worktree on rejection, Cargo failure propagation, cocogitto type rejection, CI bypass detection and synthetic GitHub event handling. Cargo is stubbed only in hook orchestration tests; no project history is modified.
- `mise exec -- python3 scripts/guardrails.py check` and `cargo build --locked --offline` pass against the real application: 17 Rust tests. Three warm shared-check runs took 1.13, 1.06 and 1.15 seconds (median 1.13 seconds), excluding hook dispatch/index inspection. Tooling tests took about 5.4 seconds.
- `lefthook validate` and actionlint 1.7.7 pass. GitHub's API confirms `main` requires PRs, linear history, resolved conversations, an up-to-date branch and the [required GitHub Actions checks](development.md#hosted-repository-protection-and-dependency-updates), including for administrators. All three checks passed for [PR #9](https://github.com/wekempf/OurPanel/pull/9) and the [subsequent main push](https://github.com/wekempf/OurPanel/actions/runs/49655174138).
- `README.md` documents manually installed prerequisites, mise-managed tools, optional verification tools and per-clone hook installation. Contribution guidance and `AGENTS.md` require hook use for human/AI contributors; passing CI is not proof that local hooks ran. Only GitHub Dependabot-generated commits are exempt from local hook execution, never from CI/message checks or maintainer review.
- Root `CONTRIBUTING.md`, `SECURITY.md` and `CODE_OF_CONDUCT.md` provide contributor requirements, honest pre-release security status and community expectations. GitHub private vulnerability reporting is verified enabled; dedicated security/conduct email addresses remain TBD.
- Dependabot alerts were already enabled; security-update PRs are now enabled and verified through GitHub's API. `.github/dependabot.yml` configures weekly Cargo/GitHub Actions updates and scoped messages. Version updates await publication of the configuration on `main`. Mise/toolchain/coverage-tool pins and license review remain separate concerns.
- GitHub issue forms cover bugs, feature requests and hardware/hosting reports with synthetic/redacted evidence guidance. Issue configuration links private security reporting; the PR template records verification and mandatory hook use with the narrow Dependabot exception. Forms become available through GitHub after publication on the default branch.
