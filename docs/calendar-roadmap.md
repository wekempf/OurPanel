# One calendar, multiple sources

**Post-release design.** [Today](plan.md#calendar) combines sources on one page. The opt-in editor implements [iCloud selection and temporary filtering](household.md#choose-icloud-calendars); the stories below also describe remaining work.

## What each person sees

- **At the panel, signed out:** I see the Family Calendar and every personal calendar its owner has explicitly shared with the household. Designating a browser as a panel does not unlock private calendars.
- **Signed in:** I see that same household view plus all my own calendars, including private ones. A shared calendar I own appears only once. I can temporarily hide sources in the legend without changing anyone else's access or the anonymous display. Month, Week and Day share the same selection.
- **In My Account → Calendars:** I can create a local calendar or connect an external account and select individual calendars. I can rename a display label, inspect sync status, retry, share, unshare or remove my own calendars. New personal calendars are private. Before sharing, show what will be visible, including titles, locations, notes and icons, and warn that anyone with dashboard access can read it without signing in. Sharing never grants write access.
- **When I remove a calendar:** Disconnecting an external calendar removes its local projection, not events at the provider. Do not break other calendars using the same connection. Deleting a local calendar deletes its authoritative events and requires a distinct confirmation. Local calendars need no external account and participate in installation backup and restore.
- **As a household administrator:** A new installation starts with a local Family Calendar, ready to use without an external account. I can designate another household-owned source, local or connected, as the Family Calendar. Upgrades retain an already configured Family Calendar; otherwise create the local default. Changing the designation does not move, copy, delete or silently publish events. Keep the former calendar available as a separate source until explicitly removed. Require a replacement before removing the designated calendar. Administration alone does not grant access to personal calendars.

Enforce visibility on the server before returning events, source names, icons, counts, search results or sync status. Keep source caches separate. A failed source must not hide working sources or expose stale data to a former viewer. On sign-out or account switch, clear private data immediately, close details, reset filters and discard late responses. Recheck access on refresh and history restoration. Unsharing or disabling an owner withdraws personal sources from the household view. Never persist a combined private view in browser storage.

## Source identity and color

Allow **24 active calendars per installation** (the initial Family Calendar plus 23 more), including the Family Calendar and all private, shared, local and subscribed calendars across accounts. Count selected calendars, not logins or viewers. A shared source takes one slot. Temporary hiding, failed synchronization and signing out do not free a slot. Regional holiday decorations are not a calendar slot; a separately subscribed holiday calendar is.

| Slot | Color | Accent |
| --- | --- | --- |
| 1 | Blue | `#0072B2` |
| 2 | Orange | `#E69F00` |
| 3 | Green | `#009E73` |
| 4 | Rose | `#CC79A7` |
| 5 | Sky | `#56B4E9` |
| 6 | Vermilion | `#D55E00` |
| 7 | Purple | `#674EA7` |
| 8 | Yellow | `#F0E442` |
| 9 | Crimson | `#B21847` |
| 10 | Mint | `#75D8AE` |
| 11 | Navy | `#183153` |
| 12 | Peach | `#FFB482` |
| 13 | Olive | `#777B19` |
| 14 | Lavender | `#B6A0ED` |
| 15 | Brown | `#804622` |
| 16 | Turquoise | `#12C7C4` |
| 17 | Plum | `#782D68` |
| 18 | Lime | `#AFD34A` |
| 19 | Slate | `#617789` |
| 20 | Coral | `#FF7474` |
| 21 | Forest | `#205A34` |
| 22 | Periwinkle | `#7386F2` |
| 23 | Ochre | `#AF832A` |
| 24 | Pink | `#F5B5D8` |

Use the same accent for a source on every screen and across restarts. Assign the first free slot atomically; never recolor other calendars when one is removed. At capacity, explain the household limit without identifying other people's private calendars. Allocate a new source identity even when reusing a color.

Use a colored edge or dot on a neutral event surface, not colored text. Pair it with a stable slot number or other non-color marker, a labeled legend and the source name in details and accessible event names. Outline light swatches on light backgrounds and dark swatches on dark backgrounds. At 24 sources, similar shades are inevitable; keep the non-color marker visible even in compact views. Verify with all 24 sources together in both modes, forced colors and color-vision simulations before release.

## Creating and changing events

Tap a date or time slot to start an event. Show **Calendar** prominently, defaulting to the Family Calendar if writable. Otherwise require an explicit choice from writable sources; if none are available, keep browsing read-only. Never silently redirect a family event to a private calendar or vice versa. Show the destination and audience before saving.

Editing an existing event targets its original source, not the default. Read-only events show their source and why they cannot be changed. Moving between sources is a separate, confirmed action, not an implicit edit. Support title, location, notes, timed and all-day ranges, time zones and recurrence. For recurring changes and confirmed deletions distinguish **This occurrence** from **Entire series**. Preserve unrelated exceptions. Check permissions and provider capabilities again on save. Detect concurrent changes, preserve drafts on failure and reconcile uncertain writes before retrying.

With the [editing gate](development.md#release-toggles) enabled, signed-in members may edit the Family Calendar and their own local calendars. A registered panel may edit the Family Calendar while signed out. Other signed-out browsers are read-only. Use the selected iCloud calendar as Family when connected, otherwise the local Family Calendar. Sharing a personal calendar grants household reads only. The review build supports a household connection plus one iCloud login per member. Owners can choose additional calendars, colors and sharing, then create, edit and delete events subject to Apple permissions. Configurable Family designation, custom personal iCloud artwork and additional providers remain planned.

Check CalDAV collection privileges before writing. Reject unsupported invitations, missing strong entity tags, stale projections and ambiguous resource references. Use `If-None-Match: *` on creation and `If-Match` for conditional changes and deletions. Never automatically replay mutations. On uncertain outcomes, keep the draft and require checking the source before retry. Verification against Apple remains a separate opt-in step.

## Holidays and icons

- **Holiday layer:** Choose country and subdivision. Fetch published dates for each year, including movable holidays and observed dates. Evaluate provider coverage, licensing, attribution, privacy and availability before selection. Check cultural observances separately from statutory holidays. Send only the region and year, never household events. Cache successful years locally, refresh with bounded retries and retain known dates offline. Distinguish missing coverage from an empty year. Allow individual holidays to be hidden.
- **Date decorations:** [Household schedules](themes.md#household-schedules-and-calendar-icons) can set a theme and icon independently on dates or recurring ranges. Future personal decorations must be private unless explicitly shared.
- **Event decorations:** Attach one icon to a one-time event, one occurrence or an entire series. Match an occurrence by source, event identity and original recurrence date/time so moved occurrences retain their overrides. Keep decorations in OurPanel, not in provider titles or notes.
- **Optional rules:** Suggest icons for matching titles such as birthdays, anniversaries, medical appointments, travel and school activities. Rules apply only to visible events. Allow additions and suppression, including **No icon**. Occurrence choices override series defaults, which override suggestions. Suppressing an event icon never removes an independent holiday.
- **Combined display:** Use at most one icon per Month date. Respect explicit choices and suppression before taking the first visible decorated event, all-day first. Keep individual icons in details. Decide where holiday suggestions belong before enabling them. Never hide an event to make room for decoration.

## Delivery and acceptance

1. Implement source ownership, local persistence, sharing, unified reads and stable color allocation. Verify two users switching on a shared panel, removal while a request is in flight and concurrent attempts to claim the last slot.
2. Add the holiday layer and cached regional dates. Verify a movable holiday across two years and a provider outage.
3. Extend household artwork to personal calendars. Verify one day icon across sources, single-occurrence exceptions and withdrawal of private decorations on sign-out.
4. Add editing per supported source. Verify the family default, explicit alternative destinations, direct unauthorized requests, stale revisions and uncertain saves. Keep unsupported sources read-only.
