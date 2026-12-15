# ADR-0009: Saved data: markers, routes and tracks as GPX files

- **Status:** Accepted 2026-11-07.
- **Related:** FR-NAV-005, -006, -007, -013, -014, ADR-0006 (settings; user data is not
  settings), hard rules 3 and 5.

## Context

Markers (FR-NAV-014) and the route (FR-NAV-013) were kept in the settings store as JSON text
(`nav.markers`, `nav.route`), which ADR-0006 says user data shouldn't be. Saving and opening
several routes, recording tracks (FR-NAV-005) and import/export as GPX (FR-NAV-007) need a
place of their own. The choices:

- Keep them **as GPX files** rather than in a database: the same format as export, so a backup
  is just those files (ADR-0006's backup is "settings + user data as GPX").
- Tracks are started and stopped **by hand** (Record track on the boat's card, Stop on a chip).
- A **Storage** item on the left rail, where saved routes, markers and tracks are loaded back
  onto the chart, imported and exported; the route bar only saves.
- Good default places for the files on each platform, a USB drive on the Pi.
- Names made automatically from the date and time, **with the year**, and place names when
  they're known.

## Decision

### 1. Where
- A **`saved` folder beside the settings file** (`<app data>/saved`; a test run's `--settings`
  gets its own): `markers.gpx` (all markers; those cleared from the chart are listed in
  `markers-cleared.txt`, by position and time dropped), `routes/` and `tracks/` (one GPX file
  each).
- The core owns these files (`chartcore::saved`); shells see them through the state stream and
  change them with commands (hard rule 4). Reading and writing GPX is the **`gpx` crate**, which
  never panics on a bad file (hard rule 5: tests, a property test and a fuzz target).
- Each file is written whole to `<name>.gpx.part` and renamed over the old one, so a power cut
  leaves the old file, not half a new one.
- A track being recorded is appended to as it grows, in a form that survives a power cut, and
  becomes a GPX file when it's stopped (§6).

### 2. What's in a file
- **GPX 1.1.** Markers are waypoints (`wpt`), routes `rte` of `rtept`, tracks `trk` of `trkseg`
  of `trkpt` (docs/11). Times are UTC.
- A marker's icon is written twice: our own name in `type` (`fish`, `crab_pot`, ...: read back
  exactly) and a common symbol in `sym` (Garmin's names: "Fishing Area", "Anchor", "Danger
  Area", "Diver Down Flag 1", "Flag, Blue", "Waypoint"), so other apps show something sensible.
  A file from another app with only `sym` gets the nearest icon (anything with "fish" is Fish,
  "anchor" Anchorage, "danger"/"hazard"/"obstruction" Obstruction...), else a plain marker.
- What the `gpx` crate doesn't use (extensions, elevation, links) is skipped on reading.

### 3. Names
- Made from the date and time, always with the year: "Track Nov 7, 2026, 10:25–12:40",
  "Route Nov 7, 2026, 10:25". Where the installed charts or the tide and current stations name
  a place near the start and the end, those go in front: "Shilshole Bay to Port Madison, Nov 7,
  2026". Offline only (hard rule 3). Renamed by the user at will.
- File names start with the date and time so they sort: `2026-11-07 1025 Shilshole Bay to Port
  Madison.gpx` (characters a file system refuses are left out).

### 4. Import and export
- On the **Storage** page, a section per kind down the left, as Settings, each with its own
  Import and Export. **Export** writes one GPX file of what's chosen (`OpenWater 2026-11-07.gpx`).
  **Import** reads one, shows what's in it, and adds it: a file read for importing lists
  everything in it, and the section adds only its own kind.
- The core (`transfer.rs`) reads a file into the state's `import` (what's in it: routes,
  tracks, markers and how many are new), adds the indexes chosen (routes and tracks as new
  files, named from the file's or the points' time; waypoints as markers, each ticked on its
  own, skipping any within about a meter of one already there), and exports chosen ids and
  marker indexes into one file. A file over 64 MB isn't read.
- **Where files go:** Import and Export start in the folder last used on this device (setting
  `files.folder`; empty: `Documents/OpenWater`). The Storage page doesn't show that folder: it
  lists what's kept in the app, not that folder's files, and the dialog or the list says where
  it is.
- **Windows:** its own Open/Save dialogs, which reach every drive (`FilePicker.qml`, loaded only
  on Windows so the Pi needs no QtQuick.Dialogs); the folder of a file picked there is
  remembered.
- **Android:** the system file picker.
- **Pi, F10R and Linux:** no desktop dialog on a kiosk, so Import and Export open a list in the
  app (`places.rs`; `--in-app-files` shows it on Windows too, for testing):
  - a button for **This device** (the user's home, opened at the folder last used) and one for
    each drive, opened at its top. The list says where it is ("This device / Documents /
    OpenWater"); a place's folders are gone into and **Up** goes out, never above its top. A
    folder on this device imported from or exported to is remembered; a drive's isn't, as it's
    taken away;
  - Import lists the folder's GPX files, newest first, and a tap reads one; Export shows the
    file's name (dated, " (2)" if taken) and **Save here**. Only the folders and files scroll,
    so the list's buttons stay on a small screen;
  - drives are USB drives (found by `lsblk` while the list is open, on a USB bus: the Pi's SD
    card is "hotplug" too, so that alone isn't enough) and **SD cards** in a slot
    (`/sys/block/<disk>/device/type` is "SD"; built-in eMMC, such as the F10R's, isn't
    offered), never a disk the system runs from (anything on it mounted outside `/media`,
    `/run/media` or `/mnt`: the Pi's own SD card, a USB SSD it starts from);
  - a drive not mounted is mounted with `udisksctl` (udisks2), as a desktop's file manager
    would. The app on a kiosk runs without a seat, so the package carries a polkit rule letting
    `plugdev` mount and unmount (`50-openwater-drives.rules`, and `udisks2` in its Depends).
    Closing the list unmounts the drives the app mounted, so after an export it says "You can
    take out the drive now."; a drive a desktop mounted is left as it was;
  - a Windows (NTFS) drive taken out without ejecting it is marked "dirty" and Linux won't
    mount it to write; the app mounts it read-only then (import works, Save here is off) and
    says how to fix it: eject it on a Windows PC.
- **Dashboards:** Storage has a **Dashboards** section between Markers and Charts. No other app
  reads dashboards, so GPX has no place for them: the file is our own, `.owdash`: JSON
  `{"format": "openwater-dashboards", "version": 1, "dashboards": [...]}`, each dashboard as
  setting `dashboards.list` keeps it (`settings::dashfile`; fuzzed, `fuzz.sh settings
  dashfile`). Reading checks each dashboard as the setting does and leaves out one that fails,
  saying how many; a file of a later version isn't read; a file over 4 MB isn't read. The core
  reads and writes the file (`transfer.rs`, by the extension); the app adds what's ticked
  itself, with new ids and names made unique ("Sailing (2)"), up to the 20 the setting holds,
  as only it can keep the Default dashboard made for its screen.
- The Dashboards list is the dashboards in their swipe order, each with the grid it was built
  on and the screen that is roughly (cells of about 1 cm: "Built on a 50 × 29 grid (about a 23″
  screen)"). A row is dragged to another place by the dots on its left, as a connection is; a
  row picked has Show, Hide (Unhide), Rename and Delete. A hidden dashboard is kept but doesn't
  swipe on the Dashboard page (`"hidden": true` in it); the ones that do carry a "Shown" chip,
  as routes, tracks and markers on the chart carry "On the chart". The last one shown can't be
  hidden, and an imported one is always shown.
- Under the sections, the space used counts the **weather** forecasts kept too (`weather/`
  beside the settings file).

### 5. Routes
- The route **on the chart** (the one being edited and followed) stays in the settings store as
  working state (`nav.route`), like a document open in an editor; the saved routes are the
  files. Clearing the route on the chart (**Clear route**) leaves its file.
- The route bar's Settings dialog has **Save** and **Save as**. The first Save, and Save as, ask
  for a name, offering the automatic one, and write it to `routes/`, linking it
  (`nav.route_saved`); after that, Save updates the linked file without asking, and is inactive
  while nothing has changed. Below a line, the dialog shows the saved route's name in bold,
  "Changed since it was saved." when it has (the core compares it with the file:
  `route_unsaved`), and "Saved." only right after saving, until the dialog closes.
- Saved routes are opened, renamed (in the file and its file name, which keeps the date) and
  deleted on the **Storage** page, with the markers (Show on the chart, Delete). Opening one
  puts it on the chart in place of the route there, shown whole.

### 6. Tracks
- `chartcore::tracks`. **Record track** on the boat's card; a chip at the bottom of the chart
  shows the distance and time, with **Stop** (asks first: Confirm).
- A point is taken each time the boat has moved `boat.track_spacing` (20 m) from the last,
  checked every 2 s, so a boat at anchor adds nothing. Points are appended to
  `tracks/recording.log` ("start <unix>", "seg", "<unix> <lat> <lon>"); a restart resumes it as
  a new segment, and a torn last line is skipped.
- Stop writes the GPX file, named as a route is (places near the ends and the date), and
  removes the log; under 2 points, nothing is kept. The app then shows the name, with Rename and
  Skip rename: saved first, so closing the dialog or the app loses nothing.
- Saved tracks are listed in Storage; **Show on the chart** draws one (in yellow) and moves the
  chart to it. A shown track stays until cleared: **Clear from the chart** in Storage, or on the
  card a tap on its line opens; a track just stopped stays shown. Which are shown is kept in
  `tracks/shown.txt`, so it survives a restart. The shell fetches the lines (`tracks_json`) when
  `tracks_version` changes, not in every state.

### 7. Moving in
Markers kept in `nav.markers` move into `markers.gpx` the first time the app opens with a
version that has the file; the setting is then emptied (the key stays, read only for this).

## Consequences

- One format inside and out; a user can copy the `saved` folder to back up or move their data.
- Reading every track file at start is fine for a season's tracks; a very long history may later
  want an index (a small cache file), not a database.
