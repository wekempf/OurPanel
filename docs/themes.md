# Default theme

The default theme ships **inside the executable**. There is no theme installer, external script loader or runtime template override yet. See [development](development.md#toolchain-and-startup) for local preview instructions.

## Display behavior

- The clock, date, calendar and automatic palette use the [display timezone](plan.md#display-timezone). Automatic mode selects day from 07:00 inclusive to 19:00 exclusive. The header control also selects Day or Night. The browser stores this preference under `ourpanel.display.mode`, an optional pinned zone under `ourpanel.display.zone` and the chosen view under `ourpanel.calendar.view`. It does not store events. With storage disabled the preference lasts for the current document.
- [Display policy](../web/assets/display.ts) selects a scheme independently of the theme. The theme consumes `data-mode` on the document root. The clock resynchronizes on minute boundaries and after a suspended tab becomes visible.
- Each link works as a normal page request. HTMX selects the new page from the server-rendered response, keeps the header and navigation mounted, moves focus and updates the current link. History restores fetch the page from the server and swap the content without a document reload or a browser HTML cache. Page-specific listeners must use the page lifetime signal in [shell.ts](../web/assets/shell.ts); HTMX cleanup aborts it before removal. Whiteboard retains its drawing in document memory only. The paper stays white in both schemes; the surrounding tools follow the theme. The inline SVG pen shows ink level, color and nib size and flips to expose the eraser, without animation under reduced motion.
- A native View Transition turns the content away for 350 ms, reveals the background and OurPanel wordmark for 500 ms, then brings in the next page over 350 ms. Timing belongs to CSS. No JavaScript delay blocks loading. Reduced motion or lack of API support skips the effect. Without JavaScript the links still work, with no live clock or mode selector.

## Theme structure

[Native CSS](../web/assets/shell.css) places header, scene, content and navigation in named grid areas. The default portrait layout centers the bottom navigation. Buttons stack icons above labels and measure 6 rem wide by at least 4.5 rem tall. Ten fit in a single row at 1,080 CSS pixels with the default font size. On narrower screens the group can wrap rather than shrink touch targets. Component typography is independently adjustable via `--font-body`, `--font-clock`, `--font-heading` and `--font-navigation`. Keep behavior tied to semantic elements and data attributes, not visual classes. Use `--scene: none` for a solid background, one URL for both schemes, or override it for night. The wordmark is a separate element, not baked into the images.

### Planned responsive behavior

Use CSS `@media (orientation: landscape)` to move default navigation to a left rail when the viewport becomes wider than it is tall. Rotation and resizing should update the layout immediately without reloading or changing the saved display preference. Combine media queries with `:root[data-mode='night']` or `:root[data-mode='day']` for optional scheme-specific overrides, such as a different image crop in night landscape. Shared rules and assets remain the fallback for all four combinations. Use available width, height and component space to refine layouts independently of orientation.

The [calendar styles](../web/assets/calendar.css) adapt FullCalendar’s Monarch theme to the shell palette. On narrow screens, underlined dates lead to Day view instead of showing clipped event labels. Week scrolls horizontally where seven readable columns do not fit. Expand and restore change the application layout without requesting browser fullscreen.

### Scheduled themes for Christmas

[D05b](christmas-release.md#d05b--scheduled-themes-required) requires three external designs: Christmas for December, New Year’s for January and a personalized birthday theme for a configured month and day each year. The birthday overrides the monthly design for one day only. Each design supports day and night independently of the date. Use the base theme when no date matches. Keep private customizations outside the build inputs and Git.

The installation and scheduling mechanism is not implemented yet. External templates and scripts need a separate trust decision. Sunset and ambient-light inputs remain future options for automatic day/night selection.

## Asset sources

- [FullCalendar Standard](https://fullcalendar.io/license), its core and headless calendar, Preact, temporal-polyfill and temporal-utils use MIT licenses; temporal-spec uses Apache 2.0. The Vite build combines their package notices in `/assets/calendar-licenses.txt`.

- [Day](../web/public/assets/day.webp) and [night](../web/public/assets/night.webp) are edits of [a public-domain photograph by OSX on Wikimedia Commons](https://commons.wikimedia.org/wiki/File:23_Waimea_Road%2C_Lindfield%2C_New_South_Wales_%282011-04-28%29.jpg). Both are 1600 × 1248 WebP, with an extended sky and shaded foreground for center cropping. The night version is a digital relighting, not a separate exposure. The warm windows, porch, path lights and stars are added effects. The source metadata is omitted.
- [Inter](https://rsms.me/inter/) Latin variable WOFF2 comes from `@fontsource-variable/inter` ([SIL OFL](../web/public/assets/inter-license.txt)). Other scripts use system fallback fonts.
- [Material Symbols Rounded](https://github.com/google/material-design-icons) © 2026 Google LLC ([Apache 2.0](../web/public/assets/material-license.txt)). The [Google Fonts subset](https://fonts.googleapis.com/css2?family=Material+Symbols+Rounded&icon_names=auto_mode,calendar_today,dark_mode,draw,light_mode) was converted to WOFF2. It contains only `auto_mode`, `calendar_today`, `dark_mode`, `draw` and `light_mode`.
- [HTMX](https://htmx.org/) is bundled locally ([0BSD](../web/public/assets/htmx-license.txt)). The executable serves each notice at `/assets/<license-filename>` while the shell is enabled. Review and update notices when replacing dependencies.

## Creating alternative backgrounds

Start with a fictional home, then use the day image as an **editing reference** for the night version. If possible, lock composition or use a low-strength image-to-image edit. Mask just the windows, lights and sky if the house changes shape. Compare the pair by switching between them at the same crop. Keep the bottom center uncluttered; the theme adds its own wordmark.

**Day prompt**

> Photorealistic architectural photograph of an inviting family home, a warm brick and timber Craftsman house with a sheltered porch, a gently curving garden path, clipped hedges and mature trees framing both sides. Late afternoon sunlight, soft warm ivory trim, natural sage greens, soft blue sky. Eye-level view from across the garden, straight verticals, natural 40 mm lens perspective. Center the front door, porch and key windows in the middle half so the scene works in a tall portrait crop. Leave space above the roof and a quiet dark band of lawn below the path. No people, cars, house numbers, signs, text, logos or watermark.

**Night edit prompt**

> Edit this exact photograph. Preserve the camera position, framing, roofline, windows, paths, trees and every architectural detail. Change only the time of day and lighting. Early night beyond blue hour, deep navy sky, a few faint stars, cool ambient light preserving detail in the trees. Warm amber light behind curtains, soft porch lanterns, small shielded path lights leading to the door, subtle uplighting on shrubs. Realistic falloff and gentle pools of gold, an inviting sense of coming home. No clipped highlights, neon, heavy bloom, new buildings, people, lettering or watermark.

**Free options:** [Adobe Firefly](https://www.adobe.com/products/firefly/plans.html) offers limited free generations and browser editing. [Bing Image Creator](https://www.bing.com/images/create) is another option for initial concepts. For local reference editing and masking, try [Krita AI Diffusion](https://github.com/Acly/krita-ai-diffusion) with a local backend, or [ComfyUI](https://www.comfy.org/download) for more control. Local inference needs suitable hardware and model weights. Service quotas, sign-in requirements and model licenses vary. Check redistribution rights before contributing images. Never upload a private household photo to an external service without permission.
