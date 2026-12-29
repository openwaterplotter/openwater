# ADR-0010: Weather: wind forecasts from GRIB, drawn as wind barbs

- **Status:** Accepted 2026-11-09.
- **Related:** FR-ENV-003, FR-UI-013 (the timeline), FR-ENV-002 (current arrows, the same
  path), FR-ACQ-006 (metered connections), ADR-0009 §4 (import), hard rules 3 (offline first)
  and 5 (parsers never panic).

## Context

Sailors plan around the wind. FR-ENV-003 asks for forecasts drawn over the chart with a time
slider, downloaded with one tap when online, imported from a file (a GRIB received by email or
satellite), usable offline, and always showing their age. The timeline (FR-UI-013) and the
current arrows (FR-ENV-002) already give "what is it doing at this time, here" on the chart.

Weather came before the Android app and the Signal K client: the Signal K client is easy to
build but hard to test, and matters more once there's a dashboard. Wind comes first, drawn as
wind barbs, the arrows GRIB viewers use, whose feathers give the strength; a color-coded view
of the speed comes second, with its own design.

## Decision

### 1. What's shown, in order
1. **Wind** at 10 m: direction, speed and gusts. *First.*
2. The speed colors and a small animation of the direction; then pressure (isobars), rain, and
   waves (NOAA WaveWatch III). Each gets its own design pass.

### 2. Wind barbs
- The WMO way: a staff pointing **into the wind** (towards where it comes from), feathers on
  that end, pointing towards low pressure: on the right of the staff looking out along it from
  the station in the northern hemisphere (a west wind's feathers point north), mirrored in the
  southern. A half feather 5 kn, a full one 10 kn, a pennant 50 kn, rounded to the nearest
  5 kn. Under 3 kn: a small circle (calm).
- Always in **knots**, as barbs are by definition; words elsewhere (tap) follow Settings →
  Units.
- One color, dark, with a light halo so they read over chart colors and the night palettes
  (drawn through `Theme`).
- About 60 to 90 px apart on the screen at any zoom. Zoomed out, on the forecast's grid points,
  thinned (every 2nd, 4th... point). Zoomed in past them, barbs still show at harbor zooms: on
  a lattice between the points (2, 4, 8... to a step, rows and columns each their own as the
  map stretches rows apart away from the equator), the wind interpolated there. That shows the
  forecast's shape, not more detail: GFS is still a point every 0.25 degrees. All interpolated
  to the timeline's time. Zooming out hides them until the new ones come, rather than showing
  the old ones squeezed together for a moment.
- On the timeline, the forecast's own times are dots (where the wind really changes; between
  them it's interpolated), and Play runs the time on to watch it (FR-UI-013).

### 2a. Color shading and the wind's style
Barbs are exact but slow to read unless learned; apps like PredictWind and Windy show the
speed as colors. The same GFS grid is enough for that: the look is in the drawing. Over a busy
chart the colors can't be read, so they are a view of their own, for checking the speed over an
area, and barbs stay the precise one.
- **The style is the user's** (setting `map.wind_style`): **Colors and arrows** (the default),
  **Colors and barbs**, or **Barbs**.
- **The wind's box:** everything about the wind on the chart is in one box at the bottom left
  while the layer is on:
  - a **switch** that shows or hides the wind (`map.wind_drawn`). The colors are turned on and
    off often while thinking about the wind, so it's a switch beside them rather than "Off" in
    the list;
  - the key: the bands, labelled in the speed unit (Settings → Units);
  - under it, what's going on with the forecast in small print, amber when a newer one is out.

  A tap on the key opens the styles upwards, and under them **Check for a newer forecast now**,
  with a line saying the forecast downloads by itself; while downloading it's **Stop
  downloading**, and what went wrong shows under it. The box hides while the tap panel is open,
  and lifts above the tide chip when they would touch. The MOB button is top left (docs/09), so
  the box keeps this corner; on a phone on its side, where a tall card pushes the box up there, it
  goes beside the button.
- **A plain chart under the colors:** while they show, only land, water, the shoreline and
  place names stay; depths, contours, sea names, marks, lights, areas, cables, structures' fills,
  tides, currents and the chart-coverage shading are turned off (layout visibility, no
  reload); our boat, other ships, the arrows or barbs, and the user's route, markers and tracks
  stay on top. The chart's water is painted one flat white and its land one flat near-black, so
  land and water show through and a band reads the same all over the water and plainly darker on
  land, lighter at night (depth shades and the edges where charts meet would show as patches).
  The shore is a thin black line over the colors, seawalls and piers with it, which are the shore
  where the coastline stops; thinner zoomed out, or narrow inlets close up. Chosen by the owner
  on the chart, from eleven looks (thicker, white, dark with white edges). Zoomed far out (under
  zoom 6) the world map's shore is drawn the same way (desktop).
- **Place names,** to find one's way: the chart's towns and land names and the world map's
  cities, dark with a white edge, the towns bold, at the chart's own sizes (FR-CHT-001); not sea
  names or landmarks. Islands are named too, on the normal chart as well: their name is on the
  land area itself, which otherwise has no label (Whidbey Island). Only names with a word for an
  island in English or Spanish (Island, Isle, Islet, Key, Cay, Cayo, Isla), Martha's Vineyard and
  Nomans Land: charts name the mainland's land too ("Washington"), and rocks. And only once the
  island is about 80 px across, or a group like the San Juans becomes a wall of names.
- **Bands, not blends:** one color for each 5 kn (5 mph, or 10 km/h, with those units), so 5 and
  10 kn are plainly different. They round as barbs do, so a barb and its color always agree:
  calm under 3 kn, then to the nearest 5, so the "10" band is 7.5 to 12.5 kn; the key labels
  each box with the speed it stands for. In mph or km/h the same rule in that unit (barbs stay
  in knots there, so they can differ by a band).
- **The colors are PredictWind's:** there is no standard wind color scale, and sailors switch
  between the two apps. Read off its legend, each band the color at the speed it stands for:
  purple (calm), blue 5, green 10, yellow 15, orange 20, red 25, darker reds 30 to 40, almost
  black 45 and up. About 78% solid over the flat land and water (above): fully solid hides the
  land, and over the chart's own colors cell edges show as rectangles. Dimmed at dusk and night
  like the app's accents (FR-CHT-005).
- **How:** the core samples the speed over the box the barbs are for (about one sample per 6 px,
  at most 320 each way; columns even in longitude, rows even in Web Mercator y, so the picture
  lies on the map as it is), in hundredths of a knot (`weather_speeds`; fine enough that band
  edges don't terrace). The desktop app blends them to three times as many pixels and bands
  them into a PNG (`ChartStyles::windColors`; the core never draws), with soft edges: a pixel
  within 2 of the picture's pixels of an edge (about 8 on the screen) blends the two colors by
  its distance from it, worked out from how fast the speed changes there, eased. The PNG goes on
  an image source and raster layer the chart style carries, just under the chart's coastline.
  There are two of each, taking turns: MapLibre moves a picture to its new corners at once but
  loads a new file in the background, so after a pan one picture would jump back and forth.
  The new picture loads into the hidden one, which is shown 0.4 s later.
- **Arrows:** the barbs' points, an arrow the way the wind blows (barbs point into it). One
  size: the colors say the speed.
- *Next:* a small animation for the direction (streaks moving with the wind), measured on the
  Pi first: it means drawing continuously while shown, where the app is otherwise idle at 0
  frames.

### 3. Where the forecast comes from
- **NOAA GFS 0.25°** (public domain), through NOMADS' GRIB filter, which cuts out only the
  fields asked for (10 m U and V, surface gusts) and the area: a few kilobytes a step.
- The area: what's on the screen, padded, at least 4° square, at most 40°, out to whole
  degrees.
- The latest run that is out (runs at 00, 06, 12 and 18 UTC are published about 4 hours
  later), every 3 hours to **5 days** after the run, one request at a time.
- **Pieces:** the forecast is kept as pieces (one download each: a box on whole degrees from one
  run), and only what the view lacks is downloaded: the whole-degree squares no piece of the
  newest run covers, one box around them, from the forecast step just before now (hours already
  past aren't fetched). A newer run is a whole new forecast, not an addition, so when one is
  out the view is fetched again from it, from now on. Where pieces overlap the newest run wins;
  barbs from several pieces sit on one lattice over the world. A piece is deleted only when its
  forecast is over or newer runs cover all of it.
- **An overview for wide views,** which would otherwise be mostly empty: wider than the detail
  fills by itself (about 15 degrees), the app fills the view and half again, up to the whole
  world, from GFS's **1 degree** grid (`filter_gfs_1p00`, the same fields and steps). Zoomed
  out, 0.25 degree points are about a pixel apart, and the 1 degree world is a few megabytes
  for five days where the detail would be a hundred or more in hundreds of requests (the
  Pacific to the Atlantic: 6.7 MB). Its pieces are kept as the detail's (`gfs1-...` files) but
  apart from them: an overview never stands in for missing detail, nor replaces it, nor the
  other way round. Where both cover a spot, the newest run wins, and of one run the detail (a
  day-old detail drawn over a fresh overview would make the status say the forecast is old). A
  world grid wraps round, so there's no gap at 0 degrees. Zoomed in, the detail is fetched as
  before and takes over.
- **Views at the edges:** a view moved during a download is filled when the download, or the
  20 s gap, is over. Across the date line or out to the poles, corners are taken from the
  view's middle, a box past a pole is trimmed to it, and one a world or more wide is the world
  round its middle. The map stops zooming out where the world is as wide as the map, so it
  never repeats.
- **HRRR:** NOAA's 3 km model for the United States (public domain), hourly to 48 hours from its
  00, 06, 12 and 18 UTC runs, through NOAA's `filter_hrrr_2d` cut to the view: it covers the
  waters our NOAA charts do. Only for views up to 5 degrees across (finer than GFS, a wide one
  would be large), asked for padded by half a degree (its Lambert grid's slanted edges leave
  less inside than asked for) and cut to its domain; about 2 MB for Puget Sound and two days.
  Its grid is Lambert conformal (template 3.30, `weather::lambert`, on NCEP's sphere): a place
  is found on it by the projection, and its winds, given along the grid's axes, are turned to
  east and north as the file is read.
- **How the turn is checked:** against NOAA's own `wgrib2` turning the same file's winds
  (`-new_grid_winds earth`): the same winds to 0.04 m/s at 234 points, and no turn between them
  on average (a test, with wgrib2's output kept in the test data); against the grib crate's own
  grid points; and HRRR against GFS over 2,527 points (10.6 degrees apart on average, against
  27 without the turn and 43 with it backwards).
- HRRR's pieces are kept apart from GFS's (`hrrr-...` files, `mosaic::Kind`), each model filled
  and replaced only by itself, with its own latest run (HRRR's are out hours before GFS's); a
  piece that comes back a little short of the box isn't asked for again (`tried`). Where
  several cover a spot, the newest run, and of one run the finest grid: HRRR, then GFS's
  detail, then its overview.
- **The model** (`map.wind_model`): **HRRR (Recommended)**, the default: HRRR in the US for its
  two days, with GFS after and elsewhere, so the map isn't left empty while HRRR loads or
  where it doesn't reach; or **GFS** alone. Chosen in the wind's box under the styles, by the
  models' own names, which sailors know from other apps. The status line names the models
  shown ("Latest forecast (HRRR + GFS, 12:00)"), the tap card the model its wind is from. Only
  the models chosen are downloaded.

### 4. Offline first (hard rule 3)
- Downloading is the only online part, and it's automatic: while wind is on the chart, the app
  fills in what the view lacks by itself when there's internet. It tries at most every 20 s,
  asks NOAA only when a newer run may be out (known from the clock), and after no answer not
  again for 10 minutes. **Check for a newer forecast now** does it at once and says what went
  wrong. Without internet nothing changes: what's kept works as before. On a metered
  connection, the app asks first (FR-ACQ-006).
- It waits for the map to stay put 3 s, and fills by itself only views up to about 15° across,
  so a mouse wheel turned over a panel can't start a wide download; wider, the status says to
  zoom in, and Check for a newer forecast now still goes up to 40°. A wheel over a panel
  doesn't reach the map.
- *NOAA's rate limit:* too many requests a minute and NOMADS blocks the address for a while,
  answering every request with an "Over Rate Limit" page behind a redirect that goes nowhere
  (a run not out yet looks the same, with a "Data file is not present" page). The app asks at
  most once every 0.6 s, reads those pages instead of following the redirect, and when blocked
  waits an hour and says "NOAA asked the app to slow down".
- **Wording:** when the forecast was made and when the next is due, not its age in hours (a run
  is 4-5 h old when it comes out, so "from 6 h ago" reads as stale): "Latest forecast (NOAA,
  16:00). Next one due in about 5.5 hours." (in minutes under an hour). Behind: "Forecast from
  16:00 (NOAA). A newer one is out" (amber), with why it can't be had (no internet, NOAA asking
  to wait, zoomed too far out).
- Kept in `<app data>/weather/`: a GRIB file per piece as received, and `pieces.json` listing
  them (run, when downloaded).
- Its **age is always shown** while wind is on the chart (the oldest run among the barbs
  shown), and a time outside the forecast shows no barbs, not the nearest step. When a newer
  run is likely out (from the clock alone) the status says so, in amber, and when there's no
  internet to get it, that too: "A newer one is out, but there's no internet to get it."
- A forecast is not what will happen: the tap panel says whose forecast it is and when it was
  made.

### 5. Reading GRIB (hard rule 5)
- The `grib` crate (MIT OR Apache-2.0) with its pure-Rust decoders (PNG, CCSDS via `rust-aec`,
  JPEG 2000 via `hayro-jpeg2000`; all MIT and/or Apache-2.0), so the Pi's cross-build needs no
  C libraries.
- In a crate of ours, `weather`, that never panics: it denies the usual ways to panic, runs
  the decoder inside a panic guard (the `grib` crate isn't ours), and has a fuzz target.
- The `grib` crate allocates by the lengths written in the file, so the layout is checked
  first: every message and section must fit inside the file and end as GRIB does. Fuzzing
  found both kinds of trouble: an overflow panic in the crate (`reader.rs`), caught by the
  guard, and a 764-byte file asking for 3 GB, which the layout check refuses. Worth reporting
  upstream.
- Regular latitude/longitude grids (GFS, ECMWF, Saildocs) and HRRR's Lambert grid; others are
  refused with a plain message. GRIB1 files say so.
- Values between grid points and between steps are interpolated on the wind's U and V
  components (bilinear in space, linear in time), so direction turns smoothly.

### 6. Tapping the chart
A card of its own in the tap panel, as the tide's, on any tap where a forecast kept covers the
spot, the wind layer on or not: "Wind forecast (GFS, 25 km)", then "6.3 kn from 137° true,
gusts 21.6 kn" (the speed unit of Settings → Units), and in small print "NOAA forecast made 5
hours ago." No clock time: the card is for the time on the timeline.
- The title says how far apart the model's points are there ("Wind forecast (HRRR, 3 km)",
  "(GFS, 25 km)", "(GFS, 100 km)" from the overview), so a value from the coarse overview isn't
  taken for detail; the model list says it too (GFS "NOAA, 25 km, worldwide, 5 days"). Not in
  the status line, which would run past two lines.
- Beside the speed, a swatch of its band's color on the map (as barbs round), and beside the
  direction a small arrow the way the wind blows, as the map's arrows and the current card's.

### 7. The wind along the way
- **On the timeline**, while the wind layer is on: a band under the forecast's dots in the
  map's colors, a half hour a piece, of the wind **where the boat will be then**. Along the
  route at the average speed (as the ghost boat; following, from the boat on from the next
  route point) **to its last route point**, since the wind at the end of a route says nothing
  useful; else on its course line while it moves, else at the boat, else at the map's middle;
  to the forecast's end. No wind limit is marked.
- Small arrows show the way the wind blows: with a route, one in the middle of each leg where
  there's room between its route points, more along a long one, about one each three hours
  spread evenly; without a route, every three hours. Each shows the way the wind blows **across
  the boat**, the boat heading right along the strip to its next route point: a following wind
  points right, a head wind left, wind on the port beam down, on the starboard beam up (the
  compass direction is on the map); none where the boat isn't heading anywhere. The core works
  it out (`WindAlong`, `wind_along_json`); asked again as the forecast, the route or (with
  neither) the view changes, and every minute.
- **At a route point** (its card): the forecast **on arrival** there, not at the timeline's
  time. The timeline's arrows show the angle to the course, so the card doesn't.

## Consequences
- A new core crate, `weather`, and a chartcore module like `current.rs`: the map asks for the
  barbs in the box shown at the timeline's time, the answer is GeoJSON fetched when its `seq`
  changes.
- Imported GRIB files come through Storage's Import (ADR-0009 §4) in a later step.
- The second step (speed colors and animation) must hold the Pi's frame rate: it gets its own
  measurement (S1-style) before it ships.
