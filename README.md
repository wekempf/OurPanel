# OurPanel

OurPanel is a self-hosted family dashboard for a wall-mounted touchscreen. The first release will combine a read-only iCloud family calendar and a persistent whiteboard on each designated household panel in a portrait-friendly layout.

**The development server previews the [touchscreen shell](docs/themes.md)** with a read-only sample calendar on Today, a temporary Whiteboard, day and night modes, and local `/health` checks. Drawings survive in-app navigation but disappear on reload. You can inspect telemetry in a local Aspire Dashboard. A separate [installed mode](docs/bootstrap.md#provision-an-installation) supports first-run setup with SQLite and a passkey or password. Open `/account` directly to sign in, manage credentials or administer household accounts. Board persistence and iCloud sync are still pending. Keep this development build private and use only synthetic data.

## Required tooling

### Bootstrap dependencies — install on the host

Linux is the locally verified development platform. Keep these tools on `PATH`, including when Git runs from an editor.

| Dependency | Purpose |
|---|---|
| [Git](https://git-scm.com/downloads) | Clone the repository and run contribution checks. |
| [mise](https://mise.jdx.dev/getting-started.html) | Install project tools and run tasks. Local checks and CI use 2026.10.25. |
| [rustup](https://rustup.rs/) | Supply Cargo and the Rust toolchain selected by the repository. |
| Native build tools, POSIX shell and `kill` | Compile Rust and native dependencies, run hooks and test process shutdown. |
| `curl` and CA certificates | Download installers over HTTPS. |
| NSS `certutil` **only for secure browser tests** | On Ubuntu install `libnss3-tools`. The [secure fixture](docs/acceptance.md#secure-browser-fixture) uses a temporary trust database. |
| [Rootless Podman](https://podman.io/docs/installation) **only for the container stack** | Container builds and networking. On Ubuntu, use `podman`, `uidmap`, `slirp4netns`, `netavark` and `aardvark-dns`. See [host requirements](docs/development.md#local-development-stack). |

On Ubuntu, install the base OS packages, then follow the mise and rustup links above:

```sh
sudo apt update
sudo apt install git build-essential curl ca-certificates dash procps
```

### Project-managed dependencies — no separate installation

| Managed by | Dependencies |
|---|---|
| [mise.toml](mise.toml) — scripts and Compose | Python 3.13.18, uv 0.13.15 and podman-compose 1.6.0. |
| mise and [package-lock.json](package-lock.json) — frontend | Node.js 24.22.2 with npm, Vite 8.4.4, TypeScript 7.0.2, HTMX 2.0.11, Inter 5.3.2, FullCalendar Standard 7.1.5 and temporal-polyfill 1.0.9. See [theme assets and licenses](docs/themes.md#asset-sources). |
| mise — Git hooks | Lefthook 2.3.2 and cocogitto 7.0.0 for commit validation. |
| [Acceptance tests](docs/acceptance.md) — npm | Playwright Test 1.66.0, playwright-bdd 9.2.1 and Node types 26.6.12. The pinned Chromium headless shell and its host libraries are only needed to run browser tests. |
| mise — [interactive exploration](docs/acceptance.md#interactive-exploration) | Task-local Playwright CLI 0.1.27; uses the acceptance Chromium headless shell. |
| mise — [interactive HTTPS fixture](docs/development.md#secure-development) | Task-local mkcert 1.4.4. Trust installation is manual and optional. |
| mise — verification | cargo-nextest 0.9.154, cargo-llvm-cov 0.9.4, c8 12.0.0, actionlint 1.7.7 and Gitleaks 8.24.3. |
| [Python reports](scripts/report-requirements.txt) — uv | coverage 7.18.0, unittest-xml-reporting 4.0.0 and lxml 6.2.1. Only needed for reporting. |
| [rust-toolchain.toml](rust-toolchain.toml) | Rust 1.97.1, rustfmt, Clippy and LLVM tools, installed on demand by rustup. |
| [Cargo.toml](Cargo.toml) and [Cargo.lock](Cargo.lock) | Tokio, Axum, axum-server, axum-extra 0.12.6 (cookies), aws-lc-rs 1.20.0, argon2 0.6.0, webauthn-rs 0.6.3, qrcode 0.15.0 (local enrollment codes), serde_json 1.0.157, icu_normalizer and icu_properties 2.4.0, time 0.3.55, Rustls, rustls-native-certs, ipnet, url, x509-parser, rcgen 0.14.12, uuid 1.29.3, base64 0.23.1, Askama, tokio-rusqlite 0.11.0 (rusqlite 0.44.0 with bundled SQLite and native backup), Jiff (bundled time zones), vparser 1.2.2 (iCalendar content lines), occur 0.2.1 (recurrence), roxmltree 0.21.3 (CalDAV XML), Serde, OpenFeature, toml, OpenTelemetry API/SDK/OTLP, reqwest, httpdate, Tower and Tower Resilience (retry and circuit breaker). Tests also use tokio-rustls, fake, test-that, tempfile, http-body-util, opentelemetry-proto and prost. The lockfile records exact versions and transitive dependencies. |
| [Development stack](deploy/dev/compose.yaml) and [Containerfile](deploy/dev/Containerfile) | Podman pulls digest-pinned Node.js 24.22.2, Rust 1.97.1 and distroless CC Debian 13 images, OpenTelemetry Collector Contrib 0.167.0 and Aspire Dashboard 13.6.5. |

No system Python, global Compose provider, system Node.js installation, database service or secret manager is needed. The built executable needs no Node.js runtime. Initial downloads require network access.

## Getting started

Clone the repository (or your fork), enter the checkout and review `mise.toml` before trusting it:

```sh
git clone https://github.com/wekempf/OurPanel.git
cd OurPanel
mise trust mise.toml
mise install
mise run web:install
```

Choose **one** way to run the server. Both use **http://127.0.0.1:3000**. Open `/health` to see `ok`; it indicates HTTP liveness, not application readiness.

### Run directly

```sh
mise run run
```

Stop with **Ctrl-C**. For native HTTPS or a trusted proxy, see [listener configuration](docs/bootstrap.md). Without `toggles.toml` beside the executable, all [release toggles](docs/development.md#release-toggles) are enabled. This path needs no Podman or collector. [OTLP export](docs/development.md#otlp-export) is off by default.

### Run with Aspire Dashboard

```sh
mise run dev
```

This starts the three containers with the [upcoming profile](deploy/toggles/upcoming.toml), then waits for logs, traces and metrics in [Aspire Dashboard](http://127.0.0.1:18888). The dashboard is unauthenticated and bound to loopback for local development only. Use `mise run dev:logs` to follow container output and `mise run dev:down` to stop the stack. See the [stack guide](docs/development.md#local-development-stack) for troubleshooting and reset behavior.

## Contributing and getting help

Read [CONTRIBUTING.md](CONTRIBUTING.md) and review [lefthook.yml](lefthook.yml). Before committing in **every clone**, run:

```sh
cargo fetch --locked
mise exec -- lefthook install
mise run check
```

If you already use hooks or `core.hooksPath`, reconcile them first; never force an overwrite. **Human and AI contributors must use both `pre-commit` and `commit-msg`. PRs without hook use will be rejected even if CI passes.** Only GitHub Dependabot-generated commits are exempt from local hooks. All CI checks, message rules and maintainer review still apply.

Use scoped Conventional Commit messages and PR titles, for example `fix(http): handle invalid requests`. The pre-commit hook requires the working tree to match the index with no non-ignored untracked files. It never stages or stashes work for you. See the [development guide](docs/development.md) for checks, coverage and CI.

- [Issue forms](https://github.com/wekempf/OurPanel/issues/new/choose) — bugs, ideas and compatibility reports. Use synthetic reproductions and redact private data.
- [Security policy](SECURITY.md) — report vulnerabilities privately.
- [Community expectations](CODE_OF_CONDUCT.md) and [development guidelines](AGENTS.md).
- [Documentation index](docs/README.md), [product plan](docs/plan.md), [release tracker](docs/christmas-release.md) and [hardware and hosting guide](docs/hardware.md).

## License

OurPanel is licensed under the [MIT License](LICENSE). Third-party dependencies retain their own licenses.
