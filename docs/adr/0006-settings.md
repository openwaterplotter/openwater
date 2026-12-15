# ADR-0006: Settings — one framework for storing, exporting, migrating and syncing

- **Status:** Accepted 2026-10-18. The aim: one framework for storing, loading, exporting and
  versioning settings, so they're kept between software versions and between boats, and can
  sync online one day. Sync isn't in the MVP, but the foundation is.
- **Related:** FR-UI-006 (settings import/export), NFR-REL-002 (survive power loss), ADR-0005
  (state stream + commands), hard rule 4.

## Context

So far the app has three settings, each kept its own way: the safety depth (a command-line
option and a QML property), the chart manager's area (core memory) and the charts folder
(command line). Many more are coming: boat draft and height, units, palettes, alarms,
connections, layouts. Without one framework, each would grow its own storage, its own
defaults and its own export, and none of them would survive upgrades, move to a new device or
sync cleanly.

What others do (see docs/09-ux-principles.md for sources):
- **Raymarine LightHouse:** "Save settings" writes one `.lh3` file to a memory card; restoring
  replaces everything and reboots. User data (markers, routes, tracks) is exported separately,
  as GPX. All or nothing, one boat, one device.
- **Garmin:** user data shared over the marine network or a card; settings backup to a card.
- **Signal K server:** an *applicationData* API storing JSON per application **and per version**,
  in a boat-wide ("global") or per-user namespace. The closest thing to a standard for
  sharing settings between screens on one boat.
- **OpenCPN:** one INI-style config file per install; carrying it between versions or machines
  is by hand.

The lesson: separate *what kind* of setting it is (whose and where it applies) from *how* it
is stored, and version the format from day one.

## Decision (proposed)

### 1. Settings live in the core, with a schema
`chartcore` owns every setting (hard rule 4: the core is the single source of truth; shells
show and change, never store). Each setting is declared once in Rust, in one registry:

| Field | Example | Why |
|-------|---------|-----|
| `key` | `boat.draft` | Stable, dotted, never reused for a different meaning |
| `type` | length, depth, speed, angle, bool, choice, text, duration, position | Drives validation and the editor control |
| canonical unit | metres, m/s, degrees true | **Stored in SI / canonical units only.** Display units are themselves settings, so changing feet ↔ metres never rewrites other values |
| `default` | `1.8` | Code, not stored: users who never touched a setting get improved defaults on upgrade |
| range / choices | `0.0..=10.0` | Checked in the core; a bad value is refused with a reason |
| `scope` | user / boat / device (below) | Where it applies and where it travels |
| `advanced` | true/false | Hidden from default paths (NFR-USE-005) |
| `since` | schema version that added it | For migrations and "what's new" |

The shells read the registry through the state API (labels, ranges, units, choices), so a
setting's limits are defined once, not three times (Rust, QML, Compose).

### 2. Three scopes, resolved in order
A setting belongs to exactly one scope, chosen by *who it describes*:

| Scope | Describes | Examples | Travels with |
|-------|-----------|----------|--------------|
| **User** | the person | units, language, lat/lon format, palette preference, "Easy view" text size | the sailor, to any boat or device |
| **Boat** | the vessel | name, draft, air draft, beam, safety depth, alarm thresholds, data connections to the boat's instruments, chart areas wanted | the boat; goes with its profile to another device (export/import) |
| **Device** | this screen | brightness, per-screen palette override, layout and panels, serial port paths, window size | stays on that device |

Effective value = device override → boat → user → built-in default. Most settings live in one
scope only, with no override, to keep this simple; the override chain exists for the few that
need it (e.g. palette: boat-wide night mode, but the nav-station screen stays on dusk).

**Not settings:** routes, markers, tracks (user *data*: GPX, FR-NAV-007), installed charts
(re-downloadable; the boat profile records *which areas*, not the files) and caches.

A device can hold **several boat profiles** (own boat, a charter, a friend's delivery) and one
is active. Each boat and device has a random ID, so imports and sync know what they're merging.

### 3. Storage: SQLite, sparse
In the `store` (docs/03-architecture.md; SQLite in WAL mode, NFR-REL-002), one table:
`settings(scope, owner_id, key, value_json, changed_at, changed_by_device)`. **Only values
that differ from the default are stored.** Writes are transactions, so a power cut never leaves
half a change. The schema version is in SQLite's `user_version`.

### 4. Versioning and migration
- A single **settings schema version** (integer), raised whenever a key is renamed, removed,
  split or changes meaning. Adding a key with a default doesn't need a migration.
- **Migrations** are ordered Rust functions `vN → vN+1` (rename, convert, split, drop), run on
  the store at start-up and on any imported file. Each comes with a test that loads a frozen
  file from that version (`testdata/settings/v1.json`, ...) and checks the result.
- **Forward compatibility:** a key the running version doesn't know (from a newer version's
  export, or sync) is **kept untouched**, not dropped, and written back out on export. A
  downgrade loses nothing.
- Never: reuse a key for a new meaning, or store display-formatted strings.

### 5. Export / import: one readable file
`*.chartplotter-settings.json`:
```json
{
  "format": "chartplotter-settings",
  "schema": 3,
  "app_version": "0.4.0",
  "exported_at": "2026-10-18T15:00:00Z",
  "user":   { "units.depth": "feet", "units.speed": "knots" },
  "boats":  [ { "id": "6f1c…", "name": "Wind Dancer",
                "settings": { "boat.draft": 1.8, "boat.safety_depth": 3.0 } } ],
  "device": { "id": "a9e2…", "settings": { "display.brightness": 0.6 } }
}
```
- The user picks what to include: *my preferences*, *this boat*, *this screen*. Moving to a new
  boat = export "my preferences" only.
- A **backup** is a zip of that file plus user data as GPX (routes, markers, tracks), like
  Raymarine's settings + GPX, but one file.
- Import shows what will change in plain words ("Draft 1.5 m → 1.8 m; 12 more") before applying,
  and never touches settings it doesn't mention.
- **Secrets are never exported by default** (Wi-Fi or account passwords, tokens).
- JSON so it's readable, diffable and fixable by hand; the core validates everything on import.

### 6. Sync-ready, not sync-dependent
Each stored value carries `changed_at` and `changed_by_device`, so two copies merge **per key,
last change wins**. That's enough for:
- **Online sync (later, optional):** the same per-key records go to any store. Nothing requires
  an account or internet (hard rule 3, Vision §1.5).

### 7. Changing settings
- Through the core's commands like everything else: `settings_set {key, value, scope?}`,
  `settings_reset {key | section}`, `settings_export {...}`, `settings_import {...}`. The state
  stream carries effective values and a version number that bumps on change.
- *Core-only settings:* the route, its hazards, its leave time and the
  anchor (`settings::CORE_ONLY`) are kept here so they survive a restart, but they are the
  core's state. Only their own commands (`route_*`, `anchor_*`), which check what's written,
  change them; `settings_set` and `settings_reset` refuse them, and the state's values leave
  them out (the shells see them as `route` and `alarm.anchor`). The core reads them once per
  change into typed values.
- **Changes apply at once**: no OK/Apply/Cancel (docs/09-ux-principles.md). Undo instead of
  confirmation for ordinary settings; confirmation only for resets and imports.

## Consequences
- ✅ One place to add a setting: declare it, and storage, validation, export, migration and
  sync come with it.
- ✅ Settings survive upgrades, move between devices and boats, and can sync, without a cloud.
- ✅ Defaults can improve in later versions for everyone who hasn't changed them.
- ⚠️ Discipline: every setting needs a scope decision and keys can't be casually renamed. The
  registry and migration tests make that visible in review.
- ⚠️ Three scopes is more than most apps have. Mitigation: the UI doesn't show scopes; the
  user sees "Boat", "Display", "Units" sections, and export asks plain questions.

## Choices made with it
- **Three scopes** (user, boat, device), rather than boat and device with the user's added later.
- **Several boat profiles per device,** for charters and deliveries.
- **Chart areas belong to the boat profile,** so a new screen on the boat can offer "Get the same
  charts".
- **Built before the next settings appear** (palettes, units, alarms), when it's cheapest: the
  registry and SQLite storage first, with safety depth, chart area and units as the first users;
  export and import next.
