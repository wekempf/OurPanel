# Contributing to OurPanel

Small, focused contributions are welcome. OurPanel is an early development project, not a production-ready household dashboard. Read the [README](README.md), [product plan](docs/plan.md), [release tracker](docs/christmas-release.md) and [development guidelines](AGENTS.md) before implementation. Discuss architecture or scope changes before choosing an approach.

## Set up your checkout

Install the host prerequisites in the [README](README.md#required-tooling), clone the repository or your fork, and enter the checkout. Podman is only needed for the development stack. Review `mise.toml` and `lefthook.yml`, then run:

```sh
mise trust mise.toml
mise install
cargo fetch --locked
mise exec -- lefthook install
mise run check
```

Hook installation is required in every clone. Keep mise on PATH. If existing hooks or `core.hooksPath` conflict, resolve the conflict rather than force-overwriting them. See the [development guide](docs/development.md#contribution-workflow) for details.

**Human and AI contributors must use both the repository's pre-commit and commit-msg hooks. Their PRs submitted without using them will be rejected, even if CI passes.** Do not disable hooks, skip commands or weaken checks to submit a change. Report setup problems without bypassing the policy. CI checks committed code and messages but cannot prove local hook use.

The pre-commit hook requires the index and working tree to match, with no non-ignored untracked files. Stage only intended changes or manually set unrelated work aside. Hooks do not format, stage or stash files automatically. The only exception is for GitHub Dependabot-generated commits, which are created without local Git hooks. Dependabot PRs must still pass all CI checks and commit-message rules and receive maintainer review before merging. This exception does not extend to AI agents or other automation. Dependency-update failures must be fixed, not waived; generated titles/messages that exceed policy limits must be corrected.

## Prepare a pull request

- Use a short-lived `feature/<description>` branch targeting `main`.
- Keep the change independently reviewable, runnable and tested. Do not mix unrelated cleanup into a feature or fix.
- Use scoped Conventional Commits and a compliant PR title, for example `fix(calendar): preserve cached events`. Use a lowercase type and scope, an imperative description, and a summary no longer than 72 characters. The [message policy](docs/development.md#commit-message-policy) also covers merges and reverts.
- Explain the change, its motivation, user-visible effects and actual verification performed. State limitations honestly; do not claim tests or device compatibility that have not been verified.
- Update relevant documentation and tracker evidence. Gate unfinished behavior at server/action/job boundaries, not only in navigation; a toggle is not authorization.
- Add meaningful tests. Unit tests must not depend on external services, credentials or developer infrastructure. Keep adapter/browser checks isolated and use synthetic data.
- Keep secrets, private installation notes and household data out of changes and artifacts. Review staged paths and contents; ignore rules are not a security boundary.
- Resolve review feedback and keep required checks passing before merge. Maintainers may reject unsafe, out-of-scope, unverified or insufficiently explained contributions.

AI-assisted contributions have the same requirements as any other contribution. The contributor remains responsible for understanding the code, verifying its behavior, respecting licenses and reviewing generated output. Passing tools alone does not establish correctness.

## Issues, security and community conduct

For ordinary bugs, include the commit, environment, expected behavior and a minimal synthetic reproduction. For hardware reports, follow the [hardware guide](docs/hardware.md) and distinguish tested behavior from assumptions.

Report vulnerabilities through the [security policy](SECURITY.md), not public issues. Follow the [community expectations](CODE_OF_CONDUCT.md) in issues, PRs, reviews and other project spaces.

## Licensing

Contributions must be material you have the right to submit and are contributed under the project's [MIT License](LICENSE). Preserve third-party copyright and license notices; do not assume generated or copied material is free of licensing obligations.
