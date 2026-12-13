# OurPanel

OurPanel is a self-hosted family dashboard project for a wall-mounted touchscreen. The first release will bring together a read-only family iCloud calendar and one shared, persistent whiteboard, with a portrait-optimized layout.

**Today, only the development foundation runs:** a Rust server with an introduction page and a health endpoint. Calendar, whiteboard, persistence, authentication and first-run setup are not implemented. Do not expose this server publicly or supply household credentials or private data.

The instructions below are for local development, not a household installation. Follow the [release tracker](docs/christmas-release.md) for progress.

## Required tooling

Linux is the locally verified development platform; other platforms are not yet verified. Install these prerequisites and make their commands available on `PATH`:

| Prerequisite | What to install |
|---|---|
| [Git](https://git-scm.com/downloads) | Install through your OS package manager to clone the repository and contribute. |
| Native build tools | A C compiler/linker and platform development libraries. On Ubuntu, use `build-essential`. |
| [rustup](https://rustup.rs/) | Follow the official installer to get `rustup` and `cargo`. [`rust-toolchain.toml`](rust-toolchain.toml) selects Rust 1.97.1, rustfmt, Clippy and LLVM tools; rustup downloads them on demand. |
| [Python 3.10+](https://www.python.org/downloads/) | Install `python3` through your OS package manager. Developer checks use only the standard library—no pip packages or virtual environment. |
| [mise](https://mise.jdx.dev/getting-started.html) | Follow the installation instructions. Keep `mise` on `PATH` when running Git, including from an editor. |
| POSIX shell and `kill` executable | Required by hooks and Unix process tests. Usually included with the OS; Ubuntu supplies `sh` through `dash` and `kill` through `procps`. |

On Ubuntu, install the OS packages first:

```sh
sudo apt update
sudo apt install git build-essential python3 curl ca-certificates dash procps
```

Then install **rustup and mise** using the links above. `curl` and CA certificates support HTTPS installer downloads.

The setup below uses mise to install pinned versions of **Lefthook** (Git hooks) and **cocogitto** (Conventional Commit validation). You do not need to install them separately. Initial tool and dependency downloads require network access; subsequent checks can run offline.

Node.js, browser tooling, Podman, a database service and OpenBao are **not needed for the current foundation**.

## Getting started

### 1. Clone the repository

```sh
git clone https://github.com/wekempf/OurPanel.git
cd OurPanel
```

Use your fork's URL instead if you plan to contribute through a fork.

### 2. Install development tools and hooks

Review [`mise.toml`](mise.toml) and [`lefthook.yml`](lefthook.yml), then run from the repository root:

```sh
mise trust mise.toml
mise install
cargo fetch --locked
mise exec -- lefthook install
```

Install both hooks **in every clone before committing**. Cloning or building does not install them. If you already use Git hooks or `core.hooksPath`, reconcile that setup first; do not force an overwrite.

### 3. Run checks and start the server

```sh
mise exec -- python3 scripts/guardrails.py check
cargo run --locked
```

Open **http://127.0.0.1:3000** to see the introduction page. `/health` returns `ok`; it reports process liveness, not application readiness. Stop the server with **Ctrl-C**.

The shared check command runs formatting checks, Clippy with warnings denied, and all Rust tests. The pre-commit hook runs these checks too, but also requires the index and working tree to match, with no non-ignored untracked files. Stage only intended changes or manually set unrelated work aside; hooks never stage or stash for you. The commit-message hook checks scoped Conventional Commits.

See the [development guide](docs/development.md) for listener configuration, shutdown behavior and individual test commands.

## Optional developer tools

These tools are not required to start the application or run the commit hooks:

| Tool | Purpose and command |
|---|---|
| cargo-llvm-cov 0.9.4 | Local coverage reports. Install with `cargo install cargo-llvm-cov --version 0.9.4 --locked`, then follow the [coverage instructions](docs/development.md#coverage). CI installs it separately. |
| actionlint 1.7.7 | Workflow syntax checks: `mise exec actionlint@1.7.7 -- actionlint .github/workflows/check.yml`. |
| Gitleaks 8.24.3 | Secret scanning. Start with `mise exec gitleaks@8.24.3 -- gitleaks --help`; scan publishable content only, excluding private `local/` notes and build outputs. |

## Contributing and getting help

Read [CONTRIBUTING.md](CONTRIBUTING.md) before starting work. Keep PRs focused and tested, discuss architectural changes first, and follow the [development guidelines](AGENTS.md). Use scoped Conventional Commit messages and PR titles, such as `fix(http): handle invalid requests`.

**Human and AI contributors must use the repository's pre-commit and commit-msg hooks. PRs submitted without using them will be rejected, even if CI passes.** Only GitHub Dependabot-generated commits are exempt from local hooks; all CI checks, message rules and maintainer review still apply.

- **Bugs, ideas and compatibility reports:** use the [issue forms](https://github.com/wekempf/OurPanel/issues/new/choose). Include synthetic reproductions and redact private data.
- **Security vulnerabilities:** follow [SECURITY.md](SECURITY.md) and report privately, not in public issues.
- **Community conduct:** see the [community expectations and contact guidance](CODE_OF_CONDUCT.md).

## Further reading

The current server uses Tokio, Axum and Askama. Storage, browser interactions, deployment and observability remain planned; the documents below distinguish those decisions from implemented behavior.

- [Development guide](docs/development.md) — configuration, checks, coverage and CI.
- [Product and architecture plan](docs/plan.md) — scope, design and planned capabilities.
- [Release tracker](docs/christmas-release.md) — deliverables and verification evidence.
- [Hardware and hosting guide](docs/hardware.md) — requirements and community compatibility reports, not blanket support claims.
- [Documentation index](docs/README.md) — repository layout and detailed documentation.

## License

OurPanel is licensed under the [MIT License](LICENSE). Third-party dependencies retain their own licenses.
