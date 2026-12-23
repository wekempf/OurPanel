# Themes and appearance

The default theme ships **inside the executable**. The header gear opens **Settings → Appearance**. Change display mode independently of the preferred theme. Both apply immediately and stay in this browser. The checkmark marks the preference; the active label explains what is showing. Back returns to the previous page.

## Install a theme

Place a trusted theme package in `themes/` beside the executable, or mount that directory read-only in a container. Packages are optional. No installer or schedule file is necessary. In a development checkout, `mise run run` links an existing repository `themes/` directory alongside the debug executable if there is no installation there already. See [development](development.md#toolchain-and-startup) for preview instructions.

```text
themes/
├── Coast/
│   ├── theme.toml
│   ├── theme.css
│   └── preview.webp
├── April/
│   └── Spring/
│       ├── theme.toml
│       └── theme.css
└── April-15/
    └── Coast -> ../Coast
```

- Ordinary top-level folders are manual choices. Full English month names and `Month-Day` names (e.g. `April-5` or `April-05`) are reserved for **schedule directories**. Use real directories for these containers. Copy a package into one or link a child directory to a package. Symlink targets must also be visible inside the container. February 29 applies only in leap years.
- The picker includes every valid package, even those installed only for a schedule. Copies and links with the same ID represent one theme. Keep copies identical; the first package encountered in sorted directory order supplies the assets. More than one distinct ID for one date or month leaves that slot unassigned and produces a warning in Settings.
- Selecting a theme, including the built-in one, sets the persistent preference and overrides the schedule for the rest of the displayed date. On any other date, try day, then month, then preference. Without a preference use the built-in theme. The existing clock tick, wake and timezone change handlers reevaluate the date in the effective display zone without polling or reloading the page.
- The shared in-memory catalog is built at startup when the shell is enabled. Browsers initially fetch the catalog, then request it again on entering Settings. Settings rescans if the last scan was at least five minutes ago. An unknown requested ID or missing package stylesheet triggers one immediate rescan and lookup retry. Overlapping scans share work. Other open devices do not receive pushes.
- Remove the package and aliases to uninstall. If a theme cannot load, the built-in appearance remains available. Reopen Settings after the cache interval or restart the server to rediscover packages. For recovery from a broken stylesheet, open `/?theme=default` and select the built-in theme in Settings. Opening that URL loads a new document: temporary drawings will be lost.

## Author a package

`theme.toml` contains metadata, not styling or scheduling:

```toml
id = "coast"
name = "Coast"
author = "Example Studio"
version = "1.0.0"
api_version = 1
```

Keep the ID stable when renaming folders or releasing updates. Use 1–64 ASCII letters, digits, hyphens or underscores; `default` is reserved. Include a nonempty name, author and version. An optional `preview.webp` (16:9) appears on the Settings card; otherwise the picker draws a placeholder.

`theme.css` loads after the embedded defaults. Selectors are unrestricted. The version 1 compatibility surface is `:root`, `:root[data-mode='day']`, `:root[data-mode='night']`, `.scenery`, the typography variables below, `--scene`, `--gap`, `--radius`, `--ink`, `--quiet`, `--accent`, `--on-accent`, `--tint`, `--paper`, `--surface` and `--line`. Other implementation selectors may change. Respect reduced motion and keep focus, controls, contrast and drawing legible in both modes.

```css
:root { --accent: #245c68; --scene: url('./images/shore.webp'); }
:root[data-mode='night'] { --accent: #a2dbef; --scene: url('./images/moon.webp'); }
/* Resolve the relative image URL here, not in the embedded shell stylesheet. */
.scenery { background-image: var(--scene); }
```

Only install reviewed CSS: it can hide or rearrange the entire interface. Use relative, local asset URLs. The server serves CSS, WebP, JPEG, PNG, GIF, AVIF, SVG, WOFF/WOFF2, TTF and OTF within the resolved package. The document restricts remote resources. No external HTML templates or theme scripts run. Limit manifests to 16 KiB, entry stylesheets to 1 MiB and individual resources to 16 MiB. Discovery reads up to 512 entries per directory and up to 512 scheduled children in total. Settings indicates invalid packages and ambiguous schedules without disclosing filesystem paths.

## Display behavior

- The clock, date, calendar and automatic palette use the [display timezone](plan.md#display-timezone). Automatic mode selects day from 07:00 inclusive to 19:00 exclusive. Settings also offers fixed Day and Night modes. The browser stores this preference under `ourpanel.display.mode`, the theme ID and selection date under `ourpanel.display.theme`, an optional pinned zone under `ourpanel.display.zone` and the chosen view under `ourpanel.calendar.view`. It does not store events. With storage disabled the preference lasts for the current document.
- [Display policy](../web/assets/display.ts) selects a scheme independently of the theme. The theme consumes `data-mode` on the document root. The clock resynchronizes on minute boundaries and after a suspended tab becomes visible.
- Installed dashboard links load a new document. Participating dashboard pages opt into same-origin View Transitions; account and setup pages do not. The installed Whiteboard persists in its designated browser profile.
- In the synthetic preview each link works as a normal page request. HTMX selects the new page from the server-rendered response, keeps the header and navigation mounted, moves focus and updates the current link. History restores fetch the page from the server and swap the content without a document reload or a browser HTML cache. Page-specific listeners must use the page lifetime signal in [shell.ts](../web/assets/shell.ts); HTMX cleanup aborts it before removal. Whiteboard retains its drawing in document memory only. The paper stays white in both schemes; the surrounding tools follow the theme. The inline SVG pen shows ink level, color and nib size and flips to expose the eraser, without animation under reduced motion.
- A native View Transition turns the content away for 350 ms, reveals the background and OurPanel wordmark for 500 ms, then brings in the next page over 350 ms. Timing belongs to CSS. No JavaScript delay blocks loading. Reduced motion or lack of API support skips the effect. Without JavaScript the links still work, with no live clock or interactive appearance controls.

## Theme structure

[Native CSS](../web/assets/shell.css) places header, scene, content and navigation in named grid areas. The default portrait layout centers the bottom navigation. Buttons stack icons above labels and measure 6 rem wide by at least 4.5 rem tall. Ten fit in a single row at 1,080 CSS pixels with the default font size. On narrower screens the group can wrap rather than shrink touch targets. Component typography is independently adjustable via `--font-body`, `--font-clock`, `--font-heading` and `--font-navigation`. Keep behavior tied to semantic elements and data attributes, not visual classes. Use `--scene: none` for a solid background, one URL for both schemes, or override it for night. The wordmark is a separate element, not baked into the images.

### Planned responsive behavior

Use CSS `@media (orientation: landscape)` to move default navigation to a left rail when the viewport becomes wider than it is tall. Rotation and resizing should update the layout immediately without reloading or changing the saved display preference. Combine media queries with `:root[data-mode='night']` or `:root[data-mode='day']` for optional scheme-specific overrides, such as a different image crop in night landscape. Shared rules and assets remain the fallback for all four combinations. Use available width, height and component space to refine layouts independently of orientation.

The [calendar styles](../web/assets/calendar.css) adapt FullCalendar’s Monarch theme to the shell palette. On narrow screens, underlined dates lead to Day view instead of showing clipped event labels. Week scrolls horizontally where seven readable columns do not fit. Expand and restore change the application layout without requesting browser fullscreen.

### Scheduled themes for Christmas

The [Christmas](../themes/Christmas), [New Year’s](../themes/New%20Year) and [Birthday](../themes/Birthday) packages include original OurPanel illustrations, day and night palettes, navigation decorations and Settings previews. They use only local WebP files and CSS, with no third-party artwork or additional fonts. Copy any complete package into the executable’s `themes/` directory for manual selection, or use a schedule like this one (January 15 is an example):

```text
themes/
├── December/Christmas/
├── January/New Year/
└── January-15/Birthday/
```

Each final directory contains `theme.toml`, `theme.css` and the artwork. The birthday replaces New Year’s for one day. January 16 restores New Year’s and February returns to the preference. To personalize a private copy, change `name` in its manifest and the greeting in `.scenery span::before` in its stylesheet. Use a distinct `id` if installing both versions. Keep private dates, greetings and artwork outside the checkout. The greeting appears only during the page turn, not when reduced motion skips the transition.

Packages are distributed separately from the embedded default. Operators choose which packages to install and schedule. Theme JavaScript is future work; external HTML templates are not planned. Sunset and ambient-light inputs remain future options for automatic day/night selection.

## Asset sources

- [FullCalendar Standard](https://fullcalendar.io/license), its core and headless calendar, Preact, temporal-polyfill and temporal-utils use MIT licenses; temporal-spec uses Apache 2.0. The Vite build combines their package notices in `/assets/calendar-licenses.txt`.

- [Day](../web/public/assets/day.webp) and [night](../web/public/assets/night.webp) are edits of [a public-domain photograph by OSX on Wikimedia Commons](https://commons.wikimedia.org/wiki/File:23_Waimea_Road%2C_Lindfield%2C_New_South_Wales_%282011-04-28%29.jpg). Both are 1600 × 1248 WebP, with an extended sky and shaded foreground for center cropping. The night version is a digital relighting, not a separate exposure. The warm windows, porch, path lights and stars are added effects. The source metadata is omitted.
- [Inter](https://rsms.me/inter/) Latin variable WOFF2 comes from `@fontsource-variable/inter` ([SIL OFL](../web/public/assets/inter-license.txt)). Other scripts use system fallback fonts.
- [Material Symbols Rounded](https://github.com/google/material-design-icons) © 2026 Google LLC ([Apache 2.0](../web/public/assets/material-license.txt)). The [Google Fonts subset](https://fonts.googleapis.com/css2?family=Material+Symbols+Rounded&icon_names=auto_mode,calendar_today,dark_mode,draw,light_mode) was converted to WOFF2. It contains only `auto_mode`, `calendar_today`, `dark_mode`, `draw` and `light_mode`. The [account subset](https://fonts.googleapis.com/css2?family=Material+Symbols+Rounded&icon_names=person,shield) supplies `person` and `shield` locally in `identity.ttf` under the same license.
- [HTMX](https://htmx.org/) is bundled locally ([0BSD](../web/public/assets/htmx-license.txt)). The executable serves each notice at `/assets/<license-filename>` while the shell is enabled. Review and update notices when replacing dependencies.

## Creating alternative backgrounds

Start with a fictional home, then use the day image as an **editing reference** for the night version. If possible, lock composition or use a low-strength image-to-image edit. Mask just the windows, lights and sky if the house changes shape. Compare the pair by switching between them at the same crop. Keep the bottom center uncluttered; the theme adds its own wordmark.

**Day prompt**

> Photorealistic architectural photograph of an inviting family home, a warm brick and timber Craftsman house with a sheltered porch, a gently curving garden path, clipped hedges and mature trees framing both sides. Late afternoon sunlight, soft warm ivory trim, natural sage greens, soft blue sky. Eye-level view from across the garden, straight verticals, natural 40 mm lens perspective. Center the front door, porch and key windows in the middle half so the scene works in a tall portrait crop. Leave space above the roof and a quiet dark band of lawn below the path. No people, cars, house numbers, signs, text, logos or watermark.

**Night edit prompt**

> Edit this exact photograph. Preserve the camera position, framing, roofline, windows, paths, trees and every architectural detail. Change only the time of day and lighting. Early night beyond blue hour, deep navy sky, a few faint stars, cool ambient light preserving detail in the trees. Warm amber light behind curtains, soft porch lanterns, small shielded path lights leading to the door, subtle uplighting on shrubs. Realistic falloff and gentle pools of gold, an inviting sense of coming home. No clipped highlights, neon, heavy bloom, new buildings, people, lettering or watermark.

**Free options:** [Adobe Firefly](https://www.adobe.com/products/firefly/plans.html) offers limited free generations and browser editing. [Bing Image Creator](https://www.bing.com/images/create) is another option for initial concepts. For local reference editing and masking, try [Krita AI Diffusion](https://github.com/Acly/krita-ai-diffusion) with a local backend, or [ComfyUI](https://www.comfy.org/download) for more control. Local inference needs suitable hardware and model weights. Service quotas, sign-in requirements and model licenses vary. Check redistribution rights before contributing images. Never upload a private household photo to an external service without permission.
