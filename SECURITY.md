# Security policy

## Project status and supported versions

OurPanel is an early development foundation. There are no production releases or supported release branches yet. Security fixes target the current `main` branch; older commits have no maintenance guarantee. Do not expose the current server publicly or use it with household credentials or private data.

Authentication, protected setup, secret management and production deployment protections remain planned. A working health endpoint or successful CI run does not establish production security. See the [release tracker](docs/christmas-release.md) for actual implementation status.

## Reporting a vulnerability

Do not disclose vulnerabilities, exploit details, credentials or private household data in public issues, discussions or pull requests.

1. Use GitHub's **Security → Report a vulnerability** private reporting form. Private vulnerability reporting is enabled for this repository.
2. If private reporting is unavailable, open an issue containing only a neutral request for a private security contact, addressed to maintainer [@wekempf](https://github.com/wekempf). Do not include affected endpoints, reproduction steps, attachments or other vulnerability details. Wait for a private channel before sharing them.

A dedicated private security email address remains TBD; use GitHub private reporting in the meantime. Do not use public profile comments or issue attachments as a substitute for private reporting.

In the private report, include the affected commit, expected and actual behavior, potential impact, and minimal reproduction steps using synthetic data. Redact secrets and identifiers; do not send real calendar contents or drawing payloads. Test only systems you own or have permission to assess, and avoid destructive testing.

The maintainer will triage reports and coordinate fixes and disclosure with the reporter. No response-time or remediation SLA is currently offered. Please coordinate public disclosure so affected users have a reasonable opportunity to update.

## Dependency and deployment hygiene

Dependency updates require review and passing CI; an update PR is not evidence that a vulnerability is fixed. GitHub Dependabot alerts and security updates are enabled. Weekly Cargo and GitHub Actions version updates are configured in `.github/dependabot.yml` and become active when that file reaches the default branch. Dependabot does not maintain mise tool pins or replace dependency/asset license review. Automated update tooling, audit/license checks and deployment protection are distinct concerns.

Feature toggles are not authorization or a security boundary. Disabling navigation alone does not make unfinished routes, actions or background work safe. Never publish secrets, private installation notes or production-derived test artifacts, even when a feature is disabled.
