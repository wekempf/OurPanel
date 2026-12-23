# Hardware and hosting guide

OurPanel separates the display client from the application server. A touchscreen browser displays the interface; the server handles integrations, credentials and persistence. They can run on separate devices or, where resources and isolation permit, the same machine.

This is a community-maintained guide. **Contribute devices, hosting recipes, corrections and compatibility reports through pull requests.** A listing here is not a certification or purchase recommendation.

**Current status:** OurPanel has a development HTTP/template foundation, not yet a functional household dashboard. There are no completed hardware or production-hosting compatibility reports yet. Container images, platform-specific instructions and measured requirements will be documented as they become available. Personal validation targets belong in private installation notes until an explicitly contributed report is ready.

## General requirements

### Display client

- A maintained browser capable of rendering HTML/CSS and running the small JavaScript components, including canvas and Pointer Events for drawing.
- A working input device; touch is the primary wall-dashboard interaction, with mouse/keyboard useful for setup and other clients.
- Network access to the application server and appropriate trust for its HTTPS certificate. Administrator passkey enrollment needs a supported browser/authenticator and a secure context.
- Sufficient display area and resources for the chosen layout. Minimum RAM, CPU, resolution and browser versions have not yet been established by measurement.
- Reliable power, ventilation and physical mounting appropriate to the equipment.

Separate touch monitors often need **both a video connection and a USB upstream connection**. Confirm the exact monitor port and cable: HDMI alone does not carry touch input.

Landscape and portrait are both intended layout options. The Christmas release prioritizes portrait; later releases will adapt to orientation, viewport size and input capability. Report orientation-specific problems rather than assuming a device is unsuitable for the whole project.

### Application host

- A supported executable build or OCI image for the host architecture, once published. Image architecture availability must be checked per release; the browser client's architecture does not determine server architecture.
- Persistent **writable directories** for database state and upgrade backups. For SQLite, mount the directory, not just the database file. Check [service permissions, filesystem requirements, backup capacity and restore](storage.md#filesystem-and-container-checklist) before deployment.
- Access to the configured secret manager and outbound HTTPS access for integrations such as iCloud.
- A documented service lifecycle, network/TLS configuration and backups.
- Additional resources for optional telemetry and secret-management services. Their footprint is separate from that of the application.

Keep the live SQLite database and WAL local to the application runtime, including on NAS hosts. A separate persistent backup volume can protect against loss of the data volume.

## Reporting compatibility

Use these labels consistently:

| Status | Meaning |
|---|---|
| **Planned** | Proposed or acquired for testing; OurPanel has not been validated on it. |
| **Partial** | Some checks completed; limitations and untested behavior are listed. |
| **Verified** | The reported release/commit and documented use cases were tested; evidence and limitations are included. |
| **Known issue** | A reproducible compatibility problem is documented, with affected versions and a workaround if available. |

A Verified report is specific to its versions and workload, not a guarantee for every future release or feature. Distinguish browser simulation from actual physical touchscreen testing.

## Community display reports

No reports have been contributed yet. Add an explicitly shared configuration using the report template below, with its actual verification status. Do not publish somebody else's private installation notes as a community report.

Wall-mounted setups must leave sufficient connector, cable-bend and ventilation clearance. Test the whole setup on a desk before installing it on a wall.

## Display-client categories

Reports are welcome for mini PCs, other single-board computers, tablets, integrated touch displays and repurposed computers. Include exact hardware and software versions rather than assuming compatibility from a category.

For Android/tablets, verify a current browser/WebView, kiosk startup, sustained plugged-in operation, screen wake and orientation behavior. For separate touch monitors, verify operating-system touch support and USB mapping. For any small enclosure, test sustained temperature and responsiveness in its mounted position.

## Hosting options

For the standalone and rootless Podman reference layouts, startup, updates and display configuration see the [installation and kiosk runbook](hardware/installation.md). A successful loopback rehearsal is not a compatibility claim for a specific host or touchscreen.

These are deployment paths to evaluate and document, **not currently verified support claims**. No specific hypervisor or NAS brand is required by the application architecture.

| Environment | Deployment path | What a contribution should verify |
|---|---|---|
| Linux machine or VM | Run the executable as a managed service, or use an OCI runtime | Build/image architecture, non-root permissions, persistent paths, restart, TLS and backup. |
| Proxmox VE | Linux VM hosting Podman containers; reference lifecycle uses Quadlet/systemd | Guest distribution/version, volumes, networks, service startup and guest-level backup. Routine updates target the guest, not the hypervisor management API. |
| Proxmox LXC | Executable in a suitably configured system container, or an explicitly validated nested runtime | UID/GID mapping, storage, networking and any required privileges. Document nesting requirements; do not assume privileged containers are necessary or safe. |
| Synology NAS | Container Manager on a model/DSM release that supports the required OCI workload | NAS CPU/image architecture, package/DSM versions, persistent local volume permissions, reverse proxy/TLS and restart behavior. |
| QNAP NAS | Container Station on a supported model/firmware release | Runtime/image compatibility, persistent storage permissions, networking, updates and backup. |
| TrueNAS | Supported application/container deployment mechanism for the installed edition/version | Exact version and deployment mechanism, dataset permissions, local database storage and upgrade persistence. |
| Unraid | Container deployment with persistent app-data paths | Template/version, CPU architecture, storage permissions, networking and backup. |
| Other OCI environments | Use the release image with persistent state and runtime configuration | Required environment/configuration, readiness, secret-manager access, image updates and rollback. |

The maintained development workflow will use mise and Podman Compose. The reference production workflow will use Podman and Quadlet/systemd. Community recipes for other runtimes must state their tested versions and differences rather than assuming Compose compatibility is universal.

### Optional remote access

Remote access is a later product capability, not required for the LAN-first Christmas release. Community recipes may document an HTTPS reverse proxy or a tunnel such as Cloudflare Tunnel. These are optional deployment mechanisms, not dependencies of the application or substitutes for its authentication and authorization.

Recipes should explain certificate trust, allowed origins, trusted proxy headers and direct-origin protection without publishing personal domains or tunnel credentials. Verify passkey enrollment and session behavior against the actual installation origins. Do not claim remote deployment is supported before the relevant application security work is complete.

### Supporting services

- **Secret manager:** OpenBao runs separately from the application and can be shared with other services using scoped application identity. Reports should cover provisioning, initialization/unseal, restart and backup. Connecting to an existing manager and deploying a dedicated instance are distinct setup paths.
- **Telemetry:** development uses an OTEL Collector and Aspire Dashboard. The reference persistent stack uses Grafana, Loki, Tempo and Prometheus. Other OTLP-compatible backends can be configured.
- Keep manager/telemetry administrative interfaces private. Include their resource/storage requirements separately in hosting reports.

Do not include credentials, tunnel tokens, private hostnames, family calendar data or personal drawings in contributions or diagnostic artifacts.

## Contribute a report

1. Test an actual OurPanel release or commit. Mark untested proposals **Planned**.
2. Add a concise report using the template below. Large device/hosting recipes may live under `docs/hardware/`, linked from this guide.
3. Include reproducible steps and evidence where useful. Redact personal data.
4. Submit a focused PR; updates to existing reports are welcome when versions or behavior change.

### Report template

```markdown
### Device or hosting recipe name

- Status: Planned / Partial / Verified / Known issue
- Tested date:
- OurPanel release or commit:
- Scope: display client / application host / supporting services
- Hardware: exact model, CPU architecture, RAM, storage
- Software: OS/firmware, browser or container runtime and versions
- Deployment: image digest or build method; relevant settings with placeholders
- Display/input: resolution, scale, orientation, connection/cables, touch/stylus
- Persistence/network: storage paths/types, permissions, TLS and connectivity
- Workload: pages/integrations exercised and supporting services included
- Checks completed: startup/restart, ordinary interaction, save/restore,
  network interruption, sustained use, backup/restore as applicable
- Measurements: CPU/RAM/storage/temperature if measured; explain method
- Limitations and untested behavior:
- Setup/workaround steps:
- Safe evidence or issue links:
```

Hosting recipes should explain update/rollback and what survives container replacement. Display reports should distinguish actual touch/rotation/wake behavior from advertised manufacturer capabilities. Record prices only if relevant to a report and clearly dated; prefer durable specifications over shopping links.
