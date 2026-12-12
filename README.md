# OurPanel

A self-hosted, touch-friendly family dashboard for a wall-mounted browser.

**Status: runnable development foundation.** The server renders an introduction and a health endpoint. Calendar, whiteboard and setup are not implemented yet.

The first release targets a portrait-optimized Today page showing a read-only family iCloud calendar and a simple, shared persistent whiteboard. Adaptive landscape/portrait layouts, other household features and optional integrations will follow.

## Approach

- Rust server: Tokio, Axum, Askama, and SQLite by default.
- HTMX and small TypeScript components compiled to browser JavaScript.
- Local-first hosting, with Podman deployment and OpenTelemetry observability planned.
- Functional domain code, ports and adapters, and fast isolated unit tests.

The Rust HTTP/template foundation is implemented; storage, client interactions, containers and observability remain planned.

## Required tooling

Linux is the verified development platform; other platforms are not yet verified. Install these prerequisites yourself and ensure their commands are on `PATH`:

| Tool | Installation / purpose |
|---|---|
| [Git](https://git-scm.com/downloads) | Install through your OS package manager; needed to clone and contribute. |
| Native Rust build prerequisites | A C compiler/linker and platform development libraries. On Ubuntu, install `build-essential`. |
| [rustup](https://rustup.rs/) | Follow the official installer; provides `rustup` and `cargo`. The repository pins Rust 1.97.1, rustfmt, Clippy and LLVM tools, downloaded on demand. |
| [Python 3.10+](https://www.python.org/downloads/) | Install through your OS package manager; `python3` runs developer checks using only the standard library. No pip packages or virtual environment are needed. |
| [mise](https://mise.jdx.dev/getting-started.html) | Follow its installation instructions and keep `mise` on `PATH`, including when Git runs hooks. |
| POSIX shell and `kill` executable | Needed for hooks and Unix process tests. Usually supplied by the OS; Ubuntu provides `sh` via `dash` and `kill` via `procps`. |

On Ubuntu, the OS prerequisites can be installed with:

```sh
sudo apt update
sudo apt install git build-essential python3 curl ca-certificates dash procps
```

Then install **rustup and mise** using their official instructions above. `curl` and CA certificates support HTTPS installer downloads. Initial setup requires network access; warmed checks run offline.

`mise install` installs the pinned **Lefthook** hook manager and **cocogitto** Conventional Commit validator from [`mise.toml`](mise.toml); no separate manual installation is needed.

Optional verification tools (not required to run the app or commit):

- **cargo-llvm-cov 0.9.4:** install with `cargo install cargo-llvm-cov --version 0.9.4 --locked` for local coverage reports; CI installs it separately.
- **actionlint 1.7.7:** run `mise exec actionlint@1.7.7 -- actionlint .github/workflows/check.yml` to check workflow syntax.
- **Gitleaks 8.24.3:** available via `mise exec gitleaks@8.24.3 -- gitleaks --help` for secret scanning. Scope scans/artifacts to publishable content; exclude private `local/` notes and build outputs.

Node.js, browser tooling, Podman, SQLite services and OpenBao are **not required for the current foundation**. Later deliverables will document their tooling when implemented.

## Getting started

1. Clone this repository (or your fork) with Git and enter the checkout directory.
2. Review `mise.toml` and `lefthook.yml`, then install tools, dependencies and **both Git hooks**:

   ```sh
   mise trust mise.toml
   mise install
   cargo fetch --locked
   mise exec -- lefthook install
   ```

   Hook installation is required **in every clone**; cloning or building alone does not install hooks. If existing hooks or `core.hooksPath` are configured, reconcile them first—do not force an overwrite.

3. Verify the development environment and start the server:

   ```sh
   mise exec -- python3 scripts/guardrails.py check
   cargo run --locked
   ```

Open `http://127.0.0.1:3000`; stop with Ctrl-C. This is not ready for household data or external exposure.

Pre-commit checks enforce formatting, warning-free Clippy and all Rust tests; the commit-message hook enforces scoped Conventional Commits. Hooks reject unstaged changes and non-ignored untracked files rather than silently testing a different version of the code. Stage only intended files or manually set unrelated work aside; hooks never stage or stash for you.

See [development instructions](docs/development.md) for configuration, check details, coverage and commit-message policy, and the [release tracker](docs/christmas-release.md) for progress.

## Documentation and contributing

- [Contributing](CONTRIBUTING.md) — setup, mandatory hooks, PR expectations and licensing.
- [Security policy](SECURITY.md) — project security status and vulnerability reporting.
- [Community expectations](CODE_OF_CONDUCT.md) — conduct and interim enforcement contact.
- [Hardware and hosting guide](docs/hardware.md) — compatibility reports and hosting recipes welcome via PRs.
- [Documentation index and repository layout](docs/README.md)
- [Product and architecture plan](docs/plan.md)
- [Implementation checklist](docs/christmas-release.md)
- [Project development guidelines](AGENTS.md)

Contributions should be small, tested PRs against trunk. Discuss architectural changes before implementation; unfinished behavior belongs behind release toggles. Follow the [contribution workflow](docs/development.md#contribution-workflow).

**Git hook use is mandatory for human and AI contributors. Their PRs submitted without using the repository's pre-commit and commit-msg hooks will be rejected.** Install the hooks before committing; do not disable or bypass them. Passing CI does not waive this requirement. Only GitHub Dependabot-generated commits are exempt from local hooks; they still require all CI checks and maintainer review. Use scoped Conventional Commit messages such as `feat(calendar): add today view` and a compliant PR title.

## License

OurPanel is licensed under the [MIT License](LICENSE). Third-party dependencies retain their own licenses.
