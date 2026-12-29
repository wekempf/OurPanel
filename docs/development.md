# Development

## Development preview

OurPanel serves Today (`/`) with a synthetic calendar, a [temporary drawing surface](plan.md#whiteboard) (`/whiteboard`) and [appearance settings](themes.md) (`/settings`) when the application shell is enabled and a plain-text liveness response (`ok` followed by a newline) at `/health` regardless of release state. HEAD requests are supported. Unsupported methods on registered routes return 405; absent routes return 404.

Today requires JavaScript for the interactive calendar. `GET /calendar/samples?start=2026-03-09&end=2026-03-10&zone=America%2FChicago` returns only synthetic events. Supply ISO civil dates (start inclusive, end exclusive) for up to 42 days and an IANA time zone. The server projects fixed Chicago appointments into the requested window, leaving all-day dates unchanged. Jiff bundles its zone database so the runtime image needs no host zone files. Invalid queries return 400. Preview refresh reloads sample data, not iCloud. Only the installed shell starts the [server refresh worker](plan.md#calendar-connection-and-refresh).

The default preview is independent of [installed LAN setup and accounts](bootstrap.md#complete-setup). It uses synthetic calendar data, not a live provider. The preview Whiteboard keeps strokes in memory during HTMX page swaps. Reloading, closing the tab or opening another tab does not restore a drawing. Do not publish this server externally or supply household credentials/data yet. `/health` reports only HTTP process liveness, not provider connectivity or application readiness.

## Signed-in household demo

Use a graphical desktop (including WSLg) with the locked build dependencies and Playwright Chromium. The regular acceptance installation includes only the headless shell. To add the matching browser window and launch the demo:

```sh
mise exec -- npm exec --offline -- playwright install --no-shell chromium
mise run demo
```

Wait for **Ready** before interacting. Use the opened tab, not another browser. This is a disposable installation with an administrator, designated Whiteboard, sample calendar, weather and four tasks. Try My Account, Admin and Settings. Choose the passkey option if asked to authenticate: a virtual authenticator in this tab handles it. No personal passkey, Apple ID, real location or operator configuration is needed. **Never enter real data.** Close the window or press Ctrl+C to stop. Restarting creates a new household.

The launcher drives normal setup and administration against the loopback fixture below. Only the temporary Chromium process accepts its ephemeral leaf key. The browser context restricts requests to the fixture origin. No system trust change, production switch or alternate authentication endpoint is involved. `mise run demo -- --check` exercises setup and sample-data loading headlessly and exits.

## Calendar connection fixture

Run `mise exec -- cargo run --locked --offline --example calendar_fixture` after installing the locked build dependencies. The disposable server prints its loopback HTTPS URL and temporary public CA path. Trust only that CA in an isolated browser profile, never system-wide. Complete setup, open Administration → Family calendar, enter `demo@example.test` with an invented password and select **Test and find calendars**. Any other email simulates denied access. Choose **Family & friends** for a working read or **Unavailable** for a failed replacement. No real account, token or provider is needed. The fake manager is in memory and the client resolver sends all requests only to the loopback TLS fixture. Its weather endpoint supplies synthetic light snow. Check the header weather button after setup without configuring a real location. Stop with Ctrl+C and discard the browser profile.

## Optional iCloud verification

Run `mise exec -- cargo test --locked --offline --test caldav` for a self-contained loopback check. Never substitute live credentials or enable production DNS in this fixture.

Live verification requires explicit operator approval. Use a trusted HTTPS installation with private access, a dedicated test account, a new app-specific password and only synthetic calendar entries. Disable browser recording, traces, screenshots, request logging and diagnostic payload collection. Enter credentials only in protected settings, never in commands or configuration examples.

1. Discover calendars, select the synthetic calendar and confirm the expected timed, all-day and recurring entries for a known week. Check an occurrence moved across the window boundary.
2. Edit and remove synthetic entries in the provider's client. Verify changes after refresh without OurPanel making calendar writes. Confirm the dashboard remains usable during a temporary outage and recovers after connectivity returns.
3. Disconnect in OurPanel, revoke the app-specific password separately at Apple and remove the synthetic data. Record only the build, pass/fail categories and remaining limitations. Never publish account identifiers, calendar URLs, event data or credentials.

## Repository layout

OurPanel uses one Rust package. `Cargo.toml`, `Cargo.lock` and `rust-toolchain.toml` at the root define the package, dependency versions and toolchain.

| Path | Responsibility |
|---|---|
| `src/main.rs` | Compose the executable and manage startup and shutdown. |
| `src/lib.rs` | Expose application modules to the executable and integration tests. |
| `src/application/` | Resolve configuration and orchestrate use cases. |
| `src/adapters/` | Handle HTTP, bootstrap and TLS, the server lifecycle, SQLite and release configuration. |
| `deploy/toggles/` | Maintain versioned safe and upcoming release profiles. |
| `src/telemetry.rs`, `src/telemetry/export.rs` | Define typed operation scopes and manage optional OTLP export. |
| `templates/` | Render HTML with Askama. |
| `web/`, `build.rs`, `vite.config.js` | Type-check browser behavior, bundle the default theme into the executable and test display policy. |
| `tests/` | Exercise adapters and the executable. Rust unit tests live alongside their modules. |
| `acceptance/`, `playwright.config.ts`, `examples/fixture.rs` | Define [Gherkin acceptance scenarios](acceptance.md), browser steps and a loopback-only test executable. |
| `scripts/` | Run contributor checks, orchestrate the dev stack and test the Python tooling. |
| `deploy/dev/` | Build the application image and configure the local Compose services and Collector. |
| `.github/workflows/` | Run hosted checks. |

### Private installation notes

Optionally keep hardware, hosting, networking and validation notes in `local/installation.md`. Coding agents read this file when present; the [product plan](plan.md) defines shared requirements. A fresh clone needs no private notes.

Git ignores `/local/` but does not encrypt files or remove tracked content. Never force-add these files, include credentials or copy private details into PRs, logs or tracked documentation. Share sanitized [hardware reports](hardware.md) separately.

## Toolchain and startup

Follow the [bootstrap and project setup](../README.md#required-tooling). `mise install` installs the tools in `mise.toml` into mise-managed storage; `mise run` and `mise exec` select them for this checkout without replacing system installations. `rust-toolchain.toml` pins **Rust 1.97.1** with rustfmt, Clippy and LLVM tools. Rustup downloads the specified components when needed. `Cargo.lock` is checked in; routine builds use `--locked`.

Run `mise run web:install` in each new checkout and after changing frontend dependencies. It uses `npm ci` with the committed lockfile and lifecycle scripts disabled. Cargo's `build.rs` runs TypeScript checking and Vite on frontend changes, including for tests. It writes to Cargo's build output, never the source tree. Build and test through mise so the pinned Node.js is available. Build steps do not install npm dependencies.

```sh
mise run run
```

Open `http://127.0.0.1:3000`. The executable prints its actual listening address on successful startup. To select a different IP/port:

```sh
OURPANEL_LISTEN=127.0.0.1:8080 mise run run
```

For named origins, dual listeners, native TLS or trusted proxies, use [executable-adjacent `bootstrap.toml`](bootstrap.md) instead. Do not set `OURPANEL_LISTEN` with that file. The remote listener defaults to health checks only; see [remote household access](bootstrap.md#remote-household-access). `mise run dev:secure` remains a separate test fixture.

Without that file, `OURPANEL_LISTEN` accepts a numeric socket address, including IPv6 such as `[::1]:3000`. An absent value defaults to `127.0.0.1:3000`; an empty, non-Unicode or malformed value fails startup rather than silently reverting to a default. Port `0` requests an OS-assigned port. Hostname resolution is intentionally not performed. Binding a non-loopback address is explicit and is not authorization or a production deployment configuration.

`/themes` returns the in-memory catalog. `/settings/themes` also checks the five-minute discovery interval. `/themes/{id}/{*name}` serves supported package assets. These routes share the shell release gate; no additional service or persistent store is necessary.

For [theme development](themes.md), keep `mise run run` on its default port. In another terminal run `mise run web:dev` and open `http://127.0.0.1:5173`. Vite serves source assets with hot updates and proxies the two pages and liveness route to Axum. Restart the Rust process for template or server changes. Use the direct server on port 3000 to check the embedded build. The Vite source server is for trusted local development only; it does not enforce release toggles on source files.

The release binary is built with `mise exec -- cargo build --locked --release` and runs directly as `target/release/ourpanel`. No Node runtime, database, secret manager or container stack is needed for the preview. Linux is the current automated validation target; other platforms are not yet verified.

### Secure development

For a synthetic dashboard over HTTPS, install the locked frontend packages, then run:

```sh
mise exec -- cargo fetch --locked
mise run dev:secure
```

Open one of the printed `https://lan.localhost:<port>`, `https://remote.localhost:<port>` or `https://proxy.localhost:<port>` URLs in a browser that resolves `.localhost` to loopback, such as Chromium. Stop with Ctrl+C. The task uses the Rust acceptance fixture, not your running server. The three HTTPS listeners forward to the same ephemeral loopback HTTP fixture. Only the proxy simulation sets original HTTPS and host headers. **All three are anonymous**, not production TLS, proxy trust or authentication. Never publish their ports or use real credentials.

The task uses mkcert's local development CA, creating it if needed. It removes temporary leaf files after loading them and does **not** install trust. If the browser reports an unknown issuer, stop rather than bypassing validation. Use the [isolated automated scenarios](acceptance.md#secure-browser-fixture) for a check without host trust changes.

Only if you decide to trust mkcert on this workstation, run `mise exec mkcert@1.4.4 -- mkcert -install` yourself in the same environment as the browser, then restart the browser. This may require elevated permissions and affects other applications. Keep the CA private key outside the checkout and never share it. To remove that trust, use `mise exec mkcert@1.4.4 -- mkcert -uninstall`; check for other projects using the same CA first. A browser on a different host or outside a development VM may use a different trust store.

### Shutdown and failures

On Unix, register SIGINT and SIGTERM handlers before announcing startup. On other platforms, use Tokio's Ctrl-C handling. Shutdown stops accepting new work and gives existing requests **10 seconds** to drain. Exceeding that deadline exits unsuccessfully; process/runtime termination ends remaining connection work. Signal and startup errors also produce a nonzero exit status.

Errors remain typed through composition and are formatted only at the executable boundary. Startup failures do not echo invalid environment values. I/O failures report safe error categories (such as address-in-use or permission-denied), not raw underlying error messages. Console diagnostics remain independent of telemetry.

There are no application background jobs in this foundation. Job supervision, cancellation of integrations, blocking work and broader error policies will be designed with the operations that need them.

## Release toggles

The executable reads **`toggles.toml` alongside the executable**, not from the working directory. With `cargo run` or `mise run run` this is normally `target/debug/toggles.toml`. No environment variable or search path selects a different file. Changes take effect at the next start; there is no polling.

| Startup input | Result |
|---|---|
| No file | Enable the shell, weather and tasks. Calendar editing, sleep mode and remote access require explicit opt-in. |
| Present file | Enable only entries explicitly set to `true`. An empty file or empty `[release]` disables everything. |
| Unreadable file, dangling link, non-file, malformed TOML, unknown section or key, non-boolean value | Fail before binding the HTTP listener. Diagnostics exclude file contents and unknown names. |

Use flat, stable `snake_case` keys under `[release]`. For example:

```toml
[release]
application_shell = true
weather = true
tasks = true
```

`calendar_editing = true` under `[release]` with `application_shell = true` enables installed household schedules, annotations, local calendars and **real writes to a connected Family Calendar**, including signed-out registered panels. Keep other desired flags explicit. Use `mise run demo` for review: its CalDAV service is disposable and isolated, including PUT and DELETE. Do not enable on a live calendar before provider verification. Remove the gate only after provider and household acceptance. Schemas 14–15, top-level package discovery and separate browser default/temporary controls are independent of this gate.

`sleep_mode = true` enables the installed [photo display](household.md#sleep--photos) and its `/photos/` stock image routes only with `application_shell = true`. This is independent of calendar editing. The disposable demo enables it. The binary embeds [credited WebP files](photos.md) from `photos/`; keep personal photos out of this directory. The same gate controls the private `/album` routes. Remove the gate after installed touch and idle verification and household acceptance.

`remote_access = true` enables authenticated household routes on a separately configured remote listener after setup. It requires `application_shell`, not `sleep_mode`. Remove this gate after listener isolation and household acceptance; keep explicit listener configuration. The disposable demo check uses a second loopback TLS socket with the same origin to exercise passkey sign-in, denied routes, shared uploads and restoration.

`tasks` enables the shared Tasks & Chores page, navigation and API on installed dashboards only. It is suppressed when `application_shell` is off. Remove the gate after household acceptance. The SQLite migration runs regardless of the toggle.

`weather` gates the installed header button, `/weather` and scheduled outbound work, subordinate to the shell. Without a [configured location](bootstrap.md#optional-weather) it is inert. Remove this release toggle after installed verification; retain the location opt-in.

`application_shell` is a top-level gate for the touch shell. Disabled means `/`, `/whiteboard`, `/calendar/samples` and `/assets/{name}` are not registered, even for direct requests. `/health` is always registered. Remove this gate and both profile entries when the shell ships unconditionally. Replace the sample endpoint when live calendar wiring ships. Gate future actions and background jobs at the server boundary. Release toggles are not access controls.

- [Safe](../deploy/toggles/safe.toml) disables the unfinished shell. Future production tooling must verify this file exists and install it as `toggles.toml` before launching. No production deployment tooling is included.
- [Upcoming](../deploy/toggles/upcoming.toml) enables the shell. `mise run dev` requires this file before invoking Compose and mounts it read-only at `/usr/local/bin/toggles.toml`. Recreate the stack after editing it. The image alone does not contain a profile.

The [OpenFeature adapter](../src/adapters/release.rs) evaluates the immutable profile once. The [application](../src/application/release.rs) models feature-specific decisions as `Release<T>`: only the enabled variant carries the feature and its child decisions. Disabled parents suppress children without changing configured values. The router receives the resolved shell decision, not a provider. Replacing the adapter with a live source requires taking a consistent snapshot at each operation boundary.

When telemetry is enabled, inspect the startup span for `ourpanel.release.resolved`: `release.provider`, `release.source`, `release.enabled_count`, `release.disabled_count` and each `release.<key>` boolean. Configuration failures emit `ourpanel.release.failed` with a safe reason instead. No per-request evaluation or telemetry lookup is needed.

## SQLite adapter

Installed startup opens the [SQLite adapter](../src/adapters/sqlite.rs) when `[storage]` is configured. The bundled build needs a C compiler, not a system SQLite installation. Use `SCHEMA.create` only for explicit provisioning, `SCHEMA.open` for existing state and `SCHEMA.restore` for recovery to a fresh path. See the [storage checklist](storage.md) for mount permissions and backup policy. `mise exec -- cargo test --locked --offline --test sqlite` exercises isolated file-backed databases.

Add migrations as numbered SQL files in `src/adapters/sqlite/migrations/` and append the corresponding `include_str!` entry to `SCHEMA`. Version 1 records history. Never edit, delete or reorder released scripts. Use transactional SQL only: the adapter owns transaction boundaries, `user_version` and history. Do not issue transaction control statements, change journaling or modify history inside scripts. Test upgrades from a previous version, preservation of existing data and rollback of the complete batch.

Keep SQL and worker closures within storage adapters. Reads use either of two read-only workers. Writes use a single immediate transaction. Each worker admits one operation at a time and returns `AtCapacity` rather than building an unbounded backlog. A canceled request may still commit. Do not blindly retry a write; check the saved outcome or use an idempotent operation. On shutdown, stop admission and drain with a deadline. A timeout does not reopen admission or imply rollback.

## Local development stack

Use this only on a trusted local workstation with synthetic data. The stack has no login, TLS or durable telemetry store. Do not forward its ports or expose it through a tunnel. The bare server, unit tests and loopback OTLP tests do not require containers.

After `mise install`, the stack needs **rootless Podman** with working user namespaces, subordinate UID/GID mappings, container DNS and cgroup v2 memory controls. On Ubuntu, install `podman`, `uidmap`, `slirp4netns`, `netavark` and `aardvark-dns` using the OS package manager. Verify `podman info` as your normal user. Linux with Podman 4.9.3 and netavark was tested locally; Docker and a system Compose provider are not required.

| Task | Behavior |
|---|---|
| `mise run dev` | Build the app, recreate the development services, and check app liveness, Collector health and all three signals for `ourpanel` in Aspire. |
| `mise run dev:logs` | Follow the last 100 lines and new container output. Ctrl-C stops following, not the services. |
| `mise run dev:down` | Stop and remove this checkout's containers and network, retaining named volumes and build cache. |
| `mise run dev:reset` | Confirm and tear down with `--volumes`. Only volumes of this Compose project are in scope. No application volumes exist yet. |
| `mise run run` | Start the native binary in the foreground instead of using containers. |

The [launcher](../scripts/dev.py) calls the mise-pinned `podman-compose` directly with the [development Compose file](../deploy/dev/compose.yaml), not the host's default provider. Project and image names include a hash of the checkout path. Stop the stack before moving the checkout. Different checkouts still share the same fixed ports, so run only one at a time.

| Service | Loopback URL | Memory limit |
|---|---|---|
| OurPanel | `http://127.0.0.1:3000/health` | 128 MiB |
| Collector | `http://127.0.0.1:13133/` (health only) | 256 MiB |
| Aspire Dashboard | `http://127.0.0.1:18888` | 512 MiB |

The app sends OTLP/HTTP to `collector:4318` on an internal network. The [Collector](../deploy/dev/collector.yaml) forwards uncompressed protobuf to `dashboard:18890`; neither ingestion port is published. Its memory limiter is 192 MiB, with a 32 MiB spike allowance. Each exporter queue holds at most 64 requests with two consumers and a ten-second retry window. Aspire keeps up to 5,000 logs, 2,000 traces, 5,000 metric points and 32 resources in memory. Recreating or removing the dashboard discards its history.

The [multi-stage build](../deploy/dev/Containerfile) uses only the locked Rust and web manifests, build scripts and configuration, `src/`, `web/` and `templates/` as application inputs. Node.js is copied into the builder only; [`.containerignore`](../.containerignore) excludes everything else, including `.git/`, `local/`, `.temp/` and host builds. The runtime image contains the binary on a distroless base. It runs as UID/GID 65532 with a read-only root filesystem and no application data mounts. Development image builds require network access and additional memory beyond the running service limits.

Open `/` to generate a request. In Aspire, select `ourpanel` and inspect **Structured logs**, **Traces** and **Metrics** for startup, HTTP requests and the duration histogram. Metrics normally arrive after the first 15-second export interval. After Compose startup, readiness polling has a 45-second budget. If it fails, check the reported service or missing signals, inspect `mise run dev:logs`, check for occupied ports and run `mise run dev:down` before retrying. Re-run `mise run dev` after code or configuration changes.

## Typed telemetry

`Telemetry::default()` runs work without recording or exporting data. `Telemetry::from_providers` accepts caller-owned OpenTelemetry SDK providers for isolated recording. The executable defaults to no-op telemetry. No collector or additional configuration is required.

- `ourpanel.startup` starts before reading listener configuration and ends when the listener, shutdown handling and router are ready, or on startup failure. Serving and shutdown are outside this interval.
- `ourpanel.http.request` measures router processing through response creation, not body transfer. Only 5xx responses count as server failures. HTTP spans and logs use the standard method and Axum's matched route template, not the raw URL. For example, `GET /health → 200 OK (0.000069 s)` includes the status and elapsed time. Unmatched paths appear as `<unmatched>` and nonstandard methods as `_OTHER`. Structured fields are `http.request.method`, `http.route` (matched only) and `http.response.status_code` (once a response exists). Never include path parameter values, queries, headers, bodies or error text.
- Each operation uses a span and correlated `ourpanel.operation.start` and `ourpanel.operation.end` logs with matching wall-clock timestamps. The end log includes monotonic elapsed seconds (`duration_s`). The `ourpanel.operation.duration` histogram uses seconds (`s`) and only `operation` and `outcome` labels.
- Start and success are informational, failure is an error, and dropping pending work records a cancellation warning. Context is attached per poll, not across suspension. Independently spawned tasks must explicitly propagate their parent context.

### OTLP export

Set `OTEL_EXPORTER_OTLP_ENDPOINT` to a trusted collector's **base URL** before starting the executable. This enables logs, traces and metrics together over OTLP/HTTP with binary protobuf. For example, with a local HTTP receiver already running:

```sh
OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318 mise run run
```

Open `/health`, stop the server and look for `ourpanel.startup` and `GET /health` spans, correlated start/end events and `ourpanel.operation.duration` measurements. The executable does not start a collector. Remove the base endpoint or set `OTEL_SDK_DISABLED=true` and restart to disable export. No storage changes are involved.

- The SDK appends `/v1/logs`, `/v1/traces` and `/v1/metrics` to the base URL. `OTEL_EXPORTER_OTLP_{LOGS,TRACES,METRICS}_ENDPOINT` overrides a signal with a complete URL, but does not enable export alone. Use HTTP or HTTPS without embedded credentials, query or fragment. Redirects are disabled. Use HTTPS beyond loopback.
- Supply authentication through `OTEL_EXPORTER_OTLP_HEADERS` or the signal-specific `OTEL_EXPORTER_OTLP_{LOGS,TRACES,METRICS}_HEADERS` (comma-separated `key=value` pairs, percent-encode special characters). A signal-specific header list replaces the common list. Inject secrets through the deployment environment, never through tracked files, resource attributes or command examples.
- All signals share `service.name=ourpanel` and the package version as `service.version` by default. `OTEL_RESOURCE_ATTRIBUTES` sets comma-separated deployment metadata; `OTEL_SERVICE_NAME` takes precedence for the name. Use only non-sensitive, low-cardinality values. Configuration is read at startup, outside the measured application startup interval.
- SDK workers export logs and spans in batches of up to 128, triggered every second or when a batch fills. Each signal has its own 512-entry queue. Full queues can drop records. Metrics aggregate in memory and export every 15 seconds. HTTP attempts time out after 500 ms. The OTLP exporter permits one retry for transient failures within a 750 ms retry budget; an already-started attempt can finish after that budget. Client retries are disabled. These limits and the protocol are fixed, not selected by environment variables.
- Invalid endpoints or exporter construction failures disable export with a redacted diagnostic. Delivery is best effort: collector availability does not control liveness or the application exit code. On startup failure or server exit, the process waits at most three additional seconds for provider shutdown and final export. Unsent data may be lost. The HTTP drain deadline is separate.

## Checks

Use `mise run check` for formatting, lint and fast unit checks during development. Defer integration tests, acceptance tests and coverage to CI or run once before pushing and opening a PR. Use `mise run check:integration` for the shared checks plus all Rust targets and doctests, `mise run report:python` for the Python suite including real hook tests, and [the acceptance guide](acceptance.md) for Chromium. The commands below target individual Rust checks.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked

# Isolated unit tests, including in-memory telemetry; no environment mutation, sockets or services.
mise exec -- cargo test --locked --lib

# Separate adapter tests: in-memory HTTP, loopback servers, child processes.
mise exec -- cargo test --locked --test http --test server --test startup --test otlp

# Both groups, including binary unit targets, then documentation examples.
mise exec -- cargo nextest run --locked --all-targets
mise exec -- cargo test --locked --doc
```

Once the pinned toolchain and locked dependencies have been downloaded, add `--offline` to Cargo build/test commands to avoid registry access. Initial toolchain/dependency acquisition is separate from test execution; no tests need iCloud, production credentials or developer infrastructure.

HTTP tests exercise the actual Axum router and Askama rendering in memory. Server tests use ephemeral loopback ports, synthetic handlers, explicit readiness/completion signals and bounded deadlines. Executable tests provide child-local environment values; they never mutate the test runner's global environment. OTLP tests launch the binary with an isolated environment, decode protobuf at a loopback receiver and exercise unavailable sinks without production credentials. Unix process-signal tests also require the system `kill` command. These checks neither download nor launch browsers.

### Compound assertions

Prefer `assert_eq!` for a single expected value. When several observations establish one result, use [`assert_all`](../tests/support/mod.rs) with `test_that::verify_that!`. For example, the [calendar response tests](../tests/http.rs) check both ends of one trip's civil date interval together. Cache policy and lesson time conversion are separate behaviors.

```rust
assert_all(
    "the trip keeps its civil dates",
    [
        verify_that!(trip.start, eq("2026-03-09")).failure_message("inclusive arrival date"),
        verify_that!(trip.end, eq("2026-03-12")).failure_message("exclusive checkout date"),
    ],
);
```

Import `test_that::prelude::*` and `crate::tests::assert_all` in library unit tests. Integration test files using the helper declare `mod support;` and import `support::assert_all`. The helper collects returned mismatches into one panic so their values, locations and explanations survive in the Nextest JUnit failure body. It does not catch panics: establish prerequisites before the group, and avoid indexing or unwrapping inside it. Compare only safe observations; matchers can print the entire input on failure.

## Coverage

`mise run check` uses Nextest only for library and binary unit tests. `mise run check:integration` runs Nextest on all targets and `cargo test --doc` for documentation examples. `cargo test --locked --all-targets` remains usable. The uninstrumented Nextest run writes `target/nextest/default/rust.xml`. Coverage runs separately, so instrumentation overhead does not distort Rust timings.

| Command | HTML entry point | Other outputs in the report directory |
|---|---|---|
| `mise run coverage` | `target/coverage/html/index.html` | `lcov.info` (LLVM, including `build.rs`) |
| `mise run report:python` | `target/python-report/html/index.html` | `lcov.info`, `python.xml` (coverage.py and unittest-xml-reporting) |
| `mise run report:web` | `target/web-report/lcov-report/index.html` | `lcov.info`, `web.xml` (Node JUnit and V8 via c8) |

The first Python reporting run uses uv to acquire [pinned reporting dependencies](../scripts/report-requirements.txt). They are not required by hooks or ordinary `unittest` discovery. Use `UV_OFFLINE=1` after priming the cache. Frontend coverage includes unimported JS/TS files and the JS comment publisher. Python measures `scripts/` in the test process, not scripts copied to temporary repositories. Keep Rust test modules in sibling `tests.rs` files so LLVM can exclude them alongside `tests/`. Generated assets and dependencies are outside the source scope.

Each tool defines executable lines differently. The combined percentage weights by reported lines, not by suite. Look at missed behavior, not a percentage target. Use synthetic data only; HTML includes source and JUnit may contain failure diagnostics. Never publish local artifacts with private data.

The initial Linux baseline has 4 pure unit tests and 13 adapter/process tests. Its line coverage is **83.21%**. The warm `cargo test --locked --offline --lib --quiet` command took a median **0.1068 seconds** over five runs on the development machine (range 0.0969–0.1114 seconds), including Cargo overhead; the unit harness reported under 0.01 seconds. These are measurements, not performance gates. Remaining coverage primarily concerns error formatting/source plumbing and difficult-to-trigger OS/server failures. No artificial failure injection was added solely to cover those lines.

## GitHub Actions

`.github/workflows/check.yml` defines build/lint/test, commit-policy/hook-test and coverage jobs on GitHub-hosted Ubuntu 24.04 runners. It runs on pull requests (including title edits), pushes to `main`/`feature/**`, and manual dispatch. The build job fetches locked dependencies and runs the shared offline check script with integration tests enabled. The separate **Acceptance tests** job runs [Gherkin scenarios](acceptance.md) against the fixture executable and retains Cucumber HTML even when scenarios fail.

- The toolchain and coverage-tool versions are pinned; actions use commit SHAs.
- Check jobs have read-only repository access, no persisted Git credentials, deployment access or homelab runners. The four [required checks](#hosted-repository-protection-and-dependency-updates) include browser acceptance. Neither coverage nor timing has a threshold.
- Open **Test timings and line coverage** on the run summary for suite totals, slowest tests, failure/skip reasons, per-file missed lines and expandable timings. Durations are sums of individual cases, not elapsed CI time. Only the uninstrumented Rust, full Python, reporting Node and acceptance runs contribute; hook checks, doctests and instrumented Rust reruns are not counted again. Missing reports are identified, not shown as zero tests passed.
- Download `rust`, `coverage`, `python` and `web` artifacts within seven days for JUnit, LCOV and HTML. Extract each archive before opening its HTML index. The `tests` artifact combines the four JUnit reports for Codecov, wrapping Node's top-level cases in a suite and expanding empty skip elements for parser compatibility. The review job also writes a small `review.json` on PRs.
- [Test comment publisher](../.github/workflows/test-comment.yml): the default branch's `workflow_run` job has actions/content read and PR write. It never checks out the PR, executes its scripts or extracts archives. It matches the triggering repository, branch and current open PR head, validates limited numeric fields and test labels, then updates its own marked comment. A fork supplies data, never a target PR number. This workflow only starts after it exists on the default branch.

### Codecov setup

1. Activate the repository in Codecov, grant its GitHub App access to this repository for PR comments and enable Test Analytics. Store a repository-scoped upload token as the GitHub Actions secret `CODECOV_TOKEN`, never in a file. Public fork PRs use Codecov's tokenless fork support; do not pass secrets to forks or enable unrestricted organization-wide uploads.
2. The separate upload jobs send only explicit LCOV files (`rust`, `python`, `frontend`) and JUnit XML (`tests`) on PRs and pushes to `main`. The upload action and CLI are pinned. Upload failures are visible but non-blocking. GitHub summaries and artifacts do not depend on Codecov.
3. Verify a successful `main` upload before relying on base comparisons. On a subsequent PR check the [Codecov configuration](../codecov.yml) against the coverage comment, base and patch deltas, highlighted source and Test Analytics. Push a second revision to verify both comments update rather than accumulate. Timing history needs multiple uploaded runs. Missing history is not zero coverage.

See the [release tracker](christmas-release.md#d01f--conventional-commit-enforcement) for hosted enforcement status.

## Contribution workflow

Start with [CONTRIBUTING.md](../CONTRIBUTING.md) for PR expectations, licensing and community/security reporting links.

Use short-lived `feature/<description>` branches and Conventional Commits such as `feat(foundation): add runnable server`. Keep changes reviewable. See the [README prerequisites and getting-started guide](../README.md#required-tooling) before contributing.

**Use of the repository's pre-commit and commit-msg hooks is mandatory for human and AI contributors. Their PRs submitted without using these hooks will be rejected, even if CI passes.** Only GitHub Dependabot-generated commits are exempt from local hook execution; they must still pass every CI check and message rule and receive maintainer review. Install the hooks in every clone before committing, resolve failures, and do not disable or bypass checks. If hook installation or execution fails, resolve the tooling problem before submitting a PR.

### Install development guardrails

Use the [host prerequisites](../README.md#required-tooling). Linux is the verified hook-test platform. `mise.toml` supplies Python, Lefthook and cocogitto; these are development tools, not application runtime dependencies. Review the configuration before trusting it.

```sh
mise trust mise.toml
mise install
cargo fetch --locked
mise exec -- lefthook install
```

Installation is explicit per clone; builds do not install hooks or alter Git configuration. Do not force installation over existing hooks or `core.hooksPath`; inspect and reconcile existing hook management first. Keep mise available on PATH when committing. Hook installation has been verified locally and in disposable repositories; cloning alone does not install hooks.

### Checks and staged-file safety

`pre-commit` runs `scripts/guardrails.py check --staged` through Lefthook:

1. Reject unstaged tracked changes, unresolved conflicts and non-ignored untracked files.
2. Run fast message-policy and display-mode tests.
3. Check formatting, run Clippy on all targets with warnings denied, then run only Rust library and binary unit tests through Nextest.
4. Check index/working-tree agreement again.

The shared checks include `npm test --offline` for the display policy. Cargo checks run sequentially to avoid build-lock contention. They are offline and locked; dependency acquisition is a separate explicit step. `Cargo.toml` forbids first-party unsafe code and denies `dbg!`, `todo!` and `unimplemented!`. Hooks never format, stage, stash or download dependencies automatically. They fail with guidance rather than changing the proposed commit.

The conservative staging rule rejects unrelated unstaged changes too: otherwise an unstaged module or untracked template could make a broken staged commit pass. Stage only intended files or manually set unrelated work aside. Ignored files must not be required source inputs; build caches remain ignored. This is not an isolated index build or a defense against concurrent edits—do not edit files during a commit. CI validates the committed checkout independently.

Run checks during development without the clean-index requirement:

```sh
mise run check
mise exec -- actionlint .github/workflows/*.yml
mise exec -- gitleaks git --staged --redact
```

The Python reporting job runs hook integration tests in disposable repositories using real Git/Lefthook/cocogitto with a recording Cargo stub to verify orchestration and failures; the shared check command separately verifies real Cargo behavior.

### Commit-message policy

`commit-msg` and CI share `scripts/guardrails.py`: project shape checks followed by `cog verify --file`. Cocogitto 7 reads a Git identity even for verification. Only the validator subprocess gets a temporary home with a synthetic identity. No contributor, checkout or runner configuration is changed. An unexpected return code indicates a validator failure, not a policy rejection. No version/release automation is enabled.

- Required shape: `type(scope): description`, or `type(scope)!: description` for breaking changes.
- Lowercase standard types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
- Scope starts with a lowercase ASCII letter, followed by lowercase letters, digits or hyphens.
- Summary is at most 72 Unicode characters, with a nonempty description and no surrounding whitespace/control characters. Separate any body from the summary with a blank line.
- Use imperative descriptions; grammar is reviewed, not guessed by a regex.
- No merge/revert exceptions: use messages such as `chore(merge): merge main` or `revert(calendar): revert today view`. Default Git merge/revert messages and fixup/squash/amend prefixes are rejected; edit the message to comply.

To validate an existing message file manually:

```sh
mise exec -- python3 scripts/guardrails.py message /path/to/message
```

CI validates every new commit in the PR base-to-head range, including merge commits, and the PR title for squash-merge readiness. Pushes validate their before-to-after range. New branches and forced `feature/*` pushes whose previous tip is missing from the checkout validate the full branch from its merge base with `origin/main`. This fallback never replaces a nonzero `main` push range. Prefer updating PR branches by rebase: GitHub's default merge message does not meet the scoped commit policy. Manual dispatch validates HEAD. Event text is read from GitHub's JSON payload, never interpolated into shell commands. A squash merge must retain the validated PR title as its summary; other merge methods must also preserve compliant messages.

CI verifies committed code and messages, but cannot prove that local hooks ran; mandatory hook use is also a contribution policy. Hooks can technically be bypassed and repository scripts can be changed.

### Hosted repository protection and dependency updates

GitHub `main` protection requires PRs and resolved review conversations. It also requires an up-to-date branch and these checks from the GitHub Actions app:

- **Build, lint and test**
- **Commit policy and hook tests**
- **Coverage report (no percentage gate)**
- **Acceptance tests**

Protection applies to administrators; force pushes and branch deletion are disabled. Linear history is required. Squash and rebase merges are available; merge commits are disabled. Squash summaries default to the validated PR title. Maintainer review remains contribution policy; a second-person approval is not enforced while the repository has only one collaborator. No Dependabot status-check or branch-protection bypass is configured.

GitHub administration controls these protections. Local hook installation does not configure branch protection.

`.github/dependabot.yml` schedules weekly Cargo, npm and GitHub Actions updates, limited to five open version-update PRs per ecosystem, with the `chore(deps)` message prefix. It takes effect on the default branch. Dependabot alerts and security updates are enabled in GitHub; they still depend on GitHub's dependency graph and advisory coverage. No automatic merging is enabled by this configuration. Review dependency changes and correct any generated messages that exceed the project's 72-character limit.

### Keeping Dependabot PRs current

After a push to `main`, [Request Dependabot rebases](../.github/workflows/dependabot-rebase.yml) compares each open, same-repository Dependabot update targeting `main` against the pushed commit. It requests `@dependabot rebase` only when the PR is behind. The job serializes runs, rechecks the PR and trunk tips before commenting, and skips a matching request by the same account for the same pair of revisions. It runs only the script from `main`, never PR code. It cannot merge or force-push a branch.

Dependabot requires commands from a user with push access. Configure a fine-grained personal access token from such a maintainer, scoped to **only this repository**, with **Issues: Read and write** and the automatic metadata access. No contents write permission is needed. Store it as the repository **Actions** secret `DEPENDABOT_REBASE_TOKEN`, set an expiration and rotate before expiry. The normal read-only workflow token handles discovery and comparisons. The maintainer token identifies the commenter and posts the request under that account. Without the secret, a run needing to comment fails with a setup message; it does not fall back to the Actions bot.

A successful request is not proof of a rebase. Verify Dependabot's response, the new PR head and the required checks. If necessary, comment `@dependabot rebase` as a maintainer. Avoid **Update with merge commit**: its generated message fails commit policy. The workflow never requests recreation, which could discard manual edits.

Mise pins, the Rust toolchain, the coverage-tool command pin and third-party license obligations need separate review; Dependabot does not cover them all. Private vulnerability reporting is enabled; the dedicated reporting email remains TBD.

See [AGENTS.md](../AGENTS.md) for development policy and the [release tracker](christmas-release.md) for current acceptance evidence and unresolved decisions.
