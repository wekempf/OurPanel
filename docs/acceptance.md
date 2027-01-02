# Acceptance tests

The [feature files](../acceptance/features/) describe what someone using OurPanel should experience. Each scenario runs in a fresh Chromium browser context. The **features** artifact on a GitHub Actions run contains `features.html`: download it, extract it and open the file to read the Gherkin with scenario and step outcomes. No developer tools are needed to read it. Only open HTML from a trusted run.

## Contribute a scenario

Start with [Dashboard navigation](../acceptance/features/navigation.feature). Edit a `.feature` file, not generated JavaScript. Write one behavior per scenario. **Given** sets the scene, **When** describes what someone does and **Then** states an observable result. Use **And** to continue a group. Add a row to an `Examples` table when the same behavior should hold for different inputs; use data tables for collections as capabilities grow.

```gherkin
Scenario: Return to the dashboard
  Given I am viewing Whiteboard on a portrait display
  When I open Today
  Then I should see Today
  And Today should be selected in the navigation
```

Use terms people see on screen. Keep selectors, URLs and delays out of the feature. A new phrase needs a matching [TypeScript step](../acceptance/steps/navigation.ts); missing steps fail generation. Update the vocabulary alongside new steps. Use synthetic examples only.

## Step vocabulary

Replace `<page>` with `Today` or `Whiteboard`. Do not include the angle brackets in a plain scenario.

| Phrase | Meaning |
|---|---|
| `Given I am viewing <page> on a <display> display` | Start on `portrait` or `landscape`. |
| `When I open <page>` | Tap that navigation choice. |
| `Then I should see <page>` | The page heading is visible. |
| `And <page> should be selected in the navigation` | Only this destination is current. |
| `When I resize to a <size> display` | Change the same viewport to `compact portrait`, `narrow phone` or `short landscape`. |
| `Then the first and last dates in the grid are visible without scrolling` | Both ends of the month grid fit in the available height. |
| `Then I should still be on <page> without a reload` | The original document, heading and selection remain after resizing. |
| `And both navigation choices should fit across the screen` | Both choices are reachable without horizontal scrolling. |
| `When I tap a "Piano lesson" event` | Open a matching sample event. |
| `Then its details show "Music studio" and "Bring the new sheet music."` | Check the location and description in the details panel. |
| `When I pin the time zone to Honolulu in another tab` | Change the shared display preference without dismissing the original details. |
| `Then the open lesson starts at "11:00 AM"` | Check the local start time in the still-open Piano lesson. |
| `When I go back from the event details` | Return to the calendar using the page’s Back button. |
| `When I refresh the sample calendar` | Request samples again and observe the temporary timestamp. |
| `When I select Week view` | Tap Month, Week or Day. |
| `Then I should be in Week view` | Check the selected view after leaving event details. `back in` is also accepted. |

## Developer commands

After the [development setup](development.md#checks), install the locked npm packages with `mise run web:install` and fetch the locked Rust dependencies with `mise exec -- cargo fetch --locked`. For authoring, check steps and discover scenarios **without running a browser**:

```sh
mise run acceptance:generate
mise exec -- npm exec --offline -- playwright test --list --reporter=list
```

Normally let CI run acceptance tests. For a single pre-push verification, download the pinned Chromium headless shell once and run the suite:

```sh
mise run acceptance:install
mise run acceptance
```

Linux may require additional browser system libraries. CI uses Playwright's `install --with-deps --only-shell chromium` on an ephemeral runner; do not silently install system packages on developer machines. Browser binaries are separate from the npm packages and not needed for builds or unit tests.

[Playwright Test](../playwright.config.ts) runs the [Rust fixture](../examples/fixture.rs) on an OS-assigned IPv4 loopback port. It waits for the bound address on stdout, passes the port to the steps and owns teardown. The fixture uses the real shell router and embedded assets with the shell enabled and no telemetry exporter. It does not read production settings, a toggle file or credentials. The server generates deterministic calendar samples for the visible range and discovers only [synthetic theme packages](../acceptance/themes/). A fresh browser context isolates display preferences. The appearance scenario selects Spring as the default and verifies the expiry of a temporary override at midnight in the displayed time zone. Future data fixtures must use synthetic inputs and isolated, automatically cleaned storage. Do not add test routes or fixture switches to the production server.

## Interactive exploration

Use `/explore <focus and duration>` in Pi or follow the [exploration skill](../.pi/skills/explore/SKILL.md) directly. This is interactive **Playwright CLI**, not Playwright Test or a scripted suite. After normal dependency setup, run `mise run acceptance:install` once and `mise run fixture` in a dedicated terminal. Copy the exact printed loopback URL into `URL` in a second terminal at the repository root. Choose a unique session name.

```sh
session="ourpanel-$$"
mise run explore -- --help
mise run explore -- -s="$session" open "$URL" --config=acceptance/explore.json
mise run explore -- -s="$session" snapshot
mise run explore -- -s="$session" screenshot
```

Follow what you see; use current snapshot references for actions such as `click`. Keep the same `-s` argument. The config requests the pinned Chromium headless shell (empty channel), not a system Chrome or persistent profile. It writes evidence under ignored `.temp/explore/`. Only use synthetic data. When finished, `mise run explore -- -s="$session" close` and stop your fixture with Ctrl+C. Do not close other sessions.

## Secure browser fixture

Install NSS `certutil` on the Linux browser host (`libnss3-tools` on Ubuntu). It is not required for scenario generation or fast tests. After installing Chromium and fetching dependencies as above, target just the [secure scenarios](../acceptance/features/secure.feature) with:

```sh
mise run acceptance:generate
mise exec -- npm exec --offline -- playwright test secure.feature
```

`Given an isolated browser trusts the fixture authority` launches Chromium with its own temporary home, XDG directories and NSS database. The negative variant `does not trust` omits the CA import. The fixture executable creates a short-lived CA and leaf with rcgen. The CA key stays in memory. Node loads the server key and removes its temporary file before browser launch. Teardown closes the browser and listeners and removes disposable state even on setup or assertion failure. No host trust changes, browser validation bypass or mkcert installation is involved.

Chromium maps `*.panel.test` to IPv4 loopback just for this process. Three HTTPS listeners wrap the synthetic HTTP fixture. The LAN and remote simulations strip forwarding metadata; the proxy replaces it. `/fixture/transport` on the fixture executable reports the observed mode without reflecting header contents. The scenarios verify the dashboard and forwarding modes, rejection of a wrong hostname and an untrusted CA, and creation and username-free use of a virtual passkey. Browser registration and assertion here are not application-side WebAuthn verification or proof of production access policy. Do not export authenticator state or attach certificate directories to reports.

## Reports and diagnostics

The **Acceptance tests** job runs independently of the fast checks, with touch input, reduced motion and no automatic retries. It checks navigation in both orientations and resizes one session without a reload. This is not a substitute for physical touch testing or full landscape layout acceptance.

| Local output under `target/acceptance/` | Seven-day CI artifact |
|---|---|
| `features.html` | **features** — readable Cucumber HTML, without embedded diagnostics |
| `acceptance.xml` | **acceptance** — individual scenario results and durations for the review summary and Codecov Test Analytics |
| `diagnostics/` | **acceptance-diagnostics** — screenshots and Playwright traces only on failure |

A setup or generation failure can prevent reports from being created; check the job log. Inspect a downloaded trace locally with `mise exec -- npm exec --offline -- playwright show-trace <path-to-trace.zip>`. Traces can include page text and network data; never run against personal installations or publish real data. Browser results do not replace the separate Node unit coverage report. Required branch checks are unchanged pending hosted verification and explicit approval.
