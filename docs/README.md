# Documentation

## Current documents

- [Contributing](../CONTRIBUTING.md): contributor setup, mandatory hooks and PR expectations.
- [Security policy](../SECURITY.md): security status and vulnerability-reporting guidance.
- [Community expectations](../CODE_OF_CONDUCT.md): conduct, reporting and interim enforcement contact.
- [Release tracker](christmas-release.md): active deliverables, dependencies, approval gates, acceptance checks and completion evidence.
- [Product plan](plan.md): current requirements, architecture and planned behavior.
- [Development](development.md): runnable foundation, startup configuration, tests, coverage and CI.
- [Hardware and hosting guide](hardware.md): community-contributed display configurations, hosting recipes, compatibility status and PR report template.
- [Development guidelines](../AGENTS.md): conventions for contributors and coding agents.

Detailed architecture, setup, operations and testing documentation belongs under `docs/` as it is implemented. Keep the root README a short introduction and navigation aid. Document the implementation plan and current behavior, not conversation history or rejected alternatives. Track unresolved implementation details explicitly without presenting them as selected designs.

## Private installation context

Optionally maintain `local/installation.md` for installation-specific hardware, hosting, networking and validation notes. `/local/` is ignored by Git. Coding agents read these notes when relevant, but shared project requirements remain in the tracked plan. A fresh clone does not need local notes to contribute.

Never commit or force-add these files, and do not copy private details into PRs, logs or tracked documentation. Keep actual credentials out of the notes. Gitignore only prevents ordinary staging; it does not encrypt files or remove anything already committed. Contribute sanitized hardware/hosting reports separately and deliberately.

## Repository layout

The project uses one conventional Cargo package. The foundation implements executable composition, startup configuration, typed telemetry and HTTP/server adapters. Add domain modules and other directories when their deliverables require them rather than creating empty scaffolding. The layout below includes both implemented and future paths.

```text
README.md                  Brief introduction, status and documentation links
AGENTS.md                  Development and agent instructions
CONTRIBUTING.md            Contributor entry point and PR requirements
SECURITY.md                Security status and vulnerability reporting
CODE_OF_CONDUCT.md         Community expectations and enforcement
LICENSE                    MIT project license
Cargo.toml                 Package and dependencies
Cargo.lock                 Reproducible application dependencies
rust-toolchain.toml         Pinned compiler and check/coverage components
src/
  main.rs                  Executable entry point / composition
  lib.rs                   Application modules exposed for testing where useful
  domain/                  Future pure product-domain types and functions
  application/             Use cases and effect orchestration
  adapters/                HTTP, storage and external-service implementations
  telemetry.rs             Typed operation scopes (tests under telemetry/)
templates/                 Askama templates
# Additional implementation directories, when needed:
web/                       Handwritten TypeScript and client styles/assets
static/                    Served assets; generated/vendor policy to be agreed
tests/                     Rust integration tests and synthetic fixtures
e2e/                       Browser integration tests
docs/                      Detailed documentation and planning
deploy/                    Deployment examples
.github/workflows/         GitHub Actions
.pi/                       Project skills and prompt commands
```

Directory names and frontend tooling can be refined before those deliverables. Unit tests normally live alongside the Rust modules they test; network/filesystem/browser integration tests remain separate. Adapter-specific migrations should live with the chosen adapter or in a clearly scoped migrations directory once the storage library is selected.

This layout does not choose a TypeScript compiler/bundler, database crate, migration framework or deployment automation policy. Those remain tracked decisions. Do not commit private configuration, runtime data, credentials or secret-manager data into these directories.
