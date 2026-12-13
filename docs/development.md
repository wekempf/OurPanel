# Development

## Current foundation

OurPanel currently serves an Askama-rendered introduction at `/` and a plain-text liveness response (`ok` followed by a newline) at `/health`. HEAD requests are supported. Unsupported methods return 405; unimplemented pages return 404.

This is a development foundation, not a usable household dashboard. Calendar, whiteboard, persistence, authentication, setup, runtime release decisions and telemetry export are not implemented. Do not publish this server externally or supply household credentials/data yet. `/health` reports only HTTP process liveness, not provider connectivity or application readiness.

## Repository layout

OurPanel uses one Rust package. `Cargo.toml`, `Cargo.lock` and `rust-toolchain.toml` at the root define the package, dependency versions and toolchain.

| Path | Responsibility |
|---|---|
| `src/main.rs` | Compose the executable and manage startup and shutdown. |
| `src/lib.rs` | Expose application modules to the executable and integration tests. |
| `src/application/` | Resolve configuration and orchestrate use cases. |
| `src/adapters/` | Handle HTTP requests and the server lifecycle. |
| `src/telemetry.rs` | Define typed operation scopes. |
| `templates/` | Render HTML with Askama. |
| `tests/` | Exercise adapters and the executable. Rust unit tests live alongside their modules. |
| `scripts/` | Run contributor checks and their Python tests. |
| `.github/workflows/` | Run hosted checks. |

### Private installation notes

Optionally keep hardware, hosting, networking and validation notes in `local/installation.md`. Coding agents read this file when present; the [product plan](plan.md) defines shared requirements. A fresh clone needs no private notes.

Git ignores `/local/` but does not encrypt files or remove tracked content. Never force-add these files, include credentials or copy private details into PRs, logs or tracked documentation. Share sanitized [hardware reports](hardware.md) separately.

## Toolchain and startup

Install [rustup](https://rustup.rs/) and the platform's native Rust build prerequisites. `rust-toolchain.toml` pins **Rust 1.97.1** with rustfmt, Clippy and LLVM tools. Rustup downloads the specified components when needed. `Cargo.lock` is checked in; routine builds use `--locked`.

```sh
cargo run --locked
```

Open `http://127.0.0.1:3000`. The executable prints its actual listening address on successful startup. To select a different IP/port:

```sh
OURPANEL_LISTEN=127.0.0.1:8080 cargo run --locked
```

`OURPANEL_LISTEN` accepts a numeric socket address, including IPv6 such as `[::1]:3000`. An absent value defaults to `127.0.0.1:3000`; an empty, non-Unicode or malformed value fails startup rather than silently reverting to a default. Port `0` requests an OS-assigned port. Hostname resolution is intentionally not performed. Binding a non-loopback address is explicit and is not authorization or a production deployment configuration.

The release binary is built with `cargo build --locked --release` and runs directly as `target/release/ourpanel`. No Node runtime, database, secret manager or container stack is needed for this foundation. Linux is the current automated validation target; other platforms are not yet verified.

### Shutdown and failures

On Unix, register SIGINT and SIGTERM handlers before announcing startup. On other platforms, use Tokio's Ctrl-C handling. Shutdown stops accepting new work and gives existing requests **10 seconds** to drain. Exceeding that deadline exits unsuccessfully; process/runtime termination ends remaining connection work. Signal and startup errors also produce a nonzero exit status.

Errors remain typed through composition and are formatted only at the executable boundary. Startup failures do not echo invalid environment values. I/O failures report safe error categories (such as address-in-use or permission-denied), not raw underlying error messages. Console diagnostics remain independent of telemetry.

There are no application background jobs in this foundation. Job supervision, cancellation of integrations, blocking work and broader error policies will be designed with the operations that need them.

## Typed telemetry

`Telemetry::default()` runs work without recording or exporting data. `Telemetry::from_providers` accepts caller-owned OpenTelemetry SDK providers for isolated recording. The executable uses the no-op default until D01b; no collector, background exporter or extra configuration is required.

- `ourpanel.startup` starts before reading listener configuration and ends when the listener, shutdown handling and router are ready, or on startup failure. Serving and shutdown are outside this interval.
- `ourpanel.http.request` measures router processing through response creation, not body transfer. Only 5xx responses count as server failures. Paths, queries, headers, input values and error text are not telemetry fields.
- Each operation uses a span and correlated `ourpanel.operation.start` and `ourpanel.operation.end` logs with matching wall-clock timestamps. The end log includes monotonic elapsed seconds (`duration_s`). The `ourpanel.operation.duration` histogram uses seconds (`s`) and only `operation` and `outcome` labels.
- Start and success are informational, failure is an error, and dropping pending work records a cancellation warning. Context is attached per poll, not across suspension. Independently spawned tasks must explicitly propagate their parent context.

## Checks

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked

# Isolated unit tests, including in-memory telemetry; no environment mutation, sockets or services.
cargo test --locked --lib

# Separate adapter tests: in-memory HTTP, loopback servers, child processes.
cargo test --locked --test http --test server --test startup

# Both groups, including any binary unit targets.
cargo test --locked --all-targets
```

Once the pinned toolchain and locked dependencies have been downloaded, add `--offline` to Cargo build/test commands to avoid registry access. Initial toolchain/dependency acquisition is separate from test execution; no tests need iCloud, production credentials or developer infrastructure.

HTTP tests exercise the actual Axum router and Askama rendering in memory. Server tests use ephemeral loopback ports, synthetic handlers, explicit readiness/completion signals and bounded deadlines. Executable tests provide child-local environment values; they never mutate the test runner's global environment. Unix process-signal tests also require the system `kill` command. No browser toolchain is selected or installed by these checks.

## Coverage

Install the pinned reporting tool:

```sh
cargo install cargo-llvm-cov --version 0.9.4 --locked
```

Generate a local report:

```sh
mkdir -p target/coverage
cargo llvm-cov --locked --all-targets --ignore-filename-regex '(^|/)tests/' --lcov --output-path target/coverage/lcov.info
cargo llvm-cov report --ignore-filename-regex '(^|/)tests/' --summary-only
# Optional browsable report from the same captured run:
cargo llvm-cov report --ignore-filename-regex '(^|/)tests/' --html
```

Coverage includes executable/library code, including startup and shutdown, but excludes integration-test source files from the report. There is no coverage percentage gate. Inspect missed behavior rather than adding contrived tests for a number. Build/coverage outputs are ignored by Git; do not attach artifacts produced with private data.

The initial Linux baseline has 4 pure unit tests and 13 adapter/process tests. Its line coverage is **83.21%**. The warm `cargo test --locked --offline --lib --quiet` command took a median **0.1068 seconds** over five runs on the development machine (range 0.0969–0.1114 seconds), including Cargo overhead; the unit harness reported under 0.01 seconds. These are measurements, not performance gates. Remaining coverage primarily concerns error formatting/source plumbing and difficult-to-trigger OS/server failures. No artificial failure injection was added solely to cover those lines.

## GitHub Actions

`.github/workflows/check.yml` defines build/lint/test, commit-policy/hook-test and coverage jobs on GitHub-hosted Ubuntu 24.04 runners. It runs on pull requests (including title edits), pushes to `main`/`feature/**`, and manual dispatch. The build job fetches locked dependencies, then runs the same offline check script as pre-commit.

- The toolchain and coverage-tool versions are pinned; actions use commit SHAs.
- Checkout does not retain Git credentials. Workflow permissions are limited to repository-content reads; no deployment credentials or homelab runners are used.
- Coverage is retained as a GitHub artifact for seven days, not sent to an external telemetry service.
- No image publishing, deployment, credentials, personal configuration or privileged PR jobs are involved.

Local checks verify the commands and workflow syntax. A hosted workflow run must still be observed after publication; local success does not claim GitHub execution.

## Contribution workflow

Start with [CONTRIBUTING.md](../CONTRIBUTING.md) for PR expectations, licensing and community/security reporting links.

Use short-lived `feature/<description>` branches and Conventional Commits such as `feat(foundation): add runnable server`. Keep changes reviewable. See the [README prerequisites and getting-started guide](../README.md#required-tooling) before contributing.

**Use of the repository's pre-commit and commit-msg hooks is mandatory for human and AI contributors. Their PRs submitted without using these hooks will be rejected, even if CI passes.** Only GitHub Dependabot-generated commits are exempt from local hook execution; they must still pass every CI check and message rule and receive maintainer review. Install the hooks in every clone before committing, resolve failures, and do not disable or bypass checks. If hook installation or execution fails, resolve the tooling problem before submitting a PR.

### Install development guardrails

Requires Git, Python 3.10+ (standard library only), [mise](https://mise.jdx.dev/) and the pinned Rust toolchain. Linux is the verified hook-test platform. `mise.toml` pins Lefthook 2.3.2 and cocogitto 7.0.0; these are development tools, not application runtime dependencies. Review the configuration before trusting it.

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
2. Run fast pure message-policy tests.
3. Check formatting, run Clippy on all targets with warnings denied, then run all Rust unit and adapter tests.
4. Check index/working-tree agreement again.

Cargo checks run sequentially to avoid build-lock contention. They are offline and locked; dependency acquisition is a separate explicit step. `Cargo.toml` forbids first-party unsafe code and denies `dbg!`, `todo!` and `unimplemented!`. Hooks never format, stage, stash or download dependencies automatically. They fail with guidance rather than changing the proposed commit.

The conservative staging rule rejects unrelated unstaged changes too: otherwise an unstaged module or untracked template could make a broken staged commit pass. Stage only intended files or manually set unrelated work aside. Ignored files must not be required source inputs; build caches remain ignored. This is not an isolated index build or a defense against concurrent edits—do not edit files during a commit. CI validates the committed checkout independently.

Run checks during development without the clean-index requirement:

```sh
mise exec -- python3 scripts/guardrails.py check
# Tooling integration tests use disposable Git repositories, never this history:
mise exec -- python3 -m unittest discover -s scripts/tests -v
```

Warm shared checks measured 1.06–1.15 seconds over three local runs (median 1.13 seconds), including all 17 Rust tests. This excludes Git/Lefthook dispatch and index inspection; cold compilation is slower. The 12 tooling tests took about 5.4 seconds. Hook integration tests use real Git/Lefthook/cocogitto with a recording Cargo stub to verify orchestration and failures; the shared check command separately verifies real Cargo behavior.

### Commit-message policy

`commit-msg` and CI share `scripts/guardrails.py`: project shape checks followed by `cog verify --file`. No version/release automation is enabled.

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

CI validates every new commit in the PR base-to-head range, including merge commits, and the PR title for squash-merge readiness. Pushes validate their before-to-after range; new branches use their merge base with `origin/main` so historical commits are not retroactively rejected. Manual dispatch validates HEAD. Event text is read from GitHub's JSON payload, never interpolated into shell commands. A squash merge must retain the validated PR title as its summary; other merge methods must also preserve compliant messages.

CI verifies committed code and messages, but cannot prove that local hooks ran; mandatory hook use is also a contribution policy. Hooks can technically be bypassed and repository scripts can be changed.

### Hosted repository protection and dependency updates

GitHub `main` protection is configured to require PRs, resolved review conversations, an up-to-date branch and these checks from the GitHub Actions app:

- **Build, lint and test**
- **Commit policy and hook tests**
- **Coverage report (no percentage gate)**

Protection applies to administrators; force pushes and branch deletion are disabled. Linear history is required. Squash and rebase merges are available; merge commits are disabled. Squash summaries default to the validated PR title. Maintainer review remains contribution policy; a second-person approval is not enforced while the repository has only one collaborator. No Dependabot status-check or branch-protection bypass is configured.

These settings were applied through GitHub administration, not local hook installation. The workflow is published in [PR #2](https://github.com/wekempf/OurPanel/pull/2); push and PR events created the expected named checks, but hosted jobs were blocked before execution. Required checks remain unsatisfied until jobs can run successfully. Do not weaken protection to merge unverified changes.

`.github/dependabot.yml` schedules weekly Cargo and GitHub Actions updates, limited to five open version-update PRs per ecosystem, with the `chore(deps)` message prefix. It takes effect on the default branch. Dependabot alerts and security updates are enabled in GitHub; they still depend on GitHub's dependency graph and advisory coverage. No automatic merging is enabled by this configuration. Review dependency changes and correct any generated messages that exceed the project's 72-character limit.

Mise pins, the Rust toolchain, the coverage-tool command pin and third-party license obligations need separate review; Dependabot does not cover them all. Private vulnerability reporting is enabled; the dedicated reporting email remains TBD.

See [AGENTS.md](../AGENTS.md) for development policy and the [release tracker](christmas-release.md) for current acceptance evidence and unresolved decisions.
