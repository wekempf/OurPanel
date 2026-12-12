# OurPanel

A self-hosted, touch-friendly family dashboard for a wall-mounted browser.

**Status: planning / pre-implementation.** There is no runnable application yet.

The first release targets a portrait-optimized Today page showing a read-only family iCloud calendar and a simple, shared persistent whiteboard. Adaptive landscape/portrait layouts, other household features and optional integrations will follow.

## Approach

- Rust server: Tokio, Axum, Askama, and SQLite by default.
- HTMX and small TypeScript components compiled to browser JavaScript.
- Local-first hosting, with Podman deployment and OpenTelemetry observability planned.
- Functional domain code, ports and adapters, and fast isolated unit tests.

These describe the planned direction, not completed features.

## Getting started

Implementation and setup instructions will arrive with the first runnable deliverables. Follow the [release tracker](docs/christmas-release.md) for progress.

## Documentation and contributing

- [Hardware and hosting guide](docs/hardware.md) — compatibility reports and hosting recipes welcome via PRs.
- [Documentation index and repository layout](docs/README.md)
- [Product and architecture plan](docs/plan.md)
- [Implementation checklist](docs/christmas-release.md)
- [Project development guidelines](AGENTS.md)

Contributions should be small, tested PRs against trunk. Discuss architectural changes before implementation; unfinished behavior belongs behind release toggles.

## License

A project license has not been selected yet. No open-source license grant is implied by this README; a license must be chosen before an open-source release.
