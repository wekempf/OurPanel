# OurPanel Christmas release tracker

Deliver the in-home Today/calendar page and shared persistent whiteboard described in [plan.md](plan.md). Follow [development guidelines](../AGENTS.md) for implementation and review.

**Status:** application implementation has not started. Exploratory-testing instructions exist; browser tooling and runtime validation remain incomplete.

## Release scope

- Portrait-optimized, touch-friendly Today and Whiteboard pages for in-home dashboards. Landscape/portrait adaptation is a subsequent layout milestone, not a permanent portrait-only restriction. See [hardware.md](hardware.md) for community compatibility-report guidance; personal validation targets stay in private local notes.
- One private, read-only family iCloud calendar with cached data and honest sync status.
- Persistent shared drawing, including failure feedback and protection against lost/stale saves.
- First-run setup, protected calendar settings, passkey-capable administration and authorized reset.
- Local deployment, startup/restart behavior, observability, resilience and verification.

Mobile access, additional organizer features and extension infrastructure follow in subsequent releases. Cached data still requires the application server and local network.

## Tracking

- `[ ]` means incomplete; `[x]` means accepted and complete.
- Status is `Not started`, `In progress`, `Blocked`, `In review`, or `Done`.
- Each PR updates its checklist and records verification evidence. Code existing is not sufficient evidence of completion.
- Split large deliverables using suffixes such as `D10a` and `D10b`; preserve dependencies and references.
- Dependencies determine readiness. Independent work may proceed in parallel.
- Resolve the relevant implementation decisions before choosing libraries or protocols. Obtain approval for architectural changes and scope changes.

| Done | ID | Deliverable | Depends on | Status | PR / evidence |
|---|---|---|---|---|---|
| [ ] | D01 | Runnable foundation and fast checks | A1, A12 | Not started | — |
| [ ] | D01a | Typed telemetry API and operation scopes | D01, A8 | Not started | — |
| [ ] | D01b | OTEL export and lifecycle | D01a, A8 | Not started | — |
| [ ] | D01c | Local container stack and tasks | D01b, A7, A9 | Not started | — |
| [ ] | D01d | Typed runtime release decisions | D01, A11 | Not started | — |
| [ ] | D01e | Reusable outbound resilience | D01a, A14 | Not started | — |
| [ ] | D02 | Touch-first application shell | D01, D01d | Not started | — |
| [ ] | D03 | Fixture browser-test harness | D02, A1 | Not started | — |
| [ ] | D04 | Today page with synthetic events | D02 | Not started | — |
| [ ] | D05 | Local whiteboard interaction | D02, D03, A5 | Not started | — |
| [ ] | D06 | Setup and access protection | D02, D03, A2 | Not started | — |
| [ ] | D07 | Whiteboard storage adapter | D01, A3, A5 | Not started | — |
| [ ] | D08 | Whiteboard save/restore | D05, D06, D07 | Not started | — |
| [ ] | D09 | Calendar normalization and recurrence | D04, A4 | Not started | — |
| [ ] | D10 | Private CalDAV discovery/read adapter | D09, D01e, A4 | Not started | — |
| [ ] | D11 | Protected calendar configuration storage | D06, A3 | Not started | — |
| [ ] | D12 | Calendar connection settings | D03, D10, D11 | Not started | — |
| [ ] | D13 | Refresh/cache and live Today wiring | D04, D09–D12, A3, A4 | Not started | — |
| [ ] | D14 | Exploratory testing skill | D03, A6 | In progress | Instructions and command wrapper authored; runtime validation pending |
| [ ] | D15 | Deployment and kiosk runbook | D06, A2, A7 | Not started | — |
| [ ] | D16 | Physical acceptance and release | D01a–D01e, D08, D13–D15 | Not started | — |

## Implementation decisions to resolve

These are concrete implementation questions, not competing architecture proposals. Record their resolution here before the affected work begins.

| ID | Established direction | Remaining decisions |
|---|---|---|
| A1 | Fast Rust unit tests, Playwright integration, GitHub Actions, no coverage percentage gate | Commands, coverage tool, TypeScript/browser toolchain, CI job boundaries |
| A2 | LAN-first dashboard, passkeys, multiple credentials, limited kiosk session, protected settings, reset | Session/enrollment policy, password fallback if any, WebAuthn library, RP ID/origin setup, CSRF policy, reset authorization |
| A3 | SQLite default, UI-owned application settings, OpenBao adapter, alternate-store boundary | SQLite crate, migrations, image placement, concurrency, manager authentication/policies, bootstrap and backup procedures |
| A4 | Private read-only CalDAV, normalized events, bounded queries/recurrence | Calendar/time libraries, refresh interval, horizon, cache and malformed-data policy |
| A5 | One shared persistent whiteboard with a small tool set | Canvas dimensions/encoding, exact controls, save cadence and navigation behavior |
| A6 | Adaptive Playwright CLI exploration through `/explore` | CLI/package/version, fixture launch commands and runtime verification |
| A7 | Portable executable/OCI deployment; reference Podman/Quadlet tooling; hosting recipes in hardware guide | Service permissions, LAN hostname/TLS, startup, kiosk management and reference-host details |
| A8 | Typed OpenTelemetry logs/traces/metrics | SDK/bridge versions, semantic API, resources, exporter lifecycle and limits |
| A9 | mise + Podman Compose; Aspire dev backend; local production telemetry | Compose provider/version, backend configuration, storage/resource limits, retention |
| A10 | GitHub Actions builds and OCI deployment support | Registry/publication policy, deployment trigger/authority, execution and rollback flow |
| A11 | Typed immutable release decisions, independent of ordinary settings | Service-free toggle provider/storage, defaults, editing/seeding, reload/error policy |
| A12 | Tokio, pure domain, typed `Result` errors | Task supervision, cancellation/shutdown, blocking execution and error-boundary details |
| A13 | Reproducible open-source application delivery | Project license, Rust toolchain/support policy, dependency/asset checks and artifact policy |
| A14 | Reusable retries and circuit breakers | Libraries, classifier, policy ordering, budgets, breaker accounting/scope and deterministic testing |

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

- [ ] Create one Rust package with minimal Axum server, Askama page and health endpoint.
- [ ] Document toolchain and local build/run/check commands.
- [ ] Add GitHub Actions build/check workflow without deployment credentials or homelab access for PR jobs.
- [ ] Distinguish pure unit tests from HTTP adapter tests; unit path performs no network I/O.
- [ ] Produce a coverage report and record baseline unit runtime without a numeric gate.
- [ ] Keep initial scope to executable composition, page/health behavior and quality checks.

### D01a — Typed telemetry API

- [ ] Define semantic operations/outcomes and centralize names, attributes, severity, units and bounded labels.
- [ ] Instrument startup and a representative operation; other features adopt the API as they land.
- [ ] Keep domain behavior independent of telemetry effects.
- [ ] Correctly propagate async context and distinguish success, failure and cancellation.
- [ ] Test observable telemetry semantics with isolated in-memory/no-op facilities.

### D01b — OTEL export

- [ ] Configure logs, traces and metrics explicitly, including correlation and service identity.
- [ ] Keep standard OTLP destination/auth/resource configuration outside domain code.
- [ ] Bound queues, retries and shutdown flush; unavailable sinks do not indefinitely block app operation.
- [ ] Redact private data and constrain metric cardinality.
- [ ] Verify actual signals using a controlled receiver in separate integration tests.

### D01c — Local containers and tasks

- [ ] Provide mise tasks for app, Collector and Aspire Dashboard through Podman Compose with an explicit provider.
- [ ] Build an OCI image without private configuration or secrets; define runtime data/identity permissions.
- [ ] Pin compatible versions and surface readiness failures clearly.
- [ ] Use synthetic development data and local-only bindings by default.
- [ ] Verify all three telemetry signals in the development backend.
- [ ] Preserve persistent data during normal teardown; provide a separate explicit reset action.
- [ ] Document ports/resources; keep bare app and unit tests independent of the stack.

### D01d — Runtime release decisions

- [ ] Resolve A11 before selecting provider/configuration implementation.
- [ ] Use distinct feature-specific types, explicit defaults and valid parent/subfeature combinations.
- [ ] Pass resolved values into pure functions; test behavior without providers.
- [ ] Independently test provider resolution, malformed/missing data and refresh behavior.
- [ ] Preserve consistent decisions within requests/operations.
- [ ] Demonstrate disabled server routes/actions/jobs, not just hidden navigation.
- [ ] Document purpose/default/removal criteria and safe versus upcoming release profiles.

### D01e — Outbound resilience

- [ ] Select maintained components against A14 and keep their composition narrow/reusable.
- [ ] Implement typed classification, attempt/total deadlines, bounded backoff/jitter and cancellation.
- [ ] Define shared breaker scope, limited half-open probes and attempt/operation accounting.
- [ ] Prevent retry amplification and unsafe write replay.
- [ ] Emit typed outcome/state telemetry without private payloads.
- [ ] Use deterministic unit tests and separate local-server tests for actual timeout/failure behavior.

### D02 — Application shell

- [ ] Render Today/Whiteboard navigation and shared layout server-side.
- [ ] Provide readable portrait-optimized layout, generous controls, semantic labels and keyboard focus. Keep layout structure adaptable rather than encoding one device's dimensions/orientation into domain behavior.
- [ ] Serve local assets with only necessary TypeScript-generated JavaScript.
- [ ] Support clean drawing-component mount/unmount behavior during navigation.
- [ ] Establish coherent empty/loading/error presentation.

### D03 — Browser-test harness

- [ ] Start/stop an isolated fixture-backed application through the approved browser runner.
- [ ] Cover navigation and portrait viewport with Chromium smoke checks.
- [ ] Keep test state separate from developer data and production credentials.
- [ ] Wait for observable states rather than arbitrary sleeps; retain only safe artifacts.
- [ ] Keep browser installation/execution separate from the fast unit suite.

### D04 — Fixture-backed Today page

- [ ] Model timed/all-day events explicitly; pure projection takes supplied time/timezone.
- [ ] Render realistic, clearly identified synthetic events.
- [ ] Cover Today/upcoming, empty days, long titles and overlapping events.
- [ ] Unit-test sorting, midnight, all-day/multi-day boundaries and DST-relevant dates.
- [ ] Verify rendered agenda in browser tests.

### D05 — Local drawing

- [ ] Implement approved small tool set with smooth local pointer input.
- [ ] Avoid per-movement network calls and continuous idle rendering.
- [ ] Keep coordinates/content correct across sizing changes and preserve logical drawing dimensions for later landscape/portrait adaptation.
- [ ] Suppress drawing gestures only on the canvas; handle pointer cancellation.
- [ ] Clean up listeners on navigation and explicitly indicate temporary drawings until D08.
- [ ] Browser-test visible strokes/tools and navigation; retain physical touch checks for D16.

### D06 — Setup and access protection

- [ ] Define kiosk/admin capabilities and implement passkey setup with a maintained library.
- [ ] Configure installation-specific HTTPS origins/RP ID and document hostname-change implications.
- [ ] Serve bootstrap-only UI while uninitialized; document first-claim risk and recommend setup before external publication.
- [ ] Claim atomically, persist initialization, and never reopen setup on dependency errors.
- [ ] Support multiple labeled passkeys and authorized individual revocation; define last-key behavior.
- [ ] Provide host-authorized reset/re-enrollment with explicit old credential/session invalidation.
- [ ] Enforce authorization and CSRF/origin/session policy on server endpoints.
- [ ] Make protected settings touch-usable; test direct requests, expiration and rejected mutations.
- [ ] Document trusted HTTPS/enrollment prerequisites for the deployed kiosk.

### D07 — Whiteboard storage

- [ ] Implement the approved single-board persistence adapter.
- [ ] Validate actual encoding/dimensions and bound bytes/pixels.
- [ ] Treat missing state as an empty board; preserve prior saved data on failed replacement.
- [ ] Test temporary-resource replacement, corrupt data and storage failures separately from pure tests.
- [ ] Keep persistence scoped to one shared board.

### D08 — Persistent drawing

- [ ] Load saved state and expose dirty/saving/saved/failed feedback.
- [ ] Prevent older in-flight saves from overwriting newer work.
- [ ] Implement approved navigation/save policy without relying on browser unload delivery.
- [ ] Persist clear so reload cannot restore an older image.
- [ ] Browser-test reopen/reload, service restart, failed save and retry.
- [ ] Preserve current unsaved work and report failures honestly.

### D09 — Calendar normalization

- [ ] Convert provider data into validated domain events.
- [ ] Cover timezone/all-day handling, recurrence, exceptions, moved instances, cancellations and multi-day spans.
- [ ] Bound expansion and apply explicit malformed/unsupported-data behavior.
- [ ] Use synthetic fixtures with independently specified expected occurrences.
- [ ] Verify display-window edges, day rollover and DST deterministically.

### D10 — Private CalDAV adapter

- [ ] Discover principal/calendar home and calendars; read a selected calendar without writes.
- [ ] Supply app-specific credentials through orchestration.
- [ ] Bound requests/responses and validate authenticated redirect/discovery destinations.
- [ ] Test authentication failures, discovery, event changes/deletions, malformed responses and outages with a local fake server.
- [ ] Apply the approved resilience policy and cancellation behavior.
- [ ] Document opt-in live verification without private artifacts.

### D11 — Configuration and secret integration

- [ ] Persist selected calendar and connection metadata with explicit configured/unconfigured states.
- [ ] Store integration credentials through the OpenBao adapter and opaque secret references.
- [ ] Use scoped runtime identity and document initialization/unseal/backup responsibilities.
- [ ] Provide existing-manager and dedicated-instance onboarding for separate app/manager containers.
- [ ] Handle unavailable manager and partial cross-store failures without falsely reporting success.
- [ ] Keep secrets out of public views/diagnostics; preserve working configuration on replacement failure.
- [ ] Verify restart behavior and document reset, disconnect and external revocation semantics.

### D12 — Connection settings UI

- [ ] Accept Apple Account email and app-specific password without redisplaying saved secrets.
- [ ] Provide test/discovery/selection/save/replace/disconnect/status actions.
- [ ] Preserve working configuration after failed candidate validation.
- [ ] Distinguish successful connection testing from completed event synchronization.
- [ ] Browser-test success and actionable failures against the fake provider.

### D13 — Live Today composition

- [ ] Wire configuration, secret access, CalDAV, normalization, cache and Today rendering.
- [ ] Refresh outside page-request latency with bounded retry/cancellation behavior.
- [ ] Preserve cached events over restart/upstream failure and expose accurate freshness/error state.
- [ ] Handle expired credentials, changed/deleted events and calendar switching/disconnection.
- [ ] Update date projections independently of upstream changes.
- [ ] Verify full fake-provider flow and opt-in real iCloud synchronization.

### D14 — Exploratory testing skill

- [x] Author `.pi/skills/explore/SKILL.md` and `.pi/prompts/explore.md` for focus/duration requests.
- [x] Require adaptive observation-driven play, honest elapsed-time reporting and safe evidence.
- [x] Report findings without automatically editing code or writing regression tests.
- [x] Protect production credentials and household state.
- [ ] Select/document actual CLI and fixture-app commands.
- [ ] Reload/discover the command and perform a documented fixture-backed dry-run.

### D15 — Deployment and kiosk runbook

- [ ] Document portable executable/OCI requirements and the reference Podman/Quadlet deployment. Put host-specific permissions, persistence, LAN/TLS and startup instructions in the hardware/hosting guide or linked recipes.
- [ ] Maintain PR-friendly compatibility-report guidance for display clients and Proxmox/NAS/other container hosting. Label untested paths honestly; no requirement to certify all listed platforms for Christmas.
- [ ] Resolve A10 and verify approved image/update/health/rollback flow. Split publication/deployment work into focused PRs as needed.
- [ ] Deploy local persistent telemetry with explicit retention/resources and protected endpoints.
- [ ] Configure automatic Chromium startup and ordinary Wi-Fi/server restart recovery.
- [ ] Configure portrait display/touch mapping; document safe shutdown and power-on.
- [ ] Document persistent paths, backup/restore and operational rollback.
- [ ] Verify the initial deployment remains LAN-only and keeps infrastructure interfaces private.

### D16 — Release acceptance

- [ ] Run formatting/linting, fast unit, adapter and browser suites; record coverage and runtime.
- [ ] Run time-boxed exploration and resolve blocking findings; record limitations.
- [ ] Verify physical portrait touch, readability, drawing and navigation on representative dashboard hardware; record versions, limitations and safe evidence. Publish a community report in [hardware.md](hardware.md) only with explicit authorization to share the installation details.
- [ ] Exercise reload, client/server restart, network failure and iCloud outage without losing saved state or misreporting status.
- [ ] Verify private calendar synchronization and protected credential replacement.
- [ ] Measure representative performance/thermals and check for excessive polling/uploads/listeners.
- [ ] Rehearse backup/restore and authorized credential reset; provide a short operating guide.
- [ ] Resolve A13 before public distribution.
- [ ] Obtain release acceptance for the actual Today/whiteboard experience.
- [ ] Record release revision/deployment evidence; repository publication actions require explicit authorization.

## Milestones

1. **Visible demonstration:** shell, fixture-backed Today and local drawing.
2. **Persistent whiteboard:** protected access and reliable save/restore.
3. **Family calendar:** private connection settings, live refresh and cached display.
4. **Release-ready:** deployment, resilience/telemetry, exploration, physical acceptance and recovery checks.

Investigate private calendar connectivity early after its decision gate is resolved. Preserve the release's actual calendar, persistence and security requirements when managing schedule; any scope reduction requires explicit approval.

## Implementation evidence

Add concise PR references, verification results and acceptance evidence here as deliverables are completed. Keep this section factual and current; it is not a conversation or alternative-design archive.
