# 9. UX principles — touch first, chart first, nothing important forgotten

- **Status:** Accepted 2026-10-18. Every screen is checked against it, like the
  requirements. Details evolve as screens are tried out on the Pi; the principles don't.
- **Builds on:** Vision §1.7 (guiding principles 1, 3, 6), FR-UI-001..009, NFR-USE-001..006.

The brief: OpenCPN's big problem is that it's large-screen and mouse focused. We are
**touch first**: minimise typing, no right-click menus, and features (downloading charts,
safety depth, connections) are found where a user expects them. More intuitive and app-like
than the others, without forgetting the important things a narrow app focus tends to drop.

## 9.1 What others do

| Product | Structure | Settings | Good | Weak |
|---------|-----------|----------|------|------|
| **Garmin GPSMAP** (touch MFDs) | Home screen of feature buttons, category bar on the right; *Home* from anywhere | *Menu* opens settings for the current screen; power button for brightness and touch lock | Home is always one tap away; per-screen menus keep options in context | Home-grid ↔ chart round trips; deep menus |
| **Raymarine Axiom (LightHouse 4)** | Home screen of apps; each app has a main menu top right | Full-screen settings pages with tabs (Settings bottom right of home); long-press for context menus; a swipe across the power area opens shortcuts (brightness, touch lock); long-press physical button = MOB | Settings grouped in tabs; shortcuts for the at-sea essentials; MOB on a hold | Long-press menus are hidden; two levels of "menu" |
| **Simrad / B&G (NSX, Zeus)** | Home screen, pinned apps in an activity bar, split screens | Swipe down from the top (or power button) for a quick-access menu; dockable control bar | Quick access is a familiar phone gesture with a button fallback | Many surfaces to learn |
| **Navionics Boating** (app) | Full-screen chart; menu top left; tools along the edges | Menu → Map Options for chart display; downloads from the chart | Reviewers: "easy and intuitive", key data around the edges, uncluttered | Little customisation, limited NMEA data, no alarms to speak of |
| **savvy navvy** (app) | Chart; ☰ top left; tool column on the right (search, 3D, north-up/course-up, layers, measure); bottom tabs Weather · Tides · Routes · Logbook | Menu → Boat Settings (draft, polars, units), Offline Charts, Anchor Alarm | Like a maps app: obvious places for everything | Plan-gated features; offline limits |
| **Orca** (app + tablet) | Chart-first, modern style | — | Praised as attractive and intuitive, fast, works with gloves | Route detail thin |
| **OpenCPN** | Toolbar of small icons; right-click context menus; one large Options dialog with many tabs | Options dialog; plugins have their own dialogs | Extremely capable | Users report unusable on small touch screens ("impossible to get to the OK button" on a Pi screen), poor touch support, overwhelming |

What the dedicated plotters get right and apps forget: **at-sea essentials always in reach**
(brightness, screen lock, MOB as a held physical button), **settings for this screen from this
screen**, alarms. What apps get right and plotters forget: **the chart is home**, a consistent
small set of places (top-left menu, right-edge tools, bottom tabs), plain words.

Wet screens are a real problem: rain has been reported triggering a touch MOB button, and
swipe controls stop working when wet (OCC forum). Raymarine's own guidance: spray, vibration
and gloves make precise touches hard, so make targets large with strong contrast.

## 9.2 Principles

1. **The chart is home.** The app opens on the chart and everything returns to it. Nothing
   is more than one layer away from the chart: a panel or sheet over it, never a maze of
   screens. (NFR-USE-001: core tasks in ≤ 2 taps.)
2. **Touch first, mouse welcome.** Every action is a visible tap target of at least 9 mm
   (FR-UI-004). No hover-only, right-click-only or double-click-only actions. Mouse and keyboard
   work on the desktop, and buttons give a mouse what it needs.
3. **Long-press and swipes are shortcuts, never the only way.** They're invisible and
   unreliable when wet. Everything reachable by long-press or swipe also has a visible button.
   No edge swipes that steal the map's own gestures.
4. **Gloves and spray:** pinch zoom is backed by **+/− buttons**; nothing needs precise
   dragging; important controls are bigger than the minimum.
5. **Don't make them type.** Pickers, steppers (−/+), sliders with sensible steps, choosing
   points on the map, search with suggestions. Text only for names. The Pi has no system
   keyboard, so we have our own for those rare cases (FR-UI-010: Wi-Fi
   passwords, the boat network's address).
6. **Every feature has one obvious home, plus shortcuts where it's used.** A setting lives in
   exactly one place in Settings, and may *also* be reachable where it matters. Both edit the
   same value (ADR-0006).
7. **Plain words, progressive disclosure.** No jargon on default paths (NFR-USE-005). Power-user
   options live under **Advanced**, at the bottom of the relevant section.
   A precise term may follow the plain words in brackets where it adds clarity for a knowledgeable
   sailor: "at low tide (MLLW)", "at high tide (MHHW)".
8. **Changes apply immediately.** No OK/Apply/Cancel. Undo for ordinary changes; confirmation
   only for things that can't be undone or affect safety (deleting a route, resetting, import).
9. **Honest about data.** Stale, lost or poor data is visible at a glance (Vision §1.7.6): grey
   boat, chart status colours, "no chart here".
10. **Glanceable.** Key numbers readable at 1 m in sunlight (FR-UI-004); three palettes, the
    night one preserving night vision (FR-CHT-005).
11. **The same structure everywhere, native feel on each.** One layout logic on Pi, Windows,
    Android and the browser; Android back gesture and Material components, but the same places
    for the same things.
12. **Safe by default.** Accidental input can't do harm: the screen can be locked for spray
    (FR-UI-005), destructive actions have undo or confirmation.
13. **Emergencies favour being found over being safe from mistakes**. MOB is
    used rarely, under stress, maybe by someone who has never used the app. It is **always
    on the chart, in the same corner, works with one ordinary tap, and is just as easy to cancel**. A
    false MOB costs a tap to cancel; a MOB that can't be found in time can cost a life. This
    overrides principle 3's caution and the usual "hold for dangerous actions" pattern.

## 9.3 Where things live (proposed layout)

We're almost out of corners. The answer is the pattern apps converged on:
**corners for status and the one emergency control, an edge for map tools, and a single
navigation bar for everything else.**

```
┌───────────────────────────────────────────────────────┐
│ [MOB]           [● GPS 9 sats]         [data boxes …] │  ← top-left: MOB (one tap), then status chips
│                                                   [⊕]│  ← right edge: map tools
│                                                   [⊖]│     zoom +/−, north/course-up,
│                    CHART                          [N]│     layers, measure
│                                                   [◎]│     follow boat
│                                                       │
│                                                       │
├───────────────────────────────────────────────────────┤
│   Dashboard  ·  Chart  ·  Storage  ·  Settings        │  ← navigation bar (rail on the
└───────────────────────────────────────────────────────┘     left in landscape)
```

- **Navigation bar** (bottom in portrait; a rail down the left in landscape, as Material does,
  to save height on 800×480): **Dashboard** · **Chart** · **Storage** · **Settings**, each an icon
  with a small label. the app opens on the **Dashboard**,
  first in the rail; the full-screen chart, called **Home** until then, is **Chart**, second, its
  icon a map folded in two places. **Data** is removed for the MVP (it returns as the Dashboard, docs/10). Five at most. **Navigate removed**: the route is made and
  followed on the chart (tap panel, route bar; FR-NAV-013). **Storage**,
  between them: saved routes, markers and tracks, loaded back onto the chart from there, and
  later import and export (ADR-0009; words in docs/11).
  getting charts is not a place of its own: after the first time it's
  rare. It lives in Settings → Charts, and a **banner** on the Chart page asks when something needs doing
  (no charts yet, updates, not checked lately, withdrawn charts), with one action and "Later".
  When all is well nothing shows on the chart; Settings → Charts has the status (FR-CUR-003).
  While charts download or update, a small progress chip shows (a warning takes its place
  meanwhile). Messages have a row of their own under the corner buttons and the speed, so they
  don't move as their words or the speed change (FR-CHT-019). Settings
  → Charts opens the chart manager itself (status, Check now, Update all, the area's charts),
  no page in between; and where the map or the boat has no detailed charts that NOAA offers, a
  card asks "No charts here. Download charts?" (Not now / Yes; FR-ACQ-008).
- **Status chips, top left:** alarms (chart status only as the banner, when it
  needs attention). Each opens the
  place that fixes it.
- **The position**: no chip while all is well; tapping the boat opens its
  card (where it is by GPS, speed and heading, GPS signal and source, Drop marker). With no good
  position, why ("Not connected", "Position lost", "No connections on …") shows at the top
  middle in the speed's place, with no link; the bottom left stays clear.
- **Buttons over the chart**: one scheme for every round map button
  (zoom, orientation, follow): light, every icon in the same dark ink; the selected one inverted
  (dark, white icon), as the chosen option looks in Settings. No orange on them: orange is the
  boat's colour and marks calls to action. The boat needn't match the buttons.
  switches that are on are orange too, everywhere (Settings and Layers
  alike, not each layer's own colour); a choice of colour schemes may come later.
- **Map tools, right edge:** in the top corner, level with crew overboard on the left, Layers with
  the clock under it (FR-CHT-019); zoom +/−; bottom right, following and orientation (while
  following, Course up and North up buttons, the active one highlighted; not following, a
  sight button to go back to the boat; head-up later); later, measure.
- **Android, edge to edge** (FR-UI-002; what differs under *Phones* below).
  - **The chart reaches every edge of the screen** but the one the places are on. Nothing over
    it changes the map's size.
  - **The places** stay dark in every palette: they make the app recognizable at a glance. Two
    menus, chosen from pictures in Settings → Display: **Mini**, a pill of icons over the chart
    (across the bottom upright, down the left on its side), and **Full**, with names (a bar
    upright, the rail on its side). Mini is good both ways and maybe the
    default; being tried as the default on phones, with Full the default on bigger screens. A
    phone on its side is always Mini (it's too short for the rail).
  - **The helm strip**, top center: a pill only as wide as its figures. The speed; following,
    the distance and time to the next route point; on a wide screen, the distance and arrival
    at the end. What doesn't fit is left out from the end (the drawer has it all). With no
    position, why. **No depth**: phones rarely have it, and the Dashboard shows it.
  - **The drawer** holds everything else: an alarm (red, above anything else in it, until dealt
    with; Show moves the chart to what it's about), then a tapped spot, Layers or the wind's
    sheet, else the route and the messages. With nothing to say it isn't there. Under 600 dp
    wide it stands on the bar or floats above the mini menu, with the timeline in it; wider, it's
    a card at the bottom left, and the timeline a bar along the bottom.
  - **The drawer's size** works as Google's bottom sheets do (whatever is
    standard there). It has set heights: folded (the route and messages only), **open**, its
    default (as tall as what's in it, up to about half the screen; a tapped spot on a small
    screen always half), and **full**: as tall as what's in it, up to the whole screen, over the
    strip and the buttons but never the places. With little in it, it stays short.
    - Dragged by any part of it, it follows the finger. Let go while moving (125 dp/s or more),
      it goes to the next height that way; slower, it goes on once 56 dp past the height it came
      from, else back; let go still, to the nearest.
    - A drag up on its contents makes it taller first, then scrolls them; down scrolls them back
      first. Dragged down, Layers, the wind and a tapped spot close; the route and messages fold.
    - A tap on its handle (48 dp high to the finger) goes up a height at a time, then down, and
      never closes anything. Back goes from full to open first.
    - On a wide screen its card keeps its width at full height, so the chart stays beside it
     .
  - **A tapped spot's card** shows each thing's chart symbol beside it, and bridge clearances and
    dangers' depths with the tide. Its tide opens to the diagram, which moves the timeline when
    dragged, and to the other stations near there.
  - **The tide message** can be dismissed: it's back when Tides is turned off and on, or
    the app restarts.
  - **The wind has a button**, not a layer (it changes the whole chart, and is
    turned on and off often), always at the bottom left. It's built on Android; the desktop still
    has the layer and "Show on chart". A tap shows the wind. It stays above the opened route and
    messages wherever there's room under the strip; a tapped spot's card, Layers and the wind's
    sheet take its place.
  - **The wind's colors** take the button's place while it shows: a tap opens the wind's sheet; their
    arrow hides the wind and folds them into a round button in the same place, and a tap on that
    brings both back (one tap each way). The busy mark takes the arrow's
    place, which still hides the wind, so they don't change size.
  - **The screen stays on** while the app is on it, on any page: Settings →
    Display, **Keep the screen on**, on unless turned off.
  - **First run** (from mock-ups; `StartScreens.kt`) is five steps, each with its
    buttons always in view: the **safety notice** (the desktop's words, the only one that can't be
    passed over), **why Android will ask** for location and notifications, then it asks;
    **this device's GPS and the boat's connection** (with no GPS it says so, and Find connections is
    the main button); **Keep the screen on**; and **charts**, with the mobile data switch. Find asks
    whether this is the boat's Wi-Fi, then lists what answers. Only a new install gets the steps (it
    has no settings file yet), and goes on from the same one if it's closed part way; anyone else
    gets the notice, once. "Not now" to location means Android asks when the app is next opened
    after setup. On a tablet they're in a card. **An alarm shows over any of them.**
  - **Just started, with no position,** the strip says "Getting your position…" for 15 s, with no
    warning (it warned of this device's GPS before the boat's had connected).
    This device's GPS is never "connecting": with the boat's connections still to open, the strip
    says what's wrong with those ("Waiting for your boat's Wi-Fi"); with none, "Waiting for a GPS
    signal".
  - **Mobile data for charts and weather** is one switch in Settings → Connections, off at first
    (FR-ACQ-006). While it's off, "Use mobile data?" comes up for a download the
    user asks for, and when they turn the wind on or open its sheet with no forecast, or an old
    one: **Just this time** (about 3 minutes for the forecast), **Always** (the switch) or **Not
    now** (the wind doesn't ask by itself again for an hour). It says how much there is to
    download, where that's known. Moving the chart never asks. The wind's sheet says it's waiting
    for Wi-Fi.
  - **Find connections and Add by address** scroll into view as they open.
  - **The wind fades in and out** (Android): it flashed white coming and black
    going. The chart stays until the wind is ready; then the map changes under a picture of how it
    looked, which fades out once the map is drawn (three seconds at most, and gone at once if the
    map moves). `WindShow.kt`.
  - **Following the boat comes back** when a card that moved the map is closed,
    on the chart and in a dashboard's chart, unless the sailor has moved the map since or the map
    isn't set to move back.
  - **Editing a dashboard**, its tools take the menu's place, at the bottom, down the side or
    where the rail was (docs/10 §10.12), and the tiles stay where they are.
  - **An alarm over a dashboard** is above the menu, as on the chart. Its Show opens the chart with
    the ship's card.
  - **The timeline's text** grows to 120% at most: its rows have fixed heights.
  - **Following keeps the boat clear of the drawer**: above it, or to the right of its card.
  - **Course up and North up stay two buttons**: one tap to either, not tap after tap.
  - **Text**: five of Material's sizes (28, 22, 16, 14, 12 sp), all following the phone's text
    size; from 150% a row's buttons go under its words. The names of the places stop growing
    at 150%, where four still fit. Buttons are drawn at 44–48 dp with 56 dp to touch (FR-UI-004).
  - **Pictures over words**: Layers and the wind's styles are pictures with names; the words are
    behind an info button.
  - **Dark mode**: a setting of the device, chosen from pictures in
    Settings → Display (Same as phone, the default; Light; Dark). It darkens the app's own
    screens, dashboards too, while the chart stays Day, with Dusk's dark backgrounds and brighter
    text (11:1 on a card, secondary text about 6:1 or more; Dusk's is only 3.6:1). Only while
    Colors is Day; Dusk and Night, the boat's setting, change the chart and the rest together.
    *The desktop:* the same, `display.dark_mode` (this screen's): **Same as Windows**
    (the default, Windows' own setting), Light, Dark; on the Pi, with no system setting to
    follow, Light and Dark. In QML, `Theme.c`/`Theme.keep` are the app's colors (`Theme.palette`,
    "dark" in dark mode) and `Theme.m`/`Theme.mkeep` the chart's (`Theme.chart`): the map's
    paint, its icons and what ChartView draws on it.
    - What matches the chart or is drawn over it stays in the chart's colors: route point
      numbers, the wind's colors, Layers' pictures, the time's haze. A chart symbol on a card is
      on a patch of the chart's water, as its black lines wouldn't show on the dark card.
    - Accents keep their color as fills, but as text, icons or thin lines they turn light on a
      dark card, at Dusk and Night too (the dark blues were about 2:1).
    - The phone's status icons follow what's behind them: the chart, or the page.
- **Phones** (Android, mock-ups from the S3 spike): held upright, phone or
  tablet, the navigation is a bar along the bottom; on its side, the rail on the left, as on the
  desktop (a tablet held upright too has the bar). The chart's buttons keep
  their places and size. The chart doesn't turn or tilt under the fingers:
  north up or course up only.
  - **No zoom buttons on a small screen** by default (pinch zooms); a setting brings them back,
    as a dashboard's chart tile can already hide them (`zoom_buttons`).
  - **The tap card** takes about the bottom half of the screen, above the bar. If the tapped
    spot would be under it, the map moves up so the spot shows above the card (below the route
    bar, when there's a route); if the spot is already in the visible half, the map stays still. When the card
    closes, the map moves back, if it hasn't been moved since (Q24). On its side, the card is a panel beside
    the rail instead.
  - **On a dashboard**, everything about the chart stays inside its tile (the
    card and the route's progress, each can be turned off; docs/10 §10.12). *Before:*
    on a phone the card opened over the instruments' half.
- ~~**Quick panel**~~ *Removed:* the chart stays clear. Safety depth is in
  Settings → Boat; brightness, day/dusk/night colours and the screen lock will be in Settings →
  Display. If at-sea use shows they need to be closer, revisit with real use on the boat.
- **MOB** (principle 13): top left on the chart, apart from the other buttons and looking like
  them, with a **red life ring** as its icon. On the Chart page it's **always there**, with no
  setting to hide it, and nothing covers it: a card pulled all the way up stops below it. A chart
  tile has it too unless it's turned off in the tile's setup, and a dashboard can have a **MOB
  tile**, all of it the button. Settings and Storage don't have one. **One tap** marks the
  position at once, sounds the alarm for 10 seconds and opens the Chart page with the way back,
  called **"Crew overboard"**:
  distance and bearing in large figures, the time since, the position to read out over the radio,
  and the boat and the mark both kept in view. While the alarm sounds, a red banner has
  **Silence**, a button that counts down the seconds and fills until it presses itself: an alarm
  this seldom heard mustn't leave anybody looking for how to stop it. Silence stops only the
  sound. A large **"Cancel"** button stays on that view:
  one tap, then "Crew overboard canceled · Undo" for 15 seconds, with the place kept as a marker (off the
  chart, in Storage) in case it was real. On the other pages a red line says it's still on and
  **Show** goes back to it. Wet-screen false triggers are accepted as the price of never hunting
  for it. A hardware button (where the boat has one) is to do the same.
- **Data boxes:** along the top or side, user-chosen (SOG, COG, depth, wind, ...).
- **Tap on the chart:** what's here (chart object info, position, range and bearing from the
  boat) in a sheet with actions (go to, add route point, add marker, measure). That replaces OpenCPN's
  right-click menu, with no hidden gesture.

Where the examples go:

| Feature | Home | Also from |
|---------|------|-----------|
| Downloading/updating charts | Settings → Charts | the banner when charts need attention |
| Safety depth | Settings → Boat | |
| Connections (NMEA, Signal K, GPS) | Settings → Connections | the position-source chip |
| Palette and brightness | Settings → Display | |
| Alarms (anchor, depth, XTE, ...) | Settings → Alarms | the alarm chip; the chart (anchor watch) |
| Wi-Fi (Pi, F10R) | Settings → Wi-Fi | |

**Settings sections**, by task, not by internals: **Boat** (name, draft, air draft, safety
depth) · **Display** (palette, brightness, text size, data boxes) · **Units** · **Alarms** ·
**Connections** · **Charts** (sources, updates, storage) · **Backup & transfer** (ADR-0006) ·
**About**. Each ends with its own **Advanced**. *Built so far:* Boat (safety
depth, mast height, dangers ahead), Connections, Wi-Fi (only where the app manages it),
Display, Units, Charts (the chart manager) and About (diagnostics); an Advanced appears only
where a section has advanced settings.

## 9.4 Don't forget (what dedicated plotters and ECDIS have that apps drop)

- [ ] **Alarms** that escalate, need acknowledging, sound with the screen off or the app in the
      background, and are listed in one place: anchor drag, shallow water, XTE, arrival, data loss.
      the first, ships passing close (and rescue beacons): Settings → Alarms, a red
      card with Silence, a sound per screen. Since: the anchor watch, the timer,
      dangers ahead with a chime and an alarm close ahead. Not yet: escalation, the
      screen off, the app in the background, shallow water, XTE, arrival, data loss.
- [x] **MOB**: on the chart, one tap, marks position instantly, range/bearing back, one tap
      to cancel (principle 13).
- [ ] **Anchor watch** with a radius drawn on the chart. the anchor alarm tile on a
      dashboard (drop, type a position, raise; the alarm in the core, on the ships' card, also for
      no position). Not yet: the circle on the chart.
- [ ] **Chart honesty**: overscale indication (done: FR-CHT-011), "no chart here", chart quality where
      known, updates status (FR-CUR), "not for navigation" where it applies.
- [ ] **Data-source status**: which GPS, fix quality, age; staleness shown on the boat symbol.
- [ ] **Orientation modes** (north-up, course-up, head-up) and a look-ahead offset.
- [x] **Night use**: brightness down to nearly off, red/dark night palette. *(palettes done; brightness sets the screen's own backlight on Linux (panel or HDMI monitor), else dims the picture.)*
- [ ] **Screen lock** for spray and wet hands (FR-UI-005).
- [ ] **Units**: knots/km/h/mph, m/ft/fathoms, true/magnetic, lat/lon formats.
- [x] **Cursor readout**: a tapped point's position and range/bearing from the boat. *(every tap opens the panel with them.)*
- [ ] **Measure** distance and bearing.
- [ ] **Hardware**: works with buttons/keys/rotary encoders where present (Pi), not only touch.
- [ ] **No internet, no account** for anything at sea.
- [ ] **Survive power loss** (NFR-REL-002) and come back exactly as left.
- [ ] **Troubleshooting** under Advanced: raw NMEA view and logging.
- [ ] **Accessibility**: text size, colour not the only signal (NFR-USE-003).

## 9.5 Choices made with these principles

- **A rail on the left in landscape,** on the 800×480 screen too, rather than everything on the
  chart behind a menu button.
- **MOB always on the chart,** one tap, easy to cancel (principle 13): better hit by mistake and
  canceled than not found when it's needed. On the chart and the dashboards that have a chart or
  its tile, rather than on every page, so it keeps one place and looks like the buttons round it.
- **No mockups up front:** the details evolve as they're tried and tested on the devices.

## Sources

- Garmin GPSMAP touch: [Tips and Shortcuts](https://www8.garmin.com/manuals/webhelp/gpsmap_touch/EN-US/GUID-368CF644-60DC-41BE-8083-EC8D89CF8D9F.html), [GPSMAP 8000 manual](https://www8.garmin.com/manuals/webhelp/gpsmap8000/EN-US/GPSMAP_8000_OM_EN-US.pdf), [Sharing and managing user data](https://www8.garmin.com/manuals/webhelp/gpsmap7400-7600/EN-US/GUID-A260CCAD-8589-44FB-8C69-9DD33259216D.html)
- Raymarine LightHouse 4: [Menus](https://docs.raymarine.com/81406/en-US/latest/Menus-53AB1799.html), [Shortcuts menu](https://docs.raymarine.com/81406/en-US/latest/ShortcutsMenu-574B54FB.html), [Saving display settings](https://docs.raymarine.com/81406/en-US/latest/SavingMFDSettings-D389FC97.html), [Saving user data](https://docs.raymarine.com/81406/en-US/latest/SavingUserData-C80AD8A3.html), [Environmental conditions best practice](https://docs.raymarine.com/81394/en-US/latest/BestPracticeConsiderMFDEnvironmenta-4CD1310C.html)
- Simrad/B&G: [NSX System Guide](https://www.bcf.com.au/on/demandware.static/-/Library-Sites-bcf-shared-library/default/product-manuals/NSX-System-Guide.pdf), [Zeus Touch quick guide](https://www.psicompany.com/man-prod-info/BandG/Zeus/ZEUS-TOUCH-Quick-Guide.pdf)
- Navionics: [review by a professional navigator](https://casualnavigation.com/navionics-app-reviewed-by-a-professional-navigator/)
- savvy navvy: [Navigating the interface](https://help.savvy-navvy.com/en/article/getting-started-navigating-the-savvy-navvy-interface-9rjxtf/), [Practical Sailor review](https://www.practical-sailor.com/marine-electronics/navigation-app-review-savvy-navvy/)
- Orca: [Yachting Monthly review](https://www.yachtingmonthly.com/reviews/gear-reviews/oraca-app-and-display-2-review), [PBO test](https://www.pbo.co.uk/reviews/gear/is-the-upgraded-orca-navigation-system-better-than-a-traditional-chartplotter-we-test-it-over-450-miles-to-find-out)
- OpenCPN user reports: [OpenMarine forum (Pi touch screen)](https://forum.openmarine.net/showthread.php?pid=3039), [Trawler Forum](https://trawlerforum.com/threads/opencpn-vs-polarview-polarnavy.68808)
- Wet screens and touch: [OCC forum](https://forum.oceancruisingclub.org/PrintTopic7942.aspx)
- Signal K: [applicationData (WebApps docs)](https://demo.signalk.org/documentation/Developing/Plugins/WebApps.html)
