# OurPanel development guidelines

## Planning and scope
- Read `docs/plan.md` before implementation. It defines the current product and architecture.
- When present, also read `local/installation.md` before planning or implementation to understand installation-specific context. `/local/` is Git-ignored private context; its absence is normal for other contributors. Treat it as installation preferences, not shared requirements or approval to change architecture. Never stage it (including force-add), publish it, or copy private details into tracked files, PRs, logs or test artifacts. Keep credentials out of these notes.
- Use `docs/christmas-release.md` as the implementation tracker. Check dependencies and decision gates before starting. Update status, acceptance checkboxes and verification/PR evidence as work proceeds; mark complete only after acceptance checks pass.
- Obtain approval before choosing or changing architecture. Open implementation questions are not permission to select an approach silently.
- Use trunk-based development with short-lived PR branches. Name feature branches `feature/<description>`. Keep trunk buildable and deployable; gate unfinished behavior with runtime release toggles.
- Use Conventional Commits with a required lowercase type and scope, an imperative description, and a summary no longer than 72 characters. Scope syntax is `[a-z][a-z0-9-]*`; cocogitto validates standard types. Merge/revert commits follow the same format; fixup/squash/amend prefixes are not accepted. Imperative wording remains a review responsibility.
- At the start of each coding session, verify that this clone's active `pre-commit` and `commit-msg` hooks are executable and invoke Lefthook; do not assume a previous session or clone installed them. Inspect `core.hooksPath` and the active hook files, not just `lefthook.yml`. If hooks are missing, announce the setup action and run `mise exec -- lefthook install` using the prerequisites in `README.md`. Do not force-overwrite conflicting hooks or reset `core.hooksPath`; stop and ask for resolution. If installation or verification fails, report the blocker before implementation or committing.
- Ensure both hooks remain installed before any authorized commit, as documented in `README.md` and `docs/development.md`. Hook use is mandatory for human and AI contributors; their PRs submitted without using the hooks will be rejected even if CI passes. Only GitHub Dependabot-generated commits are exempt from local hook execution; all CI checks, message rules and maintainer review still apply. This exception never authorizes an agent to skip hooks. Do not bypass checks, automatically stage/stash files, or silently change Git configuration. Pre-commit requires the index and working tree to match with no non-ignored untracked files; set unrelated work aside manually. CI repeats the shared checks and validates new commit messages and PR titles.
- Keep Cargo lint policy in `Cargo.toml`; first-party unsafe code, `dbg!`, `todo!` and `unimplemented!` are prohibited. Do not weaken checks or add lint allowances merely to make a change pass.
- Keep deliverables independently reviewable, runnable and tested. Split work when scope grows rather than adding unrelated changes to a PR.
- Do not create commits, branches, tags, pushes or PRs without the applicable authorization.
- After pushing changes that address PR feedback, reply in each original review thread. Summarize what changed, reference the relevant commit and report verification or remaining limitations. If a suggestion was not applied, explain why. Leave resolution to the reviewer unless explicitly asked to resolve threads.
- Initial release: in-home Today/read-only iCloud calendar and one shared persistent whiteboard, including setup, protected connection settings and operational readiness. Portrait is required for Christmas. Build responsively from the first content pages; complete and verify landscape for Christmas if time permits. Never lock orientation or treat viewport size as a device identity.

## Branding and documentation
- Project name: **OurPanel**; use `ourpanel` for technical identifiers.
- Leave the working directory unchanged unless a rename is explicitly requested.
- Keep `README.md` lightweight: purpose, honest status, concise getting-started guidance, contribution/documentation links and license status.
- Put detailed architecture, planning, setup, operations and testing documentation under `docs/`. Keep `AGENTS.md` at the root and `.pi/` resources in their standard locations.
- Write documentation as a project specification: describe current decisions, planned deliverables and explicit unresolved implementation questions. Do not narrate conversations, describe requester preferences as conversation summaries, or retain rejected alternatives, naming searches, shopping history or superseded proposals.
- Do not archive removed conversation history elsewhere in the repository. Update affected sections in place so there is one current plan.
- Keep explicitly contributed device configurations and hosting recipes in the community-maintained `docs/hardware.md` (or linked reports under `docs/hardware/`), not the product plan. Personal installation targets belong in ignored local notes until deliberately shared. Invite focused PR contributions and distinguish planned, partially tested, verified and known-issue reports. Never describe an untested device/platform as supported merely because it is listed.
- The product plan contains basic hardware/hosting requirements and links to the guide. Support deployment portability across suitable hosts, including NAS/container environments; reference tooling is not a mandatory infrastructure model.
- Use generic deployment examples. Keep personal deployment choices in ignored `local/installation.md` or separately maintained private notes, not tracked documentation. Keep personal domains, private configuration and secrets out of Git history. Ignore rules are not a security boundary; inspect staged paths/content before publishing.
- Update links when files move. Do not claim implemented capabilities or assign a project license without approval.

## Layout and stack
- Use one conventional Rust package: Cargo manifest/lockfile at the root, code under `src/`, Rust integration tests under `tests/`, and browser/deployment resources as needed. See the [repository layout](docs/development.md#repository-layout).
- Do not create empty speculative scaffolding.
- Stack: Tokio, Axum, Askama, SQLite by default, HTMX and small handwritten TypeScript modules compiled to browser JavaScript.
- Pin external development tools in `mise.toml` and use `mise run` or `mise exec` locally and in CI, even if the host already has those tools. Keep Rust components in `rust-toolchain.toml`, libraries in the package manifest and lockfile, and container images pinned by digest. Avoid global tool installations.
- List dependencies in `README.md`, separating genuine host/bootstrap requirements from project-managed tools, libraries and optional stack images. Keep versions and instructions aligned with the manifests. Never require Podman to run the bare server or unit tests.
- Keep runtime assets local and lean. Development tooling does not imply a production Node runtime.
- Keep theme identity, day/night selection, viewport orientation, available space and input capabilities independent. Use CSS media queries for viewport changes and container queries where components depend on local space. Prefer shared semantic markup over separate orientation-specific pages. Default navigation belongs at the bottom in portrait and on the left in landscape.
- Check UI changes with realistic content in both orientations, including narrow and short viewports. Resize without reloading; preserve page state, keyboard focus, unfinished work and logical drawing coordinates. Test touch and keyboard operation without assuming a touch device lacks a mouse.
- First-party features run in process; optional out-of-process integrations follow later.

## Interaction design
- Use pages instead of dialogs, especially on phones. A page may be reachable only from the action that opens it; it does not need a separate navigation entry.
- Put **Back** in the upper-right corner of each page that replaces a dialog. Return to the previous page, not always Today. Restore the user's context, including the selected view, scroll position and focus. Back navigates; it does not undo changes.
- Prefer immediate persistence for independent, valid changes. When related fields must be validated or published together, use a visually bounded editing island for the smallest meaningful unit. Never make a single Save publish unrelated changes. Keep security, sharing and external operations deliberate.
- Show saved values read-only with a prominent **Edit** action. **Add** starts an unsaved draft. While editing, provide a prominent local **Save** and a quieter, accessible **Revert** control. Save returns to the persisted read-only state; Revert restores saved values or removes a new draft without writing. Keep Revert visually and behaviorally distinct from Back. Preserve drafts across navigation where possible and guard against accidental loss.
- Make failures visible in the affected island and retain input for correction or retry. Never automatically replay an uncertain external write.
- Use confirmation dialogs sparingly and only for destructive changes that cannot be undone. Prefer undo or restore when possible. Use the shared confirmation (bottom sheet on small screens, compact centered dialog otherwise), name the action and its scope, and make Cancel the safe default.

## Domain and application design
- Separate domain, application and adapter modules. Keep HTTP/SQL/provider-specific types out of domain APIs.
- Follow dependency rejection: domain functions receive already-fetched values and return results/decisions. Application orchestration performs effects through adapters. Do not inject service clients, telemetry objects or configuration readers into domain objects.
- Closures may compose functions or capture immutable values; hiding an effectful lookup inside a closure does not remove the dependency.
- Keep illegal states unrepresentable: structs represent combinations, enums represent alternatives, and variants carry the data required by their state. Use constrained newtypes and validated constructors where they establish meaningful invariants.
- Preserve invariants through parsing/deserialization. Model state transitions explicitly rather than using contradictory flags or unrelated optional fields.
- Reference: Scott Wlaschin's [designing with types](https://fsharpforfunandprofit.com/posts/designing-with-types-making-illegal-states-unrepresentable/). Prefer straightforward enums/functions to unnecessary type machinery.
- Use typed `Result` errors with structured data. Compose errors through operation-specific sum enums/conversions. Format text at presentation/telemetry boundaries; never branch on error messages.
- Keep failure diagnostics actionable without exposing private input: include safe error categories (for example `io::ErrorKind`) rather than discarding the cause or blindly printing raw error chains. Test representative failure diagnostics at the executable/adapter boundary.
- Avoid speculative abstractions beyond useful ports/adapters. Introduce reusable patterns when concrete operations justify them.

## Release toggles
- Runtime release decisions are distinct from application settings, authentication and health. Toggle storage/provider and reload policy require a decision before implementation.
- Centralize keys/defaults; resolve decisions at application boundaries and pass feature-specific values to functions that need them. Pure behavior tests pass those values directly without a provider.
- Prefer distinct decision types to interchangeable booleans. Model parent/subfeature behavior and genuinely invalid combinations explicitly.
- Preserve one coherent decision snapshot per operation. Do not accidentally freeze reloadable settings in startup closures.
- Gate routes/actions and relevant background work as well as navigation. A release toggle is never authorization.
- Test enabled/disabled behavior and meaningful interactions without an exhaustive combinatorial matrix.
- Track purpose, default and removal condition; remove completed release toggles and dead paths. Keep data migrations compatible independently of flag state.

## Persistence and configuration
- SQLite is the default behind use-case ports. Each backend owns its schema/migrations and preserves required atomicity/concurrency guarantees.
- Application settings have one async-safe, UI-writable source of truth; release policy may have its own authoritative provider.
- First-run initialization uses a bootstrap-only browser UI; the server remains headless. Define minimal startup defaults and bootstrap connectivity explicitly.
- Claim initialization atomically and persist completion. Recommend setup before external exposure, document first-claim risk, and never reopen setup because a dependency is unavailable.
- Avoid holding locks/transactions across network awaits. Bound blocking/CPU-heavy adapter work and keep saved-state ordering explicit.
- Version migrations, document rollback compatibility, and test backup/restore of persistent state and required secret-manager configuration.

## Resilience and observability
- Provide reusable retries and circuit breakers at external-operation boundaries. Evaluate maintained components before building abstractions.
- Bound attempts, total time and concurrency; propagate cancellation; classify transient versus terminal failures explicitly. Retrying writes requires idempotency or another documented safety guarantee.
- Define breaker scope, half-open behavior and policy ordering; avoid multiplied retries across layers.
- Track background tasks and implement bounded shutdown. Domain code remains synchronous and pure where possible.
- Use OpenTelemetry logs/traces/metrics through a central strongly typed module. Keep event names, attributes, units and outcome policy centralized.
- Instrument operation boundaries, not every pure helper. Async scopes must propagate context correctly; do not hold entered tracing guards across `.await` or treat guard drop as successful completion.
- Keep queues/retries/flush bounded. Sink failures must not block ordinary application behavior indefinitely.
- Exclude secrets/private payloads and uncontrolled high-cardinality labels. Use isolated no-op/in-memory telemetry in unit tests.

## Testing
- Unit tests must be very fast both individually and as a complete suite. Keep the full unit suite fast enough to run after every small change without interrupting development. Even small delays accumulate across many tests and repeated runs. Review individual timings and total suite runtime for slowdowns; fix costly setup or unnecessary work rather than relying on a fixed time threshold.
- Aim for 100% meaningful coverage without extraordinary measures; there is no hard percentage gate. Lower coverage can be appropriate for integration-heavy code. Do not add artificial tests to inflate metrics.
- Unit tests MUST be isolated from all external services: no real iCloud, network services, production credentials or developer infrastructure. Supply deterministic inputs/time where needed.
- During development, run relevant fast, isolated unit tests. Keep pre-commit fast (`mise run check`): formatting, lint and unit checks only. Do not run integration or acceptance suites during routine development. Defer them to CI or run once just before pushing and opening a PR. Avoid repeated coverage runs. Exceptions are explicit requests, targeted failure diagnosis or narrowly necessary verification while developing a test. Report what was actually run and what was deferred.
- Keep integration tests separate. Use temporary resources and local fake servers for adapter tests. Automated acceptance tests use Playwright Test with playwright-bdd against the loopback Rust fixture. Use Playwright CLI instead for exploratory testing. Browser installation and execution must not be required by pre-commit.
- Keep the acceptance suite small. Add a scenario only to demonstrate a distinct user-visible requirement or reproduce a reported bug that needs end-to-end regression protection. Prefer a faster unit or integration test when it would catch the same regression. Leave systematic boundary and corner-case exploration (including ZOMBIE) to unit tests. Each `Examples` row runs as a separate test: choose representative cases, not every combination.
- Treat `acceptance/features/*.feature` as executable specifications. Write Gherkin in user language, organized by capability. Reuse the [step vocabulary](docs/acceptance.md#step-vocabulary) and keep it current. Use outlines for examples of the same behavior. Keep selectors, URLs, timing and other mechanics in TypeScript, not scenarios. Never use real data or credentials in fixtures, screenshots, traces or reports.
- Default test runs require no production credentials. Live-provider verification is explicit and opt-in.
- Keep tests independent of order, parallel execution and previous runs. Use owned resources and Rust's automatic cleanup where possible. Wait for signals rather than arbitrary sleeps.

### Test design
- Use ZOMBIE (Zero, One, Many, Boundary conditions, Interface definition, Exceptional behavior) to identify meaningful unit test cases. Apply the relevant categories, not a mandatory checklist for every function.
- Keep tests as short as possible without hiding intent. There is no line limit. A long test is a reason to look for several simpler tests, not to obscure relevant setup. Some scenarios genuinely require extensive arrangement.
- Write tests as executable examples. Put unit tests alongside the code in `#[cfg(test)]` modules. Use the module path and a descriptive `snake_case` name to identify the operation, condition and expected behavior in test reports.
- Follow Arrange–Act–Assert by default. Separate the phases with blank lines, not comments. Use precise names and explanatory local variables so the test reads without commentary. Reserve comments for rare cases where a surprising choice needs a reason.
- Express one logical assertion per test. Shared setup and action do not justify combining independent claims. Prefer one literal assertion with clear diagnostics. For several observations of one result, use a meaningful value comparison or [compound assertion](docs/development.md#compound-assertions) that reports every mismatch. Never obscure failures with a boolean chain. A few ordinary assertions are fine when grouping would hurt clarity.
- For async and lifecycle tests, capture intermediate observations during Act and assert them together at the end. Verify an intermediate state in place only when deferring it would make the interaction unsafe or harder to understand.
- Keep the relevant setup, inputs, relationships and expected result visible in the test itself, even when repeated. Prefer duplication to shared fixtures, builders or helpers that require reading another function to understand the scenario. Do not reproduce the production algorithm to compute the expected result.
- Assert observable outcomes, including boundaries and specific failure variants, not implementation details, incidental ordering or unrelated fields. Prefer `assert_eq!` for useful value differences and `matches!` for typed patterns. Add safe failure context when the assertion alone would not explain what broke.

### Incidental test data
- Always use randomly generated data for values that cannot affect the outcome. Generate incidental data in a single call where possible; do not substitute fixed placeholders or defaults. Explicit values should signal what matters. For example, when testing event ordering, specify the timestamps and expected order inline and generate random titles.
- Use an existing dev-only crate such as [`fake`](https://docs.rs/fake/), not a project-specific generator. Constrain generated values to preserve invariants and ensure every possible sample yields the same verdict. Make significant relationships explicit; never rely on chance for uniqueness, ordering or boundary coverage.

### Exploration
- AI exploration is adaptive, time-boxed play, not a fixed checklist. `.pi/skills/explore/SKILL.md` and `.pi/prompts/explore.md` provide `/explore <focus and duration>`; CLI/runtime validation is tracked separately.
- Report actual exploration duration and reproducible findings. Do not fix code or write regression tests during exploration unless asked.

## Deployment and security
- Reference tooling: Podman OCI containers with Quadlet/systemd; hosting recipes belong in `docs/hardware.md`. Keep application behavior independent of the hypervisor/NAS/runtime. Provide mise + Podman Compose development tasks with an explicit external Compose provider, readiness, logs and safe teardown.
- Preserve ordinary executable deployment and configurable standard OTLP destinations. Containers/backends are not prerequisites for unit tests.
- Development observability uses Aspire Dashboard; production telemetry is self-hosted. Confirm versions, resource budgets, persistence and retention before deployment.
- GitHub Actions builds/verifies changes. Keep untrusted PR execution separate from privileged/homelab deployment; publication and deployment policy require approval.
- Use OpenBao through a narrow secret-store adapter, in a separate container. Document both existing-manager and fresh-instance onboarding, scoped identity, initialization/unseal, backup and restart behavior. Do not retain root tokens or implement custom crypto/vault storage.
- Support multiple labeled, individually revocable passkeys. Choose WebAuthn library, per-installation RP ID/origins and kiosk/session policy before implementation. Never hardcode a personal domain or infer authorization from a tunnel's local IP.
- Passkey public records, password verifiers if supported, and retrievable integration secrets are distinct storage concerns.
- Provide authorized reset/re-enrollment instead of revealing old credentials. Define credential/session invalidation and last-passkey behavior; no permanent public reset bypass.
- Protect private reads and state-changing operations on the server, including direct-origin access. Enforce appropriate session, CSRF, input-size and origin protections.
- Never commit credentials, private calendar data, drawing payloads or real-secret artifacts. Keep example data synthetic and diagnostics redacted.
