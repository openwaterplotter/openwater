# Desktop app: building and testing

The desktop app (`app-desktop/`) is Qt 6.8 with MapLibre Native Qt 4.0 (Core and Quick, BSD-2).
It runs on Windows, Linux, the Raspberry Pi and the F10R panel PC.

## Building

**Windows:**
```
powershell -ExecutionPolicy Bypass -File tools\build-maplibre-qt.ps1   # once: MapLibre for Windows (long)
powershell -ExecutionPolicy Bypass -File tools\build-desktop.ps1       # the app
build\desktop-win\chartplotter.exe --data testdata\downloads
```
The data folder (`testdata/downloads/`, gitignored) holds the map's label fonts
(`python tools/fetch-fonts.py`) and, if wanted, test maps. None is needed to run the app: with no
charts it shows the world map. The optional `puget-sound.mbtiles` is an OpenStreetMap vector map
in the OpenMapTiles schema, made with [Planetiler](https://github.com/onthegomap/planetiler), e.g.
`java -jar planetiler.jar --download --area=washington --bounds=-123.2,47.0,-122.0,48.3
--output=puget-sound.mbtiles`; the app shows it when no charts are installed, and the Pi's frame
measurements (S1) use it.

**Linux** (native, e.g. Debian 13): `tools/build-desktop.sh [build folder]` builds MapLibre the first
time and then the app; its header lists the packages it needs. CI builds this way.

CMake also builds the Rust core (`core/chartcore-ffi`, a `cxx` bridge) through Corrosion, so cargo
must be on `PATH`.

**MapLibre patches:** MapLibre Native Qt's pinned commit and our local patches are listed, with why
each is there, in `tools/patches/series`, which every build script reads (Windows, Linux, the Pi).
After a patch changes, rebuild MapLibre (incremental, quick). The Pi then needs
`deploy-pi.sh pi@<ip>`, not only the binary. The Android app's MapLibre has its own list,
`tools/patches/android/series`: a patch to MapLibre Native's core belongs in both.

## Where things live

- **Charts** come from the chart manager's folder (`--charts <dir>`, default `<app data>/charts`):
  the newest `chartset-N.mbtiles` there is shown, and reloaded when rebuilt. A change to what
  compiled charts contain bumps `enc::compile::FORMAT`; installed chart sets of an older format are
  rebuilt by themselves when the app opens.
- **Settings** (ADR-0006) live in `--settings <file>` (default `<app data>/settings.db`). Use a
  throwaway file in tests.
- **One copy per settings file:** a second start brings the first window forward. A test run with
  its own `--settings` is separate, or add `--new-instance`.

## Colors in QML

QML colors are always written as the *day* color, through `Theme.c("#...")` (turned dark at dusk
and night) or `Theme.keep("#...")` (dark surfaces, accents), never as a bare color literal
(FR-CHT-005). What's drawn on the map stays in the chart's colors: `Theme.m()` and `Theme.mkeep()`.

## Buttons and switches

A button is an `AppButton` (or one built on it: `BarButton`, `DialogButton`, `MapButton`,
`RouteBarButton`) in the page's colors, and a switch an `AppSwitch` or a `SwitchRow`. They take
keyboard focus with Tab, press with Space or Enter, show a ring while focused, and give a screen
reader a role and a name: a button with no words, an icon, sets `accessibleName`.

## Test hooks

Command-line options for testing and screenshots. Times are seconds after the map is up.

| Option | What it does |
|---|---|
| `--set key=value` | Sets a setting for this run (repeatable), e.g. `--set units.depth=feet`, `--set display.palette=night` |
| `--on-screen x,y` | Opens on the monitor containing that desktop point, without taking the focus, so a test window doesn't pop up over other work |
| `--size 800x480` | The window's size (800x480 is the small Pi screen) |
| `--page <page>` | Opens on a page: `chart`, `settings/units`, `storage/charts` (a Storage section), `dashboard`, `dashboard/add` (the Add dialog), `dashboard/style` (Style open; `dashboard/style/tiles` on a tab), `dashboard/<tile id>` (unlocked, with that tile's setup open), `dashboard/<tile id>/<value path>` (one of a bars tile's values). The app otherwise opens on the dashboard, or on the chart with `--bench`, `--chart`, `--view`, `--tap`, `--drag`, `--wheel`, `--palette-change` or `--touch-targets` |
| `--view lat,lon,zoom` | Where the map looks |
| `--chart <name>` | Shows one compiled cell from the data folder instead of the chart set |
| `--open-charts`, `--charts-get` | Opens the chart manager, or its Get charts step |
| `--screenshot x.png`, `--screenshot-after <s>` | Saves what the window shows, then quits |
| `--state-out state.json` | With `--screenshot`: also saves the core's state at that moment, for scripted checks |
| `--palette-change dusk` | Switches the palette on a running map, 4 s in |
| `--time-shift <hours>` | Moves the timeline ahead, 6 s in (tiles that follow it too). Negative: back, on a dashboard with a graph, after twice as long as it goes back, so the graph has a past |
| `--tap x,y` | A finger's tap 5 s in (or at `--tap-after <s>`); repeat it for one every 2 s after. E.g. to explain a symbol |
| `--drag x1,y1,x2,y2`, `--wheel x,y` | A mouse drag, a wheel notch, at `--drag-after <s>` (default: the tap's time) |
| `--turn 0` | The picture unturned (the F10R's screen turning) |
| `--grab <file.png>` | Asks the copy already running, as the same user, to save what it shows. For a kiosk: `tools/pi/grab.sh pi@<ip> out.png` |
| `--touch-targets` | Crosshairs for calibrating a touch screen |
| `--import <file.gpx>` | Reads a GPX file to import at start; with `--page storage`, shows what's in it as the Open dialog would |
| `--in-app-files` | Import and Export through the app's own list of places (This device, USB drives), as on the Pi, instead of Windows' dialogs |
| `--nmea host:port` | Adds an unsaved TCP source, first and on any network, e.g. chartsim: `--nmea localhost:10110` |
| `--bench`, `--bench-mode drag\|pan\|panzoom` | Frame measuring (below) |

## Data connections in tests

Data connections are one ordered list (setting `connections.list`, Settings → Connections,
ADR-0008): devices on the network (TCP) and broadcasts (UDP) the user adds, and places for the USB
GPS (found by itself) and gpsd (used when running); higher in the list wins. Network ones open only
on the boat's Wi-Fi (`connections.boat_wifi`) or with no Wi-Fi (on Android only with a cable, never
over mobile data: `boat_net.rs`), and `localhost` always. So on a PC on Wi-Fi, set its Wi-Fi as the
boat's (or `--set connections.boat_wifi=<SSID>`) to reach another machine.

A test list with one NMEA 0183 source:
```
--set "connections.list=[{\"type\":\"nmea0183_tcp\",\"id\":\"c1\",\"host\":\"localhost\",\"port\":10110,\"on\":true}]"
```
A Signal K server (FR-DAT-003; chartsim is one) is `{\"type\":\"signalk\",\"id\":\"c1\",\"host\":\"localhost\",\"port\":3000,\"on\":true}`
in that list. With the server's "Ask before sharing data" on, the app asks for access and waits until
it's approved (on chartsim's Signal K tab), then keeps the token in the entry.

On the Pi, point the app at the PC running chartsim: `/opt/chartplotter/run.sh --nmea <pc-ip>:10110`.

## End-to-end runs

`tools/tests/end_to_end.py` runs the built app against chartsim over each kind of connection:
NMEA 0183, an NMEA 2000 gateway, and Signal K with "Ask before sharing data" on (the script
approves the app's access request). Each case starts a chartsim of its own on ports of its own
(18180, 20110, 20111, 23000), so one already running is left alone, and the app with a throwaway
settings file. It checks the state the app saved (`--state-out`) against chartsim's: the position,
speed and course, the connection receiving, and on NMEA 0183 the AIS ship and its close-ship alarm.
```
python tools/tests/end_to_end.py --on-screen <x,y> [--only signalk] [--out <folder>]
```
`--on-screen` puts the test windows at a point on a monitor out of the way.
Build chartsim first (`cargo build` in `sim/`). `--out` keeps each case's logs, screenshot and state.

## Measuring frames

Count frames with `QSG_RENDER_TIMING=1 QT_FORCE_STDERR_LOGGING=1` ("frame rendered" lines):
following a moving boat should be about 5 a second, idle 0.

On the Pi, `--bench --bench-mode drag --view 47.62,-122.38,14` through
`/opt/chartplotter/measure-s1.sh 70 0 ...` strokes a finger across the map through the real input
path and reports fps and CPU. A Pi 4B with real charts manages about 35 fps on average and 20 at the
lowest, the render thread at about 80% of a core. `pan` and `panzoom` set the map's position instead
of dragging.

## QML tests

The QML tests (the pure JavaScript of the QML, e.g. the dashboard's layouts, and components loaded
alone with a stand-in core) run with `ctest --test-dir <build folder>` after a build. It first copies
the built module to `<build folder>\qmltest`; after that, one file by hand:
```
qmltestrunner -platform offscreen -import <build folder>\qmltest -input app-desktop\tests\tst_dialogs.qml -o out.txt,txt
```
On Windows, qmltestrunner writes nothing to the console without `-o`.

The same `ctest` runs qmllint over the app's QML and fails on any warning (`app-desktop/.qmllint.ini`
says what it checks). `core` and `chartStyles` are typed (CoreBridge, ChartStyles), so a misspelled
property on them is caught. A line that's right but can't be checked (a Loader's own property, a
duck-typed focus item) ends in `// qmllint disable missing-property`.

It also fails on a color written straight into the QML, not through `Theme` (`qml_colors`,
`app-desktop/tests/qml-colors.cmake`). A line that must keep its color (the dimmer, a mask) says why
in a comment containing `bare color`.
