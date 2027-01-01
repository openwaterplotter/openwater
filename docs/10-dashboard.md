# 10. Dashboard — a grid of tiles

> **Status: design agreed, built on every platform.** The decisions in §10.12 change §10.6, §10.9
> and §10.10. It turns the
> placeholder **Data** page into **Dashboards** (R2, "instrument panels", FR-DAT-011). Open
> choices are in §10.11 and Q22: don't settle them silently.

## 10.1 The idea

The Data page becomes the **Dashboard**: a canvas of **square cells, about 1 cm × 1 cm on the
screen**. **Tiles** (code: widgets) are placed on it. Each tile has a shape in cells (across ×
down); some can be made wider or taller. Tap an **empty cell** and a dialog lists the tiles; those
that won't fit in the free space, or that this device can't run, are **disabled**, with the
reason. A **lock** on the whole grid: unlock it, move tiles, add, delete and configure them, lock
it again. A dashboard can be saved, exported and shared. A **time slider** moves the clock
forward or back so you can see the tide, the sunset, or a ghost boat's progress, with every
calculated value reading the shifted clock.

The real work is the **match**: what data this boat has, to the tiles that can show it, laid out
to fit the screen.

## 10.2 Words

| Word | Meaning | Note |
|---|---|---|
| **Dashboard** | The page, and one saved arrangement ("Sailing", "At anchor"). | Rail label **Dashboard** (9 letters, fits the 88 px rail). Replaces **Data**. |
| **Cell** | One grid square, about 1 cm. | Also the 9 mm minimum touch target (FR-UI-004). |
| **Tile** | One thing on the dashboard: a number, a gauge, a graph, the chart. | **"Tile"** on screen, in the docs and in the code (`*Tile.qml`, `tiles`). Not *widget* or *panel* (what Signal K's Kip, iOS and Grafana call the same idea). |
| **Channel** | One stream of values: speed over ground, apparent wind angle, house battery volts, tide height. | §10.4. |
| **Source** | Where a channel comes from; sorted into categories (§10.4). | |
| **Clock** | The one clock all calculated data reads: the real time plus the slider's offset (§10.7). | |

## 10.3 The grid

- **Cell size is physical.** Columns × rows = screen size ÷ ~1 cm, so a tile is as big on a 7in
  screen as on a 24in one. Qt reports the screen's physical size (Compose has `Density`); where a
  monitor reports it wrongly, a **Display → Grid size** setting (small, medium, large) under
  Advanced fixes it.
- **No scrolling.** The grid fills the page exactly, so a dragged tile, a panned chart and a
  scrolled page never fight. A layout larger than the screen is reflowed (§10.6).
- Examples (approximate; the rail takes the first 88 px, so a column or two fewer):

| Screen | Grid |
|---|---|
| Pi 7in touchscreen 800×480 | 15 × 8 |
| 10in panel PC (F10R) 1280×800 | 21 × 13 |
| 24in, 1080p | 53 × 29 |
| Phone, portrait | 7 × 15 |

## 10.4 Data: channels and sources

The core exposes a **catalog of channels**, and tiles bind to *kinds* of channel, not to a
device. Hard rule 4 holds: the core never draws; it delivers channels, history and values at a
time through the state stream and commands, and each shell (Qt, Compose, later the browser)
draws the tiles.

A channel has: an **id** (proposal: Signal K paths, `navigation.speedOverGround`,
`environment.wind.speedApparent`, `electrical.batteries.house.voltage`, one naming scheme for
NMEA 0183, NMEA 2000 and Signal K sources, see `docs/03` §3.3.1a), a **dimension** (speed, angle,
voltage, temperature, depth, percent, height), a **category**, its source and age, and a
**quality** (live, stale, none). Units come from the user's Units settings; a tile never
hard-codes knots or feet.

**Categories**. Every channel has exactly one, and every list of channels
(the Add-a-tile dialog, the graph's channel picker) can be **filtered by category**, and by
"available now":

| Category | What | Examples |
|---|---|---|
| **Internal** | The plotter itself and the clock. Needs nothing outside. | Time and date, plotter CPU, memory, temperature, battery on Android |
| **Sensor** | Live from the boat: GPS, NMEA 0183/2000, Signal K. | SOG, COG, heading, depth, wind, water and air temperature, battery volts and amps |
| **Calculated** | Made by the core from other channels or from the clock. Follows the Clock (§10.7). | True wind, sunrise and sunset, moon phase, tide height and current at a place and time (from Offline data), ETA, the ghost boat |
| **Offline** | Data downloaded earlier and kept on the device. | Tide and current predictions (harmonic constants), chart notes |
| **Live Internet** | Needs a connection right now; an optional convenience (hard rule 3). Shows its age, and "not connected", never blocks. | Weather and forecasts, observed tide gauges, a webcam |
| **User** | What the user supplies. | Picture frame, a note, a manual reading (fuel left) |

Tides and currents are being built regardless, so their data and
calculations arrive as **Offline** data feeding **Calculated** channels; the tiles are a
presentation of that work, not extra work. (Where the constants come from, and their licence, is
part of that task, `docs/08`.)

**History.** A line graph needs the past. The core keeps a **ring buffer per channel in memory**
(e.g. 1 s samples for the last 10 min, 1 min samples for the last 24 h), with a fixed budget (the
2 GB Pi 4 is the reference), only for channels a tile has asked for. **Whether history is also
written to the file system is a setting of the tile**: *Memory only*
(default) or *Keep on disk* for a span (a day, a week, a month, until I clear it). The core takes
the longest request per channel. Disk history goes to its own file in the app data folder, not
the settings file, written in batches every few minutes and capped in size so an SD card isn't
worn out (NFR-REL). It is also the start of a voyage log. *As built:* the graph's
history is kept by the dashboard page in memory only, 720 points at each spacing, lost on restart
("it can all be lost on restart"); nothing in the core or on disk yet (§10.12, Graph).

## 10.5 Tiles

Each tile declares: **needs** (channels, by dimension or id), **sizes** (fixed, or min and max
width and height, and which way it resizes), **platform needs** (§10.8) and **options** (which
channel, units, range, title, and the history choice above). A first catalog:

| Tile | Needs | Size (cells) |
|---|---|---|
| **Chart** (the chart in a region, with everything the Home chart does) | position | resizable, min 6 × 4; **two per dashboard** (was one, §10.9) |
| Number: SOG, COG, heading, depth, water temp, voltage… (*built*: Number tile with its looks, gauge and graph; §10.12) | one channel | 3 × 2; wider shows a label and a trend |
| Time and date (local or UTC) | the Clock | 3 × 2 |
| Sunrise and sunset, moon phase | position, Clock | 3 × 3 |
| **Tide**: height now and a curve for the day, next high and low | tide station | 4 × 4 |
| **Current**: speed and direction, slack and next turn (the place within 10 nm of the boat; an arrow north up, the speed or "Slack", "toward 205° T", and "Slack at …" or "Strongest 3.1 kn at …", no flood or ebb words; its own answer, `current_view`, so the chart's card keeps its own) | current station | 3 × 3 |
| **Arrival time / ETA**: when the boat gets to the end of the route or the next route point (the tile's choice): the time of day large, "in 34 min · 2.8 nm" under it (left out on a tile too short for it); following, at the boat's speed (route.rs `final_eta_s`, `next_eta_s`); before, the whole route at the cruising speed | the route | min 3 × 2 |
| **Timer**: a countdown, 1 min to 1 hour, set up on the tile; listed in the Add dialog under both Tools and Clock; Start/Pause and Reset on it, a ring emptying. **One timer for the boat** (`chartcore::timer`, commands `timer_set`, `timer_start`, `timer_pause`, `timer_reset`): every timer tile and screen counts down the same; real time, not the timeline's. At zero it sounds with the alarms and shows "Timer: time's up" on the alarm card (alone, it sounds like an alarm clock, four quick beeps a second, not the danger alarm; `alarm.clock_only`), and the tile flashes red with Silence. Kept in memory: a restart forgets one running (a tile gives the timer its length again) | nothing | min 3 × 3 |
| **Follow route** ("a tile that is just the button so we can arrange things how we like"): the route bar's Follow / Stop as a tile (`FollowTile`), under Clock beside Arrival time; "No route", grayed, without one. Nothing to set up; a tap on it is the button's, never the controls' | nothing | min 2 × 1 |
| **Crew overboard** (FR-NAV-010): the chart's MOB button as a tile, all of it the button; pressed, it opens the Chart page with the way back. While one is on it's dark, with the time since. Nothing to set up | nothing | min 2 × 2 |
| **Tide times**: the next highs and lows at the station within 50 nm, as many as fit, the next in bold | tide station | min 3 × 2 |
| **Depth with tide**: the depth sounder's depth; with the timeline moved, the depth then: the depth now plus how much the tide will have risen or fallen (the nearest station), labeled "Depth at 6:39 PM" | depth, tide station | 3 × 2 |
| Temperatures, outside and inside | temperature channels | 3 × 2 |
| True wind, apparent wind (number) | wind channels | 3 × 3 |
| **Wind gauge** (angle and speed, both) (*built*: the Wind tile; §10.12) | wind channels | square, 4 × 4 up |
| **Compass** (heading, COG, bearing) (the Direction tile, and the Wind tile's Compass look; §10.12) | heading | square, 4 × 4 up |
| **Battery** (volts, amps, state of charge, time left) (*built*: the Battery tile; §10.12) | electrical channels | 3 × 3 or 4 × 2 |
| **Line graph** (*built in part*: a Number tile's Graph look, one value; several lines, longer spans and disk history not yet) | **any** numeric channels, one to six lines | resizable, min 4 × 3 |
| Plotter CPU, memory, temperature (the This plotter tile, rings) | Internal | 4 × 3 |
| **Picture frame** | a picture the user chose | resizable |
| **Picture** (the picture frame above): a picture the user chose, an optional caption; and a dashboard's **background picture** (chosen on Style → Picture, shown with Style → Colors → Background **Picture**, a third choice beside Same as tiles and Different, grayed until a picture is chosen). Both are framed with one control (`PictureFrame.qml`): in the setup, a small frame of the tile's or the screen's shape where a drag moves the picture and a pinch or the mouse wheel zooms it (no buttons for all of it or filled: the hand does that); kept as `[zoom, px, py]` (tile `frame`, style `picture_frame`; zoom 1 fills, less shows more down to all of it, at most 5; the picture's point at the center), so any frame of that shape shows the same. Chosen with Windows' Open dialog, or the app's list of places elsewhere (as Import; each picture shown small). The core keeps a copy (`chartcore::pictures`, command `picture_add`): PNG or JPEG by its first bytes, at most 25 MB, named by its content in `pictures/` beside the settings, so a drive taken out leaves it. Not yet: pictures in a dashboards file, nor removing ones no dashboard uses. | nothing | min 2 × 2 |
| **Text**: a message the user types, an optional heading; left, centered or right (the justify buttons, as Style's); **Text size** Best fit (as large as fits) or chosen (12 to 120 px, slider or typed); **Box** Show or None (no border or background: a heading over a group of tiles, a dashboard's title); for notes and instructions too; under "Text and pictures" | nothing | min 2 × 1 |

Any channel that changes over time can go in a line graph: choose the channels (a list that can
be filtered by category), the span (5 min, 1 h, 24 h, or what the disk history holds) and each
line's color. Lines of the **same dimension share an axis**, others get their own side.

A tile shows; the alarm system (R2) warns. A depth or battery tile may draw a limit line from
the settings, but must not be taken for the warning.

## 10.6 Locking, editing, saving, sharing

**The lock is for the whole grid, not for a tile**: one padlock on the page.

1. **Locked** (the default): nothing moves; a tap does what the tile does (the chart pans, a
   graph shows a value).
2. **Unlock**: the grid is drawn. Now you can **move** tiles (drag, snapping to cells),
   **resize** them by their handles where allowed, **delete** them (a clear ✕ on each), **add**
   one (tap an empty cell: the **Add a tile** dialog, with category filters and the disabled
   ones explained), and **configure** one (tap it: its options: channel, units, range, history,
   size). A move that would overlap is refused (the tile goes back), not pushed around.
3. **Lock** again, and the changes are kept. Closing the app while unlocked locks it.

More:

- **Several dashboards**, named ("Sailing", "Anchor", "Engine"), switched from the page header.
- **A first dashboard nobody has to build** (hard rule 6). On first use the app makes one from
  what the boat has: a chart and speed and heading for a boat with only a GPS, wind and depth
  where there are sensors. A new sensor appearing offers to add its tile. A blank grid is for
  people who ask for one. Ready-made templates ("Cruising", "Anchor watch") come with the app.
- **Format:** one **JSON** document, versioned: name, grid size it was made for, tiles (type, x,
  y, width, height, options, channel bindings, history choice). The picture is embedded
  (downscaled, size-capped). Stored by the core with the settings (ADR-0006); the same file serves
  the Qt and Android shells (ADR-0005).
- **Reflow.** A layout made for one grid size opens on another by keeping the **order** (left to
  right, top to bottom) and re-placing each tile as large as it was, or smaller down to its
  minimum; what can't be placed (too big, or not possible on this device, §10.8) is parked in a
  "doesn't fit" tray, not lost. A layout kept per device class (landscape 7in, portrait phone)
  avoids most reflow.
- **Export and share:** export and import one dashboard as a file (FR-UI-006 covers all settings),
  by the system's share sheet on Android. *Built:* Storage → Dashboards lists
  them in swipe order (dragged by a grip to reorder; Show, Hide/Unhide (a hidden one doesn't swipe; the others are
  marked "Shown"), Rename, Delete, the grid each was built on), and
  exports the ones ticked into one `.owdash` file, imported the same way (ADR-0009 §4). A shared file holds **no** boat identity or position;
  the dialog says what it contains. A community gallery is not planned (a hosted service, and
  moderation).

## 10.7 The time slider

A **time slider** shifts the **Clock** by an offset so you can see what
happens later (or earlier): the tide rises, the current turns, the sun sets, a **ghost boat**
makes progress along the course.

- **One Clock.** The core has a single clock service, `now = real time + offset`, and **every
  calculated value reads it**: sun and moon, tides and currents, the route's ETAs, the ghost boat,
  forecasts. Code that computes anything from the time must not call the system clock itself
  (a review rule for these crates). The offset is **0 almost always**.
- **What it shifts, and what it doesn't.** *Calculated* and *Offline* channels follow the Clock.
  *Sensor* and *Live Internet* channels are the present and cannot be moved: while the offset is
  not 0 their tiles are shown dimmed and labelled "live", never as if they were predictions.
  The time-of-day tile shows the shifted time. Alarms (look-ahead, depth, anchor, MOB), logs,
  history and NMEA output **always use the real time**, never the Clock.
- **The ghost boat.** Own-ship stays where the GPS says. The ghost is the boat's expected
  position at the shifted time: along the route from route point 1 if there is one, even an old one (following,
  from the boat), always at the boat's average speed setting (that setting is how you control it), else on the course line while moving. It is only ever drawn as a ghost.
- **Where.** a **bar across the bottom of the screen** (the chart, and the
  dashboard, which may reserve its bottom edge for it), shown on demand. It **pushes everything
  up**: the chart and the other controls get a smaller screen while it is open, nothing is drawn
  over it. in the bar, the selected time (tap: the date and "Back to now"),
  then a timeline that moves under a line pinned at its left, with route points at their arrival
  times from a leave time you drag, and a small close button. On a dashboard, a tap on a route point
  only moves the time. No long presses: flick or drag it. The time shifts only while the bar
  is open; closing it returns to now. The route bar is at the top, so the two don't meet. A
  clear, always-visible label while it is not 0 ("Showing Tue 18:40, +3 h 20 min  [Now]"), on
  every page, so nobody mistakes a prediction for the present. while it is
  not 0 the chart also gets a **soft tint and hazy fringe around its edges**, like a flashback
  in a film, so it can't be missed on the chart itself. Range from now to a year on
  (never before now, and as good as endless for a plan; a date picker for jumps later), 5-minute steps.
- **Never stuck.** The offset is not saved: it is 0 at each start, and it returns to 0 after a
  chosen time without a touch (a few minutes; default 5, a setting). The
  ghost boat is wanted exactly as described above.
- **Later: replay.** For past times, tiles backed by history (§10.4, memory or disk) can show
  what was recorded; the same slider scrubs back through the voyage.

## 10.8 What this device can't do

Reasonable to disallow what a platform can't handle. Each tile declares what
it needs; each device reports what it has, and the Add-a-tile dialog **disables** a tile the
device can't run, with the reason in words ("Needs more memory than this device has", "Not
available on this device"), as it does for no space or no data.

- **Platform:** Pi CPU temperature and throttling, a battery on Android and laptops, a USB GPS
  where there is a serial port. A tile that needs one is disabled where it is absent.
- **Budget:** the chart tile (a second map surface, §10.9) and large graphs on the 2 GB Pi 4; a
  limit on the number of graph lines and history on disk where there is little storage.
- A layout imported from another platform keeps such a tile in the "doesn't fit" tray (§10.6)
  and brings it back where it is possible.

## 10.9 The chart on the dashboard, and the Home page

**Yes: if the chart is on the dashboard, the Home page's one need not render** (a large-screen user may do all their navigating from the dashboard). The rule is
**one chart instance at a time**, because a second MapLibre on the 2 GB Pi 4 doubles the tile
cache and the drawing:

- The **chart tile is the Home chart in a rectangle**: the same component, with everything it
  does (own-ship, routes and waypoints, tap-to-explain, the look-ahead, the offers and banners),
  parameterized by its region. Only one exists; it is created where it is shown.
- A **setting, "Start with the dashboard"** (or "Use the dashboard as Home"): the rail's Home
  opens the dashboard, whose chart tile is the chart. The full-screen Home chart is then never
  created. Without it, Home is the full-screen chart as today and the dashboard's chart tile
  (if any) takes the one instance while the dashboard is the page.
- **Today it isn't so:** `Main.qml` keeps the one map under every page, drawn over by Settings
  and the rest, so it renders while hidden. Pausing the map when another page covers it is a
  separate, small improvement worth doing first (idle frames, battery).
- A chart tile too small to use isn't allowed (min 6 × 4, and a size that would starve the map is
  disabled per §10.8).

## 10.10 Fit with what exists, and the order

- `Main.qml` "Data" placeholder, `NavRail.qml`, `docs/09` §9.3: the rail item becomes
  **Dashboard**; the page is a new QML component. The chart needs factoring out of `Main.qml` (the
  map, its touch handling and its overlays) so it can sit in a region (§10.9).
- `core/vessel`, `chartcore`: the vessel model is GPS-centered today. Channels, the Clock,
  derived values, system values and history are new core work (state stream and commands, FFI for
  Android).
- FR-MD-008 (a second display on the Pi runs the dashboard).

Suggested order:

1. **The Clock and the channel catalog in the core**, with the data a Pi has now (GPS speed,
   course, position, time) and system values; then NMEA 0183 instrument sentences (DBT, MWV,
   VHW…) (FR-DAT-011). In step with the tides and currents work.
2. **The grid and a few tiles** (numbers, time, compass), padlock, add, move, delete, configure, a
   default dashboard; replaces the Data placeholder. First thing a tester sees.
3. **Gauges, battery, tide and current tiles, the line graph** with the history buffers.
4. **The time slider and the ghost boat.**
5. **Save, several dashboards, export and import**, templates, history on disk.
6. **The chart tile** (after the chart is factored out and measured on the Pi 4), then **Android**
   (Compose renderers for the same catalog).

## 10.12 Decisions

These come after the rest of this page and win where they differ.

**Data.** The channel catalog of §10.4 is the Signal K-shaped store (`vessel::Store`, ADR-0008):
channel ids are its paths, NMEA 0183, Signal K and the GPS all land in it, and the connection order
picks the source. The dashboard reads it through the state stream; no separate catalog is needed
for the first tiles.

**Home stays.** The rail's **Home** is the plain full-screen chart, for working with the chart
without the dashboard in the way. **Dashboard** is its own rail item. (We may drop the plain Home
later if it feels unnecessary.) the **Dashboard is first in the rail and
where the app opens**; Home is renamed **Chart** and comes second. There is no setting for the
start page; a test of the map (`--bench`, `--view`, `--tap`...) starts on the chart.

**Several dashboards, switched by swiping or arrows.** A user can make any number of dashboards.
Swiping left or right switches between them, on tiles and empty cells (on a chart tile a swipe
pans the chart). **Touching a locked dashboard** (a tile other than the chart, or an empty cell)
**shows a control overlay**: ◀ ▶ to switch, the dashboard's name and dots for which one this is,
and the **padlock** to unlock (edit mode). It fades after a few seconds without a touch. A tap on
a chart tile does what a tap on the chart does.

**The chart dashboard is the best option.** The **Default** dashboard, made for the user, is
the chart, **one or two values** the boat sends that are worth a tile (a depth, then a wind speed, then speed through water...; speed over ground only
while it sends none of those, as the chart shows it: `DashLayout.defaultValues`), and a **Getting
started** tile (`WelcomeTile.qml`, type `welcome`) saying how to make the dashboard your own, with an
**Edit dashboard** button; unlocked, it lists the steps. The button doesn't unlock it itself: it brings up the controls with the padlock glowing (an orange ring that swells and
fades) and "Tap the lock to edit this dashboard" over it, for 12 s, so the user learns where editing
is. The chart's credit line stays off the controls while they're up. It's removed with its ✕
like any tile. **New dashboard → Chart and values** makes the same layout, Getting started
included, so that's how to get it back (it was under the Add dialog's Tools for a
day, and isn't any more). A new
install has a second dashboard, **Anchoring** (`DashLayout.anchoringDashboard`): the
anchor alarm with its chart, the wind's direction, depth, a chart, the tide, the sun and a timeline,
made on a 26 x 16 grid and scaled to the screen, with Fill the screen on.

**Charts: a component, possibly several.** The chart (the map with its route bar, timeline,
banners and buttons) becomes a component that can exist more than once:
- Each chart has its **own view**: position and zoom, following the boat or not, and **its own
  layers** ("Same as Home", the default, or its own choice: wind on in one and off in another).
- A chart is **drawn only while shown**: while a dashboard is on screen the Home chart isn't
  drawn, and a dashboard not on screen draws nothing.
- **More than one chart tile where the device can take it** (§10.8): the Add a tile dialog
  disables a second chart with a reason ("Needs a faster computer"). The limit is measured, not
  guessed; probably one on the Pi 4, more on a laptop. Nothing may be built that rules out two
  charts at different zooms, or one with wind and one without. For now, two on every
  device (below).
- Route editing and tap-to-explain act on the chart being touched. Alarms, the look-ahead and the
  boat are the core's and the same in every chart.
(This replaces "one chart instance at a time" in §10.9.)
*Built (step 1c-ii):* what a chart asks the core about its own view (wind barbs and
colors, current arrows, the tide its soundings use) carries the chart's **view name** (`"home"`;
a chart tile its own); the core keeps one answer per view (`chartcore::views::PerView`), the
state has them by view (`current_arrows`, `weather_barbs`, `chart_tide`, `enlarged`), and `view_close`
forgets a chart that's gone. The wind card's "forecast shown" follows the Home chart.

**Screens and windows that change size.** Cells stay about 1 cm; each stretches slightly so the
grid fills the window exactly. A bigger window has more cells, not bigger ones.
- Locked, what is there is scaled to match the screen or window at its longest side.
  Locked, a dashboard is shown on its own grid (as laid out,
  and as far as any tile reaches) with square cells scaled alike so the whole of it fits the window:
  the longer side fills it, the other leaves blank space past it (`DashLayout.scaledGrid`). Cells can
  then be smaller than 1 cm, and a tile smaller than its kind's least size (a layout made on a
  bigger screen); each tile clips what doesn't fit. Editing, it's this screen's grid, as below.
  *Open:* what editing should do with a grid bigger than the window.
  No scaling: a dashboard scaled down to fit reads badly. A dashboard is on this screen's cells, as many as the screen has or as far as a tile
  reaches (`DashLayout.fullGrid`), locked and editing alike; one bigger than the screen runs past
  its edges. **Move view** (a button by the padlock, only then) opens a picture
  of the whole dashboard, its tiles named, with a box the screen's size to drag over the part to
  show; it snaps to cells and is kept for this screen and dashboard (setting `dashboards.offsets`,
  Device; `clampOffset`). The edit bar's "N tiles are past the edge" went with it: nothing is.
  *Editing one bigger than the screen (from Android: a dashboard laid out with a
  tablet on its side couldn't be edited upright):* editing shows the whole dashboard, shrunk to fit
  under the edit bar both ways, with a dashed line where the screen's edge falls; every tile has its
  handles; a tap on one across the line sets it up like any other (it no longer
  shrinks it to fit the screen). Move view is for locked use, on Android too.
  *Smaller than the screen:* Style → Tiles → **Size**: **As made**, or **Fill
  the screen**: while locked, tiles that stop short of the screen's right or bottom edge are
  stretched to it (`DashLayout.stretchedGrid`: as many cells as they reach, each bigger); editing
  shows it as made.
- *Locked dashboard:* tapping **Dashboard** in the menu while it's open brings up
  the controls, with no hint (a dashboard filled by a chart has no empty spot to tap). The edit bar's **Hide dashboard** (was Remove, which
  deleted it) hides it as Storage → Dashboards does; deleting is there. Not on the last one shown.
- A dashboard has **one arrangement**, in cells from the top left, the same at
  every size (`DashLayout.layoutOf`, `withTiles`). In edit mode: **a bigger window** shows blank space to the
  right and below. **A smaller one cuts the dashboard off** at its edge: a tile across the edge is
  shown cut (`placeOf`), and whole while editing; a tile past the edge
  altogether isn't shown, is kept, and is counted in the edit bar ("1 tile is past the edge of this
  screen"). The saved grid reaches every tile, so one past a small screen's edge is kept. The
  Default dashboard, until it's changed, is still made for the size it's shown at. Old dashboards
  with a layout per size class show their latest. Working out a layout again for each size was
  tried and dropped: tiles moving and shrinking on their own were hard to follow.

**First slice: full editing, two tiles** (chosen over "look first, edit later"):
- Tiles: **a number** (any value the boat sends, with its name and unit) and **the chart**.
- The padlock and everything it unlocks: add (tap an empty cell), move, resize, delete,
  configure a tile; add, rename and delete dashboards.
- Several dashboards, swiping and the overlay; the Default dashboard; the resizing rules above.
- Saved by the core with the settings (§10.6 format).
More tiles (wind gauge, compass, tank and battery bars, time, graphs with history) come after.
*Built (step 2):* the rail's **Dashboard** page (`DashboardPage.qml`; layouts in
`DashLayout.js`, tested by `app-desktop/tests/tst_dashlayout.qml`). The boat's values come from the
core's state as `boat_values` (`vessel::Store::boat_values`): every number or text the GPS and a
Signal K server send, named in plain words (`vessel::describe`: known Signal K paths, others worked
out from how Signal K names them), most useful first, in SI units; the tile shows them in the
user's units (setting **Units → Temperature**, Fahrenheit or Celsius; engine pressures follow it, and
so does the barometer until **Units → Air pressure** is set to hPa, inHg or mmHg).
Dashboards are the setting `dashboards.list` (Boat), checked by the core
(`settings::registry::invalid_dashboard`); the one shown and each chart tile's view are this
screen's (`dashboards.shown`, `dashboards.views`). With none saved, the Default is made for the
window and saved once changed. A chart tile is a `ChartView` with its own view name
(`dash_<dashboard>_<tile>`), view, layers ("Same layers as Home" or its own) and start (where Home
is looking); it's made when its dashboard shows and destroyed when another does, and the Home chart
isn't drawn meanwhile. The look-ahead and ship alarms show over a dashboard too.
*A chart tile works as the Chart page does*, when the tap panel fits inside it:
at least 340 x 240 pixels (the panel is 320 wide at its narrowest, a phone's
width; the first limit, 5 cm, let it spread past a 210 px tile). Smaller, it's the map alone, panned
and zoomed, without the zoom level and the chart notice (the OpenStreetMap credit stays). Otherwise:
tap-to-explain, route editing and the route bar, the Layers button (a tile with its
own layers changes its own), the speed and tide chips, the chart's cards, chips and dialogs, all
drawn over the tile rather than the page (`Main.qml`'s `shownChart` and `chartArea`). The cards for
the whole boat (dangers ahead, a ship too close, notices) go across the dashboard.
*A chart tile on Android:* everything about the chart stays inside the tile,
drawn by the Chart page's own parts (`ChartOverlays`, `Drawer`). Following a route, the speed and
the next route point are in the strip at its top; the route's row is at its bottom. A tapped
spot's card takes half the tile and can be dragged no taller than the tile (at its side from
600 dp wide); the map moves so the spot shows, and back after. Alarms are the boat's, so they're
over the dashboard, above the menu. Under 340 x 240 dp there's only the map, where a tap does
nothing, and the way back to the boat. (*Before:* on a phone the card opened over the
instruments' half.) Its setup is a picture of each part, on or off, as in Layers, in place of the
picture with hide badges below: **Route**, **Route progress** (`route_bar`), **Info card**
(`info_card`, Android only so far), **Layers** (only with its own layers), **Zoom** (off on a phone
unless turned on), **Back to boat** and **MOB button** (`mob_button`, on unless turned off; on a
small tile too); and the wind's two, below.
*A chart tile's wind, and how a dashboard opens (Android; the dashboard looks the way the user
intends when it first appears):* each chart tile has its own wind, never the Chart
page's. **Wind button** (`wind_button`, on unless turned off) is whether it has the button, **Show
wind** (`wind`, off unless turned on) whether it opens with the wind; with only the second, the wind
always shows. How it's drawn and which forecast are every chart's. "Same layers as the Chart page"
is Ships, Tides and Currents. **What's set in a tile's setup is saved; what's changed on the chart
itself isn't** (its wind, its Layers): that goes when another dashboard or page is shown, or editing
starts, but not when the screen turns. (*Before:* Layers on a tile was saved, and one "Show on chart",
`map.wind_drawn`, hid the wind on every chart.) Tiles saved before keep the wind they showed
(the settings do it, `core/settings/src/wind.rs`, once when an older file opens and on each save
of the dashboards); one with its Layers button turned off gets no wind button. The desktop
follows: its setup is the same pictures (`ChartPartPicture.qml`), with two of its own,
**Speed** and **Timeline** (grayed, with the reason, on a chart too small for the timeline); a
tile's wind and Layers changes are `DashboardPage.chartsNow`; how the wind is drawn is every
chart's (`map.wind_style`).
*Editing on Android (from mock-ups):* the edit bar didn't fit a phone and the
handles covered the tiles. Now the **tools take the menu's place** (`EditTools`): **Add**, **Style**,
**More** (Rename, New dashboard, Hide) and **Done**, always in the same place. The tiles don't
move or shrink, except a dashboard bigger than the screen, which is shrunk to fit. A tap chooses a
tile: it's outlined, with a dot on each side to resize it by, and the tools are **Edit** (if it
has anything to) and **Remove**, which removes it at once, with **Undo** for 10 seconds while its
place is free. A tap on another chooses that; elsewhere, or Back, lets it go (Back again ends
editing). *The desktop keeps its own editing:* a tap on a tile sets it up, its ✕
removes it and its corner resizes it, as before; PC and Pi users liked it, and reaching for a bar at
the top to edit a tile was a long way with a mouse. Its edit bar had **Add** (where the tile
first fits) for a while; removed, a tap on an empty space adds a tile there. A drag moves a tile, chosen or not; a place that would cover another is refused. There
are no buttons for a tile's size and place (dragging does both). **Add** shows a picture of
each kind of tile in a sheet from the bottom, those that don't fit dimmed. It goes where it first
fits, or at the empty cell tapped; the biggest empty space has a **+**. The padlock still starts
editing.
*Style on the desktop and the Pi ("the style editor needs parity with
Android"):* the same sheet in place of the old dialog: at the side of a window at least 600 px wide
and wider than it's tall (400 px, half at most), else along the bottom (up to 63% of the height,
scrolling, not dragged); not dimmed, closed by its ✕ or a tap beside it; Android's underlined tabs,
names (Tiles, Background; Names, Text, Name, Value; the sliders, then Size) and pictures
(`StylePicture` in DashboardPage.qml draws Android's); the sliders orange with the number still
typed beside the name. The dashboard isn't shrunk to fit beside it.

*Style and a tile's setup on Android (from mock-ups; Style's tabs broke
"Picture" in four at 130% text):* both are a **sheet that leaves the dashboard in plain view**, not
dimmed, with its changes of style showing as they're made (`DashSheets.kt`). It's at the bottom, as
tall as what's in it up to 63% of the screen, dragged up for more (as the chart's drawer is); on a
screen wider than it's tall, and at least 600 dp, it's at the side (400 dp, half at most), with the
whole dashboard shrunk to fit beside it. Style has Google's underlined tabs: a name is never
broken, and they scroll where they don't fit. Choices are pictures (`DashLooks.kt`), words where a
picture can't say it, icons for left, center and right, and sliders; minus and plus are only for
the anchor's distance and an engine's red line, which need more care. A setup has **Cancel and
Save always in view**, above the keyboard too. It isn't closed by a tap beside it or a drag, which
would lose what's been changed (the dashboard looks like it can be touched); Style, which saves
each change, is. The list of values is a step of the same sheet, with Back. **An alarm shows above
the sheet**, or beside it, with its buttons. Names, questions and typed positions are still
dialogs. "Highlight when" is **Warning** (Off, Below, Above) on Android. The desktop's are as
before.
The cards made for the
Chart page's width (the route bar, the wind's key, the connection status, the chart banners) show
on a tile at least 440 pixels wide, the narrowest Chart page; on a narrower one they'd overflow it. Each chart has its
own view, layers and orientation: the Layers button on a tile changes that
tile's own layers (a tile kept in sync with the main chart's has none), and north up or course up is
kept with the tile's view (`dashboards.views`, a fifth field), not the Chart page's
`map.orientation`. A chart tile's setup opens as it's added. Without its follow
buttons a chart is north up, and only the button back to the boat shows, once it's been panned
away. In the setup, **Keep layers sync'd with the main chart**, turned off, has that chart's own layers
(Ships, Tides, Currents, Wind) indented beside a line as one group. Current arrows on every chart are kept 34 px apart, the strongest
current kept where several would touch (they piled up at zoom 10). Ships are drawn smaller zoomed
out on every chart (full size from zoom 10, 60% at zoom 7; one passing close stays full size), and
still ones are hidden below zoom 9 unless passing close (ADR-0008 §6). Not the
timeline button: a dashboard has its own Timeline tile instead (below).
*Two chart tiles a dashboard*, on every device for now (the Pi not yet
measured with two): the Add dialog says "Two per dashboard" after that. The one last touched is the
chart in use, the first until one is (`DashboardPage.activeChartTid`, set by a PointHandler over
each, which only watches): the window's tap panel, route bar, cards, chips and credit line follow
it; the other draws its map, boat and own buttons. *This plotter's own values:* the core (`chartcore::system`) samples the computer every 5 s, whatever page is open,
and gives them to the store as our boat's values under `environment.plotter.`: `cpu.utilisation`,
`cpu.core.<n>.utilisation`, `cpu.temperature` (none on Windows), `memory.utilisation`,
`disk.utilisation` (where the charts are) and `power` (the Pi's power and heat flags, in words),
the last two every 30 s. The frame rate was one for a day and was taken out:
the app draws only when something changes, so a still screen reads 0, a tile showing it made
frames itself, and a sample every 5 s misses the panning that matters; it stays on Settings →
About. *The plotter tile (chose "Rings" from three mock-ups):* **This plotter**
under Systems (`PlotterTile.qml`, type `plotter`): a ring each for CPU, memory and storage, amber
from 75 % and red from 90 %, and under them the CPU's temperature (amber from 70 °C, red from
80 °C, where a Pi slows itself) and, on a Pi, "Power OK" or its warnings in red. Set up like the
sun and moon: a label only. Signal K has no paths for the plotter itself; the words follow a Raspberry
Pi monitor plugin's (`environment.rpi.cpu.utilisation`). The value list groups them as "This
plotter". *NMEA 0183 instruments:* DPT, DBT, DBS, DBK, MWV, MWD, MTW, VHW, VLW, VDR, RSA, ROT, RPM, MDA, ALR and XDR are
read (`nmea0183`) and given as the Signal K paths a Signal K server would give them
(`vessel::from0183`; objects as their parts, `environment.current.setTrue`); XDR's names aren't
standard, so the usual ones are known (`vessel::xdr`: `ENGINE#0`, `FUEL#1`, `HOUSE#0`, `Barometer`,
`ROLL`...) and any other shows as `sensors.xdr.<name>.<quantity>`. A connection's "Receiving ..."
words come from those paths, so they name only what reaches the dashboard.
*Added:* each dashboard has a **Style** (edit bar), for all its tiles: colors
**Light** or **Dark** (dusk's colors, in the day too; the chart keeps the app's), names **Full** or
**Short** (sailors' abbreviations from the core, `vessel::describe::short`: SOG, COG, HDG, AWS, AWA,
TWS, TWD, STW, DBT, RPM, "HOUSE V"...; off by default, being jargon), and the layout **Standard** or
**Large** (larger names, the numbers below them as large as they fit: across a cockpit,
on a mast; stored as `far`). The value list has a search box and three orders (most useful, A-Z, by group), and
keeps its place as values update. Its switch **Show Signal K names** puts each value's Signal K
path under its name (off at first, remembered per screen in
`dashboards.signalk_names`); the search finds paths either way. Every touch on a chart tile is the chart's; a tap outside it
shows the controls. A tile may cover the whole grid (until then a cell was
kept free): tapping Dashboard in the menu while it's open shows the controls too.
*Percentage tile :* a level bar for any value whose kind is a percentage (tanks,
battery charge, engine load, humidity); the Add dialog offers "Percentage" and its value list shows
only those. **What a tile needs is asked when it's set up, never kept in the boat's settings**: a boat
may have no source for the value, so there's no page to fill in beforehand. A percentage asks for a
label and a limit to highlight (below or above a level; a start is suggested from what the value is,
e.g. a fuel tank below 25 %, a holding tank above 80 %). The answers are **remembered by value**
(setting `dashboards.remembered`, Boat, not on the Settings page), so the next tile for the same value
starts with them. A percentage is **shown as** a number, a bar or a circle (a ring that fills as the
level does, the number in it). A number tile asks for a label in the same dialog (also remembered).
Beyond its limit the level and number turn red and the tile says Low or High; it is a
mark on the tile, not an alarm (§10.5). This is the pattern for the tiles that follow: ask at setup,
remember by value.
*Wind tile:* a **Wind** tile in the Add dialog, shown as a **Dial** (needle, port/starboard sectors, the other wind as a ring marker), a **Boat** view (an arrow coming at the boat from where the wind blows), a **Half dial**, a **Strip** (a scale from 180 port to 180 starboard) or a **Big** number; the dial on a small tile is a mini. Setup asks the look, and **Apparent, True or Both** wind (with Both, every look draws apparent in orange with an "A" and true in blue with a "T"; with one, the other is a marker beside it)., and an optional label (default Apparent wind / True wind, AWA / TWA with short labels); remembered like the others (key `wind` in `dashboards.remembered`). A new tile starts at the size its look needs (a strip 8x3, a half dial 6x4, the others 4x4). It reads the Signal K wind values (`environment.wind.angleApparent`, `speedApparent`, `angleTrueWater` with `speedTrue`, or `angleTrueGround` with `speedOverGround`), from any connection or calculated (*True wind* below). The drawings are `WindArt.js`, on a canvas, in the mockups' own coordinates, scaled to fit.

*Average over (FR-DAT-014):* a wind sensor at the masthead swings with every wave, and so do its speed and angle; a compass and the speed swing too. The last question of a Wind, Direction or Number tile (not a graph, whose points are averages already) is **Average over**: Off, 5, 10 or 30 seconds (`average`; none is Off), a plain average of what came in that time. A new Wind tile starts at 5 seconds, everything else Off, and a tile made before there was the question stays as it was. Remembered by value like the other answers. It's each tile's own choice, so one can show the average beside another showing every reading. The core works the averages out (`chartcore::averages`), only those the tiles ask for: directions as directions (either side of dead aft averages to dead aft), and when the value comes back after a gap it starts afresh. A value that stops coming says Not updating as soon as it does now. The lowest and highest stay the value's own (the top gust, not the top average), and on the wind compass the winds are averaged while the card turns with the boat. In chartsim's rolling boat (5° each way at 6 kn, 12 kn of wind 60° off the bow) the apparent wind swings between 14 and 18 kn and 30° and 49°; over 5 seconds, between 15.4 and 16.4 kn and 38° and 43°.

*Compass ("a combo wind direction, speed, heading compass tile"):* a sixth look of the Wind tile, **Compass** (`CompassTile.qml`): a compass card turned so the bow is up, the heading in a dark box over the lubber line, both winds on the ring where they come from (apparent orange "A", true blue "T"), red and green arcs for 25° to 60° off the bow either side (the angles too close to the wind to sail), the route point headed for as its numbered circle with a line to it (while following), the course over ground dashed, and both wind speeds below. It reads `navigation.headingTrue`, and with no heading turns the card by the course over ground (the box says COG); with neither, north is up. It always shows both winds, so setup doesn't ask which; a new one starts 5x6. Not yet: north up (look B), a choice of the no-go angle.

*Needles, and lowest and highest ("a needle option for the single number group... a min and max value to use on the scale and then optional red/yellow/green range markers... a half circle and an 80 percent circle"; "numbered things should have a min/max value tracked in memory with a reset option"):* a Number tile's **Show as** is **Number**, **Half dial** or **Dial** (270°, open at the bottom where the number sits; `GaugeTile.qml`). A needle's setup asks the **scale** (from, to) and up to five **colored bands** (green, yellow or red, each from and to), typed in the user's units and kept in SI (`scale`, `bands`), so a change of units keeps them right. A new needle starts with what suits its kind: 0 to 10 kn for a boat speed, 0 to 40 for the wind, 10 to 15 V with red, yellow and green for a 12 V bank (20 to 30 V for 24 V), 0 to 4000 rpm red from 3600, and so on. Signal K can carry a value's scale and zones (`meta.displayScale`, `meta.zones`), but gateways and NMEA 0183 don't send them; they could fill in the start later. A Number (any look) or Percentage tile can **show its lowest and highest** (a switch in its setup, `minmax`): "Low 3.2 · High 7.8 ft" under the number, and on a needle small orange marks on the scale. They're kept by the core in memory for each value (`chartcore::ranges`, from the values as shown, ten times a second), so they start again with the app. To reset them, the controls (a tap on the dashboard) have a reset button when the dashboard has such a tile: it marks those tiles (a tap on a tile itself would fight swiping between dashboards), a tap on one asks to confirm, and Done ends it.

*Number tiles laid out like an instrument display (after a racing display's screen):* the name sits at the top (bold, the dashboard's label alignment), **one size for tiles of one height**, larger on taller tiles (the same day: "the SOG, Speed, VMG could be much larger"; 14% of the tile's height, 13 to 40 px; 18%, up to 56, with Style's Large layout), and a name too long for its tile ends in "…" for the user to shorten with the tile's Label, never shrunk, so every tile's name is the same size. The number fills the room under it, as tall and wide as fits up to a limit, its unit beside it; a line at the bottom carries the lowest and highest, a percentage's limit passed ("Below 25 %"), or Not updating. An angle off the bow shows its side as a red **P** or green **S** beside the number (it was "port" in small letters). Min and max ("Min" and "Max", not Low and High) are a choice, **None, Min, Max or Both** (`minmax`: "low", "high", "both"; a tile saved with the old switch on is Both): "Min 18.2", "Max 7.9 kn", "Min 0.0 · Max 7.9 kn". The needles and the wind compass take the same name size.

*Graph ("a number tile type that tracks ... data in memory and then draws a line sampled every second, 10 seconds, 30 seconds, or 1 minute"; "it can all be lost on restart"):* a fourth **Show as** of a Number tile (`GraphTile.qml`): the name, the value now under it, and a line of its recent past, now at the right edge, with its highest and lowest marked and "last 12 min" (or 2 h, 6 h, 12 h) in the corner. Setup asks **A point every** second, 10 seconds, 30 seconds or minute (`every`, default 10). The page samples every graphed value once a second (`DashboardPage.sampleHistory`) and keeps, per value, 720 points at each spacing, each the average over its time (a gap where nothing came): 12 minutes at a second, 12 hours at a minute, about 3,000 numbers a value, in memory only, from when the app started; kept on the page, not the tile, so switching dashboards keeps it. Not for directions (no line across 0°) or words. Min and max aren't offered on a graph: it shows its own. **Number**: **Above** the line, **Over the line** (the line filled and faint, the number large in front of it) or **None** (all the room for the line) (`number`). **On the timeline** ("if there are any history elements on the page, allow the timeline to go backwards"): on a dashboard with a graph the timeline goes back as far as its lines go (`earliestOffset` from `DashboardPage.historyBack`; the core allows a day back, everything else still stops at now), in half minutes; the graph slides with the time shown, its value then in place of now's and both ends saying when they are ("89 seconds ago", "in 15 seconds"); ahead, the line moves off to the left. **Points shown**: Best fit (about one point per 4 px across, 30 to 720; the default) or 60, 120, 360 or 720; under the line's left end it says how long ago that is ("2 minutes ago"), "now" under its right end (`points`, 0 for best fit).

*The route point ("heading to the waypoint, VMG to the waypoint, angle to the waypoint, distance to the waypoint", and a racer's Steer Port / Steer Starboard):* four values any Number tile can show, under Signal K's paths: **Bearing to route point** (BRG, `navigation.courseGreatCircle.nextPoint.bearingTrue`), **Distance to route point** (DIST, `.distance`), **VMG to route point** (VMG, `.velocityMadeGood`, FR-NAV-013) and **Angle to route point** (STEER, `.angle`, ours: Signal K has no such path), written "12° port" or "8° starboard": the turn from where the boat is going (its course over the ground) to head straight for the point, only while moving. While our route is followed they're ours (`chartcore::route::add_values`), in place of any a server sends; otherwise a server's (its own route, or an autopilot's), with the angle worked out from its bearing. They're always in the list, "--" with no route point, so a tile can be set up at the dock. The angle's needle starts at 90° each way, port red and starboard green.

*Direction tile ("tiles for headings, like course over ground, compass, wind (not relative to boat), anything that is directional"; the compass mockups):* a **Direction** tile in the Add dialog for any value that is a direction (kind `bearing`: heading, course over ground, true or magnetic, the wind's direction, the current's set, the autopilot's heading). Shown as a **Compass card** (turns so the direction is under a fixed mark, as a steering compass does), a **Rose** (north up, a needle), a **Big** number with its compass point (NNE), or a **Tape** (a strip of the compass sliding under a mark); a card or rose under about 2.5 cm is a mini rose. The card's figures sit in the very middle of the dial, the degree sign hanging after them. Directions read in three figures ("017°", "017°M" for magnetic). **Also show** marks a second direction the boat sends with it (a blue ring on the card and tape, a dashed line on the rose, a line of text): course over ground with the heading and the heading with the course by default. Setup asks the value, the look, Also show and a label; remembered per value (`dirShape`, `also`). Under Also show, a sentence says what the chosen direction is, as some of the names can only be guessed at (`vessel::describe::about`), and every choice has a short name that fits its button: the compass's own reading, `navigation.headingCompass`, is **CMP** (it was "Navigation heading compass"). A heading starts as a card, other directions as a rose; a tape starts 8x3, the others 4x4. The drawings are `DirArt.js`, sharing `WindArt.js`'s helpers.

*Bars tile ("vertical and horizontal bar charts with an optional highlight limit... up to 10 values"):* a **Bars** tile in the Add dialog: up to 10 percentages (tanks, battery charge, engine load, humidity) side by side, **Vertical** or **Horizontal**. Percentages only for now (chosen over any values of one kind with a scale to set). Each bar has **its own limit, per value**: the same remembered limit as that value's Percentage tile (`side`, `level` in `dashboards.remembered`), so setting it once covers both; a new bar starts with that, else the likely one (a tank low at 25 %, a holding tank high at 80 %). A mark across the bar; beyond it the bar, number and name turn red (never an alarm). Setup: the values in a list (✕ takes one out; Add a value), the look and a label (default Levels); the look and label are remembered for the next one (key `bars`). Tapping a value opens **its own dialog** (another dialog, not the Bars dialog changing shape): its **label** on this tile (labels editable per value; empty, the name shortened to what it's the level of, "Fresh water", "House"; remembered per value as `barLabel`, apart from a Percentage tile's label) and its limit; Save there returns to the Bars dialog, whose Save saves the tile. A new tile is 6x4.

*True wind, and who gave a value (FR-DAT-015):* there are two true winds, as Signal K defines them: over the **water** (`speedTrue`, `angleTrueWater`), which the sails and a racer go by, and over the **ground** (`speedOverGround`, `angleTrueGround`, `directionTrue`), which a forecast gives. The Wind tile shows the wind over the water, or, with no speed through the water, the one over the ground with a small "over ground"; speed and angle are always of the same wind. A Number or Direction tile shows the value it was set up with and never switches to the other. `core/vessel/src/wind.rs` calculates each value that isn't sent, or stopped arriving, so it starts and stops as the instruments do. When something it needs stops, the last value stays, marked as not updating:
- *over the water* from the apparent wind and the speed through the water; not when the log reads under 0.2 kn while the GPS says over 3 kn, as its wheel is stuck then;
- *over the ground* from the apparent wind and the GPS speed, course and heading. Without a heading the course stands in for it under way; a boat that lies still has the apparent wind's speed and angle, and no direction without a heading.
- Not corrected for: heel (under 2° in the wind's angle at 20° of heel), leeway (a few degrees close to the wind), and the masthead's own motion as the boat rolls, which **Average over** evens out.

A **mark** in the tile's corner says a value was calculated: a server by the Signal K server, a calculator by OpenWater. A value from the instruments has none, so the mark comes and goes as an instrument stops or starts, whatever the source was at setup. An average starts again when the source changes; the lowest and highest, and a graph, carry on. A tile's setup and the list of values say it in words: "From instruments", "Calculated by Signal K", "Calculated by OpenWater from apparent wind and speed through the water", "From this device"; with **Show Signal K names** on, the source's own name too. What counts as which: [ADR-0008](adr/0008-boat-data.md) §2.

*Signal K names in the setup dialogs ("on all edit dialogs include the exact Signal K name for the value"):* every tile's setup shows the Signal K path of what it reads, small, gray and monospaced (`SignalKPath` in `DashboardPage.qml`): under the value in Number, Percentage and Direction (and under Also show), the four wind paths in Wind, under each value in the Bars list and at the top of a bar's own dialog. Plain text, so a tap on it is still its row's tap.

*Position tile ("tiles about the long/lat of our own boat"):* a **Position** tile: the boat's latitude over its longitude, each as large as the tile allows, as degrees and decimal minutes (47°40.912′ N, as the tap card), with seconds (47°40′54.7″ N) or decimal degrees (47.68187° N), chosen at setup with a label (default Position, POS with short labels); remembered (key `position`). Grayed when the position is old, "--" with none. A new tile is 5x3.

*Tide tile ("current tide from tide station near our boat"):* a **Tide** tile: the predicted tide now at the tide station nearest the boat (within 50 nm), on the device from the built-in bundle (FR-ENV-001, no internet): the height in the sailor's unit with an arrow, Rising or Falling, the next high or low with its time and height, and the station with its distance. As **Numbers**, or as the **Curve** from 6 hours ago to 12 ahead with now marked and the highs and lows timed. It asks the core's chart tide (`tide_chart`) for its own view with `detail` (rising, `next`, `curve`, `turns`, `distance_m` added to `ChartTide`; a chart doesn't ask for them), at once and every minute. No position: "Waiting for the boat's position"; no station near: says so. *Wide ("as the user make the tile wider than tall, expand the curve and show the tide over time from now"):* a Curve tile wider than tall puts the numbers on the left and the curve on the right, starting at now and reaching about 3 hours ahead a centimetre of curve (6 to 72 hours; the command's `before_h`, `after_h`), with each midnight a line and the day's name; asked again once a resize settles. Each high and low is labeled with its time and height, on two lines, or one on a short curve. The time is the Clock's, so it follows the time slider. A new tile is 4x4, a curve 6x4.

*Engine tile ("engine and battery", several engines and generators; the Motoring mockup "Engine, with zones"):* an **Engine** tile for one engine or generator (any `propulsion.<id>` the boat sends; a generator's engine comes as one more, `propulsion.generator`, as gateways send a genset). A row for each part chosen at setup (RPM, temperature and oil pressure by default; alternator, load, fuel use, oil and exhaust temperature, hours, gear), each a bar with its normal zone green and its danger zone red (a small diesel's usual figures, `EngineArt.js`; oil pressure and the alternator only count while running), the value red in danger; never an alarm. The **red line** (RPM) is asked at setup, 3600 by default, 2000 for a generator. A stopped engine says so and grays its bars. Setup: which engine, the rows, the red line, a label; remembered per engine (`engine:<id>`) and the last chosen.

*Battery tile (the mockup "Battery ring"):* a **Battery** tile for one bank (any `electrical.batteries.<id>`): its voltage large, its charge as a ring (none when the bank doesn't send it) and in figures, and the current: "+18.0 A · charging" or "−6.5 A · about 11 h left" (`capacity.timeRemaining`). As a **Ring** or **Rows** (with the temperature). The charge turns red below its **Low charge** level, set in the tile's setup (50 % unless set: as low as a lead-acid bank should go) and shared with a Percentage tile for the same charge. Remembered per bank (`battery:<id>`).

*Anchor alarm tile (FR-NAV-011):* an **Anchor alarm** tile: a circle round the anchor as wide as the alarm distance, the boat in it as the chart's red arrow (its bow on the compass heading, `navigation.headingTrue`; without one, towards the anchor), and its trail since the anchor went down. The picture zooms out to keep the boat and trail in it. Two modes, worked while locked: **not anchored**, a dashed circle round the boat and the buttons **Drop anchor here** (the boat's position now) and **Type position** (degrees and minutes with N/S, E/W, or decimal degrees, starting from the boat's; `DashLayout.parseCoord`); **anchored**, the distance from the anchor and **Raise anchor**, which asks first. The **alarm distance** is set up in edit mode (feet by 5 or whole metres, as heights), with the label. The anchor and the distance are the boat's (settings `anchor.watch` and `anchor.radius`, not on the Settings page), so every anchor tile and screen watches the same anchor, and a restart keeps watching. The core decides the alarm (`chartcore/src/anchor.rs`) and puts the watch in the state's `alarm.anchor`: it sounds when the boat has been past the distance for 3 s (one fix past is often the GPS wandering; 10 s at first sounded 33 ft late for a boat drifting at 2 kn) until it's back inside 90 % of it, and when there's been no position for a minute. It shares the ships' red card ("Anchor dragging: 70 m from the anchor", first) and Silence; silenced, it stays quiet until it clears. The trail is a point every 5 s, at most 500, every other one dropped when full; it's kept in memory only. *Moving the anchor :* tapping the anchor (locked) opens **Adjust anchor coordinates** (no instructions above the sight), made for the captain on deck looking at where the chain goes in and judging it a little closer, farther, left or right (a sight, not a bird's-eye diagram; the first, bow-up diagram was replaced the same day). A round sight looks from the boat to the anchor (the bearing fixed as the dialog opens; with the boat right over it, along the heading): sky, water, the horizon with a compass tape (the bearing, N/E/S/W when in view), a crosshair where the anchor was, and the anchor on the water, to the side as moved, larger closer and smaller farther. **Farther**, **Closer**, **Left** and **Right** move it a step along or across the line of sight: 5 ft, or 1 m (one step, said under the sight, no choice). Below: "33 m from the boat", "4 m farther and 2 m left of where it was", and the position. Save sends `anchor_move`, which keeps the drop's time, so the trail and the watch carry on (a new drop starts afresh). *Chart behind :* a setup switch, **Show the chart behind the circle** (tile field `chart`, off at first, remembered): a ChartView in `backdrop` mode (placed by `showAt` at the picture's scale, north up; no following, saved view, touches or overlays; layers off) under the circle. It's a second map to draw, so it's an option. Not yet: the anchor circle on the chart (docs/09 §9.4), a setting in Settings → Alarms, the card on pages other than the Chart and dashboards.

*Timeline tile ("the timeline as a tile; anything with a time component follows it, non-time data turns grey as if not getting data"):* a **Timeline** tile is the Chart page's time slider (§10.7, `TimeBar.qml`) on a dashboard, one a dashboard, 12 x 2 at first, as wide as it's given. It has no close button; in its place on the strip, **Play/Stop** and, with the time moved, **Now**, and it takes no touch while editing. Now on its strip returns too (the buttons are on the strip on every timeline; there's no card any more). Moving it moves the one Clock: the **Tide** tile asks again at once (its height, curve and times then), every **chart** tile too (purple depths, current arrows, wind; before, a chart not "in use" only asked again each minute), with the ghost boat and the flashback tint. What the boat sends now isn't shown at all, as if the connection had dropped (grayed values still moved, the wind among them): the tiles get no boat values (DashboardPage `boatValues`) and no position, so numbers, percentages, bars, wind, direction, position, engine and battery show "--" or nothing, and the **Anchor alarm** tile has no boat, trail or distance (the alarm itself keeps to the real time). The tide's and current's curves on the tap card move the time only where a timeline shows it and leads back to now: the shown chart's, or a Timeline tile on the dashboard (Main `timeMovable`). Switching to another dashboard returns to now, as a change of page does; and some minutes without a touch, as the Chart page's bar. *A chart tile's own timeline :* a setup switch, **Timeline button** (tile field `timeline_button`, on at first), puts the clock button beside the Layers button (in its place when that's hidden), only on a chart tile with room for the timeline under the overlays: at least 340 wide and 240 + 84 tall, measured on the tile, not the map the open timeline shrinks (else it closed itself and opened again). On a smaller tile the switch is dimmed, with "Chart is too short." (or "too narrow") in red beside it. It opens the timeline along the bottom of that chart, pushing its map up, in the dashboard's colors; its ✕ closes it, back to now unless a Timeline tile on the dashboard still shows the time. Each chart keeps its own open or closed (ChartView `timelineOpen`; Main's `timeBarOpen` is the shown chart's). Where a chart has the timeline (the Chart page always), it opens by itself when the tap card shows a current, or the tide's curve. Every timeline, a chart's and the tiles', shows the one Clock, so they move together.

*Clock, Sunrise and sunset, and Moon tiles (the first of the time tiles; the
others proposed are tide times, current, ETA, a countdown and wind ahead):* calculated, so they
follow the timeline (§10.7). The sun and moon come from a new core crate, **`astro`**: Jean
Meeus's formulas (*Astronomical Algorithms*, those of NOAA's solar calculator), no dependency, the
sun to about 0.01° and the moon from the main terms of his tables 47.A/B; tested against his
worked examples, Seattle's solstice sunrises and sunsets (within 3 minutes), polar night and
midnight sun, and the January 2024 full and new moon (within 20 minutes). `chartcore/src/sky.rs`
puts the sky where the boat is (last known), at the Clock's time, in the state's `sky`: every
sunrise, sunset, civil and nautical dawn and dusk, moonrise and moonset within 26 hours either side,
the sun's altitude, and the moon's lit share, age (0 new, 0.5 full), waxing, next full and new;
worked out again only when the minute or the place (about 1 km) changes. A screen picks "today's"
events by its own day (`DashLayout.eventIn`). **Clock**: the time large, the date and the zone
("UTC−8"); amber with the timeline moved, with how far from now. *Its time zone:* **This device** (at first), **Boat's position** (from the GPS), **UTC**, or **Choose a
zone** from every zone the system knows (searchable; QTimeZone, and `ZoneId` on Android). The boat's zone comes from a new
core crate, **`tz`**: the world's zone boundaries (timezone-boundary-builder, "with oceans, now",
ODbL; NFR-MNT-006), simplified to about 150 m by `tools/tz/make-zones.py` into
`core/tz/data/zones.bin` (1.2 MB, built into the core), and a point-in-polygon lookup: legal zones
ashore and in territorial waters, nautical zones at sea (and by longitude if nothing else holds the
point). It's in the state as `sky.zone`; the offset at the time shown (daylight saving included)
is the system's (`zoneOffset`). Zones that keep the same time from now on share one name, which can
be a faraway place (the sea off California is "Pacific/Pitcairn"), so the boat's clock says
"Boat UTC−8", not a city. Without a position it shows this device's time and says so. **Sunrise and sunset**: the two
times with a sun on the horizon and an arrow, the next one's countdown, the daylight, and first and
last light if set up (Civil or Nautical; the tile's shape); "The sun is up all day" or "stays below
the horizon all day" near the poles. **Moon**: the moon drawn as lit (the right side while it
grows, the other in the south), its phase in words (`moonName`: the four main ones a day either
side), the share lit, moonrise, moonset, and the next full or new moon. Without a position:
"Waiting for the boat's position". *Their times' zone ("default them to the
boat's position"):* the sun and moon tiles have **Times shown in** (tile field `zone`): **Boat's
position** (at first: a boat cruising far from home would otherwise read its sunrise in home time),
This device, UTC, or a chosen zone; "today" is the day in that zone too (DashboardPage `dayIn`,
`timeIn`). A small line says which ("Boat time UTC−10", "Times in UTC"; none for this device's),
the first line dropped when a tile is short.
*Sun path and Day and night tiles (in the Clock group):* both from the core's
sky, which also carries the sun's height every 15 minutes across the same two days as its events
(`sun_path`, `sun_path_from`, `sun_path_step_s`); the page takes today's in the tile's zone
(DashLayout `sunPathIn`). **Sun path**: the sun's height from midnight to midnight as a curve, the
horizon two thirds down, the arc above it shaded and the night below on a smaller scale of its own;
a dot where the sun is at the Clock's time (so it follows the timeline); below, sunrise and sunset,
how high it is now, its highest and when. **Day and night**: a bar across the day shaded by how
light it is (`lightStretches`: day while any of the sun is up, civil twilight to 6° down, nautical
to 12°, then night), each change where the sun crosses that height, several between two samples if
need be; hour marks (00, 06, 12, 18, 24, or 12 AM, 6 AM, noon...; only the middle three on a
narrow bar), a mark at the Clock's time, what's next ("Sunset in 36 min"), sunrise and sunset.
Both have **Times shown in** like the sun and moon tiles.
*12- or 24-hour :* one setting for the whole app, **Settings → Units → Time
of day** (`units.time`): **Like this device** (at first: its regional settings, which Qt gives as a
format with "AP" for a 12-hour clock), **24-hour (14:30)** or **12-hour (2:30 PM)**. Every time of
day goes through Main's `hmText` / `clockOf` (and `hourMark`, "2 PM", for the timeline's and graphs'
hour marks): the clock, the sun and moon tiles, tide and current cards and graphs, the timeline,
arrival times, Settings → Time zone. Not the default names of saved routes and tracks ("Track Nov 16,
14:30"), which are names, kept as they were made.

*The Add dialog by category ("a long scrolling list... start with categories,
use more width, more pictures, less descriptions"):* up to 960 wide with more room above it, a grid
of large buttons, each a picture of its tiles (`TilePreview.qml`: the real tiles with sample values,
scaled; the chart and timeline drawn) and its name, nothing more. **Single number**, **Single
percentage** and **Multiple percentages** add their tile at once; **Tools** (Anchor alarm, Timeline,
Chart), **Clock** (Clock, Sunrise and sunset, Moon), **Direction** (Direction, Position), **Systems**
(Engine, Battery) and **Environment** (Tide, Wind) open a page of their tiles, each a picture, with
"‹ All tiles" back. A tile that can't go where tapped is dimmed with why ("Needs 4 × 4 spaces",
"One a dashboard"). Every dialog that scrolls now says so: a bar on the right, and at the bottom a
fade with "More ▾" (a tap scrolls on) until the end.
*"Show as" in pictures :* every tile's "Show as" (wind, direction, percentage,
bars, battery, tide, position) is a row of small pictures of the tile in each look, with its name
(StyleChoice `pictureType`, through `TilePreview`'s `shape`); the position's formats are named
Minutes, Seconds, Decimal. The setup dialogs no longer say what's "remembered for next time" (it's
noticed in use, not understood from reading it); a note stays only where it says what a picture
can't (no alarm, where a tide is predicted, twilight's meaning, the anchor alarm's rule).

*chartsim ("add support for multiple battery banks and multiple engines/generators"):* the groups Twin engines (port and starboard), Generator (its engine, AC output at 120 V 60 Hz while running, start battery) and More battery banks (thruster) start switched off; each engine keeps its own hours. Signal K has no generator branch: a genset's engine under `propulsion` and its output under `electrical.ac` is how gateways send it (to check against a real one).
*A chart tile's first view ("the charts are missing detail"):* a tile waits until it has a size, then starts as Home does (its saved view, else the boat about 30 nm across, else the fixed spot). It used to start at 0 x 0 and copy Home's view of that moment, zoomed right out (zoom 3), and keep it. A saved tile view at zoom 4 or less (no chart detail) is ignored, so the ones that bug saved mend themselves.
A MapLibre patch came with it (`tools/patches/maplibre-native-qt-renderer-on-render-thread.patch`):
destroying a map item deleted its renderer on the GUI thread, with no OpenGL context, and crashed;
the renderer now goes with its scene graph node, on the render thread.

**Order now:** (1) the chart as a component that can sit in a region and exist more than once,
with no visible change, measured on the Pi; (2) the first slice above; (3) more tiles; (4) graphs
and history; (5) export and import, templates; then Android and the browser.

## 10.11 Open (also Q22)

1. ~~**The UI word** for a tile (*tile* suggested; *widget*, *panel*).~~ Settled: **tile**.
2. **Chart tile budget:** measure memory and frames of one and of two charts on the 2 GB Pi 4
   and a laptop, to set the "Needs a faster computer" limit. *Measured on a desktop PC*
   (Windows, a second MapLibre map in a corner 3 zoom levels out, following chartsim's boat):
   one map 1.7 frames/s, 429 MB private memory, 2.8 s CPU in 50 s; two maps 1.9 frames/s,
   607 MB, 3.1 s. So a second chart costs about **180 MB and almost no CPU** (both are drawn in
   the same frame). Style objects (sources, layers) added to one map didn't show on the other:
   each chart makes its own, which per-chart layers need anyway. The Pi 4 is still to measure. ("Use the dashboard as Home":
   settled: the Chart page stays the plain chart, and the app opens on the dashboard, §10.10.)
3. ~~Layouts per device class or one layout reflowed~~: settled (§10.12).
4. **Time slider range and where it lives** (header, Home overlay), and the idle return time.
5. **Disk history:** the file format (SQLite, ring files), the default caps, and whether the
   voyage log is the same file.
6. **When:** Phase 2 as written, or a simpler instruments page earlier.

Boat-data features carry the usual line: OpenWater is not a certified navigation system.
