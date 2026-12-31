// The app's window: the rail and its pages (Dashboard, Chart, Storage, Settings), and over the
// chart shown, the cards, bars, dialogs and chips, each placed here from its own file. It keeps
// the state they share: the route, the tapped spot, the timeline, the layers switched on.
import QtQuick
import QtQuick.Shapes
import "Strip.js" as Strip
import "Times.js" as Times

Window {
    id: window

    // Set from C++ before this runs (see main.cpp).
    // --chart: one fixed chart's style, contour depths and bounds; empty otherwise.
    required property string fixedStyleUrl
    property var fixedContours: []
    property var fixedBounds: []
    // Without charts: the world map only (--bench: the OSM test map).
    required property string osmStyleUrl
    required property string blankStyleUrl
    // Prepares the chart set's style for MapLibre (ChartStyles in C++).
    required property ChartStyles chartStyles
    required property bool bench
    property bool scripted: false
    // "panzoom": pan and zoom between z11 and z14 (worst case: new tiles all the time).
    // "pan": pan at a fixed z12.5, like following own ship.
    required property string benchMode
    // The Rust core (CoreBridge in C++): own-ship state and connection status.
    required property CoreBridge core
    property var frameCounter: null

    // ---- The on-screen keyboard (FR-UI-010): on touch screens without a keyboard (eglfs:
    // the Pi, the F10R), or with --keyboard (testing), whenever a text field has focus. On any
    // other touch screen (a window on the Pi, a Windows tablet: there may be no keyboard), a
    // keyboard button at the end of the field brings it up; its Hide key puts it away. ----
    property bool keyboardAlways: false
    // The device has a touch screen (main.cpp).
    property bool touchScreen: false
    // Asked for with the keyboard button: up for any field until Hide.
    property bool keyboardWanted: false
    // Put away with Hide while typing into this field (where it comes up by itself).
    property Item keyboardDismissed: null
    // --touch-targets: crosshairs to tap for calibrating a touch screen (TouchTargets.qml).
    property bool touchTargets: false
    // Import and export through the system's Save/Open dialogs (Windows), else the app's own list
    // of places (the Pi, Linux; --in-app-files).
    property bool fileDialogs: Qt.platform.os === "windows"
    readonly property bool touchKeyboard: Qt.platform.pluginName === "eglfs" || keyboardAlways
    // The text field being typed into: what has focus, if it takes text and is shown. A field
    // hidden with the focus still in it (a dialog closed, a rename put away) isn't: the keyboard
    // button followed one there, after the typing was done.
    readonly property Item typingInto: {
        const f = activeFocusItem
        // Any item that takes typing (TextInput, TextEdit, a field of our own), found by what it has.
        return f && typeof f.insert === "function" && f.cursorPosition !== undefined && !f.readOnly // qmllint disable missing-property
               && f.visible ? f : null
    }
    readonly property bool keyboardShown: typingInto !== null
                                          && (keyboardWanted || (touchKeyboard && keyboardDismissed !== typingInto))
    // The field typed into, scrolled into view above the keyboard (a track's rename at the bottom
    // of Storage's list would be under it): each list it's in (a Flickable) scrolls just enough,
    // once the page has shrunk for the keyboard.
    onKeyboardShownChanged: if (keyboardShown) revealTimer.restart()
    onTypingIntoChanged: if (keyboardShown) revealTimer.restart()
    Timer {
        id: revealTimer
        interval: 150
        onTriggered: window.revealTyping()
    }
    function revealTyping() {
        const f = typingInto
        if (!f) return
        for (let p = f.parent; p; p = p.parent) {
            // The nearest Flickable up the tree, found by what it has.
            if (p.contentY === undefined || p.flickableDirection === undefined) continue // qmllint disable missing-property
            const top = f.mapToItem(p.contentItem, 0, 0).y - 16
            const bottom = top + f.height + 32
            const most = Math.max(0, p.contentHeight - p.height)
            if (bottom > p.contentY + p.height) p.contentY = Math.min(most, bottom - p.height)
            else if (top < p.contentY) p.contentY = Math.max(0, top)
        }
    }

    // ---- Which map: the chart set from the chart manager, reloaded whenever the core has
    // rebuilt it (a new name, e.g. "chartset-4"); or the --chart chart. ----
    readonly property string chartsetName: core.charts.chartset || ""
    // Which build this is and where its files are (main.cpp), and the graphics chip once the
    // first frame is drawn: Settings → About, for bug reports.
    property var buildInfo: ({})
    property string gpu: ""
    property var chartset: ({})
    onChartsetNameChanged: chartset = chartsetName && !fixedStyleUrl ? chartStyles.prepare(chartsetName) : ({})
    readonly property string dayStyleUrl: fixedStyleUrl || chartset.url || osmStyleUrl || blankStyleUrl
    // In the boat's palette (FR-CHT-005): the same style with its colours converted, which
    // MapLibre loads like any new style (tiles are local, so it's quick).
    readonly property string styleUrl: chartStyles.repaint(dayStyleUrl, Theme.chart)

    // ---- Colours: day, dusk or night (FR-CHT-005; Theme.qml), and brightness ----
    Binding { target: Theme; property: "styles"; value: window.chartStyles }
    Binding { target: Theme; property: "chart"; value: window.core.settings["display.palette"] ?? "day" }
    // Dark mode (display.dark_mode): Windows' own setting followed with "system"; elsewhere
    // (the Pi) there's none to follow, so it's light unless Dark is chosen.
    Binding { target: Theme; property: "darkMode"; value: window.core.settings["display.dark_mode"] ?? "system" }
    Binding { target: Theme; property: "systemDark"; value: Qt.platform.os === "windows" && Qt.styleHints.colorScheme === Qt.ColorScheme.Dark } // qmllint disable missing-property
    readonly property real brightness: (core.settings["display.brightness"] ?? 100) / 100

    // ---- Chart mode: an ENC chart is shown ----
    // Its contour depths and [west, south, east, north], from its generated style.
    readonly property var chartContours: fixedStyleUrl ? fixedContours : (chartset.contours || [])
    readonly property var chartBounds: fixedStyleUrl ? fixedBounds : (chartset.bounds || [])
    readonly property bool chartMode: !!chartContours && chartContours.length > 0
    // The boat's safety depth in metres, from the settings (ADR-0006: kept by the core, saved,
    // per boat). Changing it restyles the chart at once: the tiles carry raw depths, and the
    // expressions below decide the colours (ADR-0003).
    readonly property real safetyDepth: core.settings["boat.safety_depth"] ?? 5.0

    // ---- Units (settings "units.*"). Values stay in the core's units (metres, knots, litres);
    // the core writes them in the user's (chartcore::text, one copy for both apps). ----
    readonly property string depthUnit: core.settings["units.depth"] ?? "metres"
    readonly property string speedUnit: core.settings["units.speed"] ?? "knots"
    readonly property string fuelUnit: core.settings["units.fuel"] ?? "gallons"
    readonly property string temperatureUnit: core.settings["units.temperature"] ?? "fahrenheit"
    readonly property string pressureUnit: core.settings["units.pressure"] ?? "with_temperature"
    // The unit settings together. Each wrapper below reads it, so a binding that shows a number
    // is written again when the units change (a binding follows the properties it reads).
    readonly property string unitsKey: [depthUnit, speedUnit, fuelUnit, temperatureUnit, pressureUnit].join()
    // `value` as `what`: "distance" (metres), "speed" (knots), "tide_height", "whole_height",
    // "limit_height", "boat" (metres), "fuel", "fuel_rate" (litres), "bearing", "duration" (s).
    function unitText(what, value) { void unitsKey; return core.unitText(what, value) }
    // A unit as {factor, offset, symbol}: a dashboard kind's (from SI), or "height" (metres),
    // "knots", "litres".
    function unitLine(kind) { void unitsKey; return core.unitLine(kind) }
    // A number setting's value as Settings shows it, in the unit it's stepped in.
    function settingText(key, unit, value) { void unitsKey; return core.settingText(key, unit, value) }
    // A dashboard value of `kind` (SI) from Signal K `path`: {text, unit, side}.
    function shownValue(kind, path, si) { void unitsKey; return core.shownValue(kind, path, si) }
    readonly property var depthU: unitLine("depth")
    // Heights (clearances, the mast) in feet where depths are in fathoms, as charts give them.
    readonly property bool heightsInMetres: depthUnit === "metres"
    readonly property var heightU: unitLine("height")
    // Distances on the water in nautical miles, or miles or km with mph or km/h.
    readonly property var distanceU: unitLine("distance")
    readonly property var speedU: unitLine("knots")
    // A boat's own measures (safety depth, mast, a ship's draft): fathoms are for chart depths
    // only, so feet then; in metres to a tenth.
    function boatText(metres) { return unitText("boat", metres) }
    function lengthText(key, metres) { return settingText(key, "m", metres) }
    function speedText(knots) { return unitText("speed", knots) }
    // Gallons are US gallons.
    function fuelText(litres) { return unitText("fuel", litres) }
    function fuelRateText(litresPerHour) { return unitText("fuel_rate", litresPerHour) }
    // One −/+ step of a number setting (`def` from core.settingsSchema). Lengths ("m") step in
    // the display unit and land on a round display value; others use the registry's step.
    function stepLength(def, direction) {
        if (!def) return
        core.setSetting(def.key, stepValue(def, core.settings[def.key] ?? def.default, direction))
    }
    // The value one step from `value` (Settings, Alarms' Adjust steps a draft, saved together).
    function stepValue(def, value, direction) {
        // Lengths, speeds and fuel burn step in the shown unit, landing on a whole step there.
        const next = core.settingStep(def.key, def.unit, value, direction, def.step)
        return Math.max(def.min, Math.min(def.max, next))
    }
    // The scripted steps of a test run (TestHooks.qml), from the command line: made only when
    // one is asked for.
    property string paletteChangeTo: ""
    property real timeShiftTo: NaN
    property real safetyChangeTo: NaN
    property bool openChartsAtStart: false
    property bool getChartsAtStart: false
    Loader {
        active: window.paletteChangeTo !== "" || !isNaN(window.timeShiftTo) || !isNaN(window.safetyChangeTo)
                || window.openChartsAtStart || window.getChartsAtStart
        sourceComponent: TestHooks {
            app: window
            onOpenCharts: charts.open()
        }
    }

    // --view lat,lon,zoom: where the map starts (testing). Empty: the default below.
    property string startView: ""
    readonly property var view: startView.split(",").map(Number)
    readonly property bool hasStartView: view.length === 3 && view.every(v => !isNaN(v))


    readonly property string noShip: '{"type":"FeatureCollection","features":[]}'

    // ---- The app's places (docs/09 §9.3): "dashboard" (where the app opens), "chart",
    // "storage", "settings", and "charts": the chart manager, over the chart, opened from
    // Settings → Charts, the chart status chip or the banner. ----
    property string page: "chart"
    // The page to start on: "dashboard", or "chart" for a test of the map (main.cpp); --page
    // names another, e.g. "settings/units".
    property string startPage: ""
    onPageChanged: {
        tapAt = null
        backToNow()
        if (page === "charts" && !charts.opened) charts.open()
        if (page !== "charts" && charts.opened) charts.close()
    }
    Connections {
        target: charts
        function onOpenedChanged() {
            if (charts.opened) window.page = "charts"
            else if (window.page === "charts") window.page = "chart"
        }
    }
    // Esc goes back to the chart from anywhere (keyboard users; the rail does it by touch).
    Shortcut {
        sequence: "Esc"
        onActivated: {
            if (window.chartShown && window.tapAt) window.tapAt = null
            else window.page = "chart"
        }
    }

    NavRail {
        id: rail
        visible: !window.bench
        // parent: the window's root item, which is the screen turned when the picture is
        // turned (ScreenTurn), so not always the window's own size.
        vertical: parent.width >= parent.height
        // The chart manager is reached from Settings → Charts, and Settings stays lit while it's
        // open: Home is then the one way back to the chart.
        page: window.page === "charts" ? "settings" : window.page
        x: 0
        y: vertical ? 0 : parent.height - height
        width: vertical ? 88 : parent.width
        height: vertical ? parent.height : 68
        // Dashboard again while it's open: its controls come up (no hint),
        // so a dashboard filled by a chart can still be edited.
        onSelected: (page) => {
            if (page === "dashboard" && window.page === "dashboard") dashboardPage.poke()
            else window.page = page
        }
        fullScreenAvailable: window.hasWindowSystem
        fullScreen: window.visibility === Window.FullScreen
        onFullScreenToggled: window.toggleFullScreen()
    }
    // Full screen and back (FR-UI-012): the rail's button, and F11 as on any desktop app. The
    // choice is kept by main.cpp.
    readonly property bool hasWindowSystem: Qt.platform.pluginName !== "eglfs"
    function toggleFullScreen() {
        if (!hasWindowSystem) return
        visibility = visibility === Window.FullScreen ? Window.Windowed : Window.FullScreen
    }
    Shortcut {
        sequence: "F11"
        onActivated: window.toggleFullScreen()
    }
    // Everything but the rail: the chart and what's over it, and the other pages. Above the
    // on-screen keyboard while it's up (it covers a rail along the bottom).
    Item {
        id: stage
        x: rail.visible && rail.vertical ? rail.width : 0
        y: 0
        width: parent.width - x
        height: parent.height - Math.max(rail.visible && !rail.vertical ? rail.height : 0,
                                         window.keyboardShown ? keyboard.height : 0) - window.timeBarHeight
    }

    // On the Pi (eglfs) there is no window system: the window is the whole screen.
    // A test run kept out of the way (--on-screen) starts hidden: main.cpp shows it, without it
    // taking the focus.
    property bool showLater: false
    visibility: showLater ? Window.Hidden : Qt.platform.pluginName === "eglfs" ? Window.FullScreen : Window.Windowed
    // --size WxH (testing other screens, e.g. the 800×480 Pi display; FR-UI-009).
    property string startSize: ""
    width: startSize ? Number(startSize.split("x")[0]) : 1280
    height: startSize ? Number(startSize.split("x")[1]) : 800
    title: "OpenWater Chartplotter"
    color: Theme.c("#a9cde8")

    // The chart (ChartView.qml): the map and its style layers, over the whole stage.
    ChartView {
        id: chartView
        window: window
        core: window.core
        chartStyles: window.chartStyles
        viewName: "home"
        // Settings, Display (as Android's): the + and − buttons, on unless turned off.
        showZoomButtons: window.core.settings["display.zoom_buttons"] !== false
        anchors.fill: stage
        // Not drawn while a dashboard is (docs/10 §10.12): its own chart tile is the chart then.
        visible: window.page !== "dashboard"
    }
    // ---- The chart on the screen: a dashboard's chart works as the Chart page's does, except
    // the timeline. The Chart page's, or the dashboard's chart tile. What's
    // drawn over a chart (the tap panel, the route bar, cards, chips, its dialogs) follows it,
    // and goes in chartArea, where it is. ----
    readonly property var dashChart: dashboardPage.chartView
    readonly property var shownChart: page === "dashboard" && dashChart ? dashChart : chartView
    // A chart is there to use: the Chart page, or a dashboard with a chart tile the tap panel
    // fits in (ChartView.wideEnough, 340 x 240) while it isn't being edited or set up.
    // Not while dashboards slide past: what's drawn over the chart would slide over the rail.
    // The dashboard's controls bar is up (set by DashboardPage): what the window draws over a
    // chart tile keeps off it, the chart's credit line included.
    property bool dashControlsUp: false
    readonly property bool chartShown: page === "chart"
        || (page === "dashboard" && !!dashChart && dashChart.wideEnough && !dashboardPage.editing && !dashboardPage.dialogOpen
            && dashboardPage.swipe === 0)
    // The zoom as the chart's label and the bug report show it (one place, so they agree): rounded
    // down, as the tiles shown are the level below until a level is reached, so 8.99 is "8.9".
    function zoomShown(zoom) { return (Math.floor(zoom * 10) / 10).toFixed(1) }
    // The cards made for the Chart page's width (the route bar, the wind's key, the connection
    // status, the chart banners) need about as much: on a narrower chart tile they'd overflow it.
    readonly property bool chartRoomy: chartShown && (page === "chart" || chartArea.width >= 440)
    // Another chart (another dashboard's): what was open over the last one closes.
    onShownChartChanged: { tapAt = null; layersOpen = false; windStyleOpen = false }
    // Where the shown chart is, in the window.
    Item {
        id: chartArea
        readonly property rect r: window.page === "dashboard" && window.dashChart ? dashboardPage.chartRect
                                                                                  : Qt.rect(stage.x, stage.y, stage.width, stage.height)
        x: r.x; y: r.y; width: r.width; height: r.height
    }
    // Cards for the whole boat (dangers ahead, a ship too close, notices): along the top of the
    // chart, but on a dashboard across the page, not squeezed into its chart tile.
    readonly property bool cardsOnPage: page !== "chart"
    Item {
        id: pageLane
        x: window.cardsOnPage ? stage.x : topLane.x
        y: stage.y
        width: window.cardsOnPage ? stage.width : topLane.width
        height: stage.height
    }
    // What of the chart the window uses (the map most of all).
    readonly property var map: shownChart.map
    readonly property var layersButton: shownChart.layersButton
    readonly property var timeButton: shownChart.timeButton
    readonly property var speedChip: shownChart.speedChip
    readonly property var tideChipBox: shownChart.tideChipBox
    // What of the window the chart uses.
    readonly property alias chartsItem: charts
    readonly property alias explainPanelItem: explainPanel
    readonly property alias watchListItem: watchList
    // The dashboards, for Storage → Dashboards to list, order, import and export.
    readonly property alias dashboardsItem: dashboardPage



    // ---- The tides layer (FR-ENV-001): off by default, turned on with the
    // Layers button. A blue "T": these are places with predictions, most without a gauge, so not
    // Chart No. 1's signal-station or tide-gauge symbols. From zoom 10; the
    // names appear when zoomed in further. ----
    readonly property int tideMinZoom: 10
    readonly property bool tidesLayerOn: core.settings["map.tides"] === true
    // Read once, the first time the layer is on (3,500 stations).
    property string tideStationsJson: ""
    onTidesLayerOnChanged: if (tidesLayerOn && tideStationsJson === "") tideStationsJson = core.tideStations()

    // ---- The currents layer (FR-ENV-002): off by default, with the Layers button. ----
    readonly property bool currentsLayerOn: core.settings["map.currents"] === true
    readonly property color currentInk: Theme.mkeep("#1d4f91")

    // ---- The wind layer (FR-ENV-003, ADR-0010): wind barbs from the forecast
    // kept, at the time shown: a staff pointing into the wind, feathers for its strength (a half 5
    // knots, a full 10, a pennant 50), about 60 px apart at any zoom (the core thins the grid).
    // Off by default, with the Layers button. While it's on, the core fills in what the view
    // lacks from the newest forecast by itself when there's internet. A time
    // outside the forecast shows none. ----
    readonly property bool windLayerOn: core.settings["map.wind"] === true
    // How it's drawn ("map.wind_style", chosen at the bottom left): the speed
    // as colors with arrows the way it blows (the default), the colors with barbs, barbs alone,
    // or off (the layer stays on, so the key is there to bring it back).
    readonly property string windStyle: {
        const v = core.settings["map.wind_style"] ?? "colors"
        return v === "off" ? "colors" : v
    }
    // Whether the wind is drawn (the colors are turned on and off often while thinking about the
    // wind, so it's a switch of its own): the switch on the wind's box, "map.wind_drawn".
    readonly property bool windDrawn: core.settings["map.wind_drawn"] !== false
    // The screen kept on as a video player keeps it, for someone watching the chart or a
    // dashboard without touching the mouse or keyboard: only while this window is the one in
    // front, not minimized, and showing one of those (display.keep_screen_on, Windows). On
    // battery too: the user's own power plan rules once the app is behind another window.
    // Behind another program or minimized, the PC blanks, locks and sleeps as it's set to; the
    // app keeps running, so alarms still sound. The reason is what `powercfg /requests` shows.
    readonly property string screenOnReason: Qt.platform.os !== "windows" || !core.settingsReady
        || core.settings["display.keep_screen_on"] === false || !active
        || visibility === Window.Minimized || visibility === Window.Hidden ? ""
        : page === "chart" ? "OpenWater: chart on screen"
        : page === "dashboard" ? "OpenWater: dashboard on screen" : ""
    onScreenOnReasonChanged: core.keepScreenOn(screenOnReason)
    // Which forecast ("map.wind_model"): the best there is at each place and
    // time (HRRR where it covers, GFS elsewhere and after), or one model alone.
    readonly property string windModel: core.settings["map.wind_model"] === "gfs" ? "gfs" : "hrrr"
    readonly property var windModelNames: ({ "hrrr": "HRRR (Recommended)", "gfs": "GFS" })
    // A band of color for each 5 knots, or 5 mph, or 10 km/h; in knots for the colors.
    readonly property real windBandStep: speedUnit === "kmh" ? 10 : 5
    readonly property real windBandKn: windBandStep / speedU.factor
    readonly property var windForecast: core.weather.forecast || null
    readonly property bool windDownloading: !!core.weather.downloading
    // When a forecast was made, as a clock time ("16:00"), and when the next is due: a run is out
    // about 5 hours after it starts and the next starts 6 hours later ("6 h ago" would read as
    // stale, though a run is at least 4 hours old when it comes out).
    function windMadeAt(madeUnix) { return pastTime(madeUnix) }
    // "in about 4.5 hours", "in about 40 minutes": how long, not a clock time.
    function windNextDue(madeUnix) {
        void clockNow
        const s = Math.max(0, madeUnix + 11 * 3600 - Date.now() / 1000)
        if (s < 3600) {
            const m = Math.max(1, Math.round(s / 60))
            return "in about " + m + (m === 1 ? " minute" : " minutes")
        }
        return "in about " + (s / 3600).toFixed(1) + " hours"
    }
    // Whether the newer one is due by now.
    function windBehind(madeUnix) {
        void clockNow
        return Date.now() / 1000 > madeUnix + 11 * 3600
    }
    // How long ago: "40 minutes ago", "5 hours ago", "2 days ago" (on the wind card, how old the
    // forecast is rather than a clock time).
    function agoText(unix) {
        void clockNow
        const s = Math.max(0, Date.now() / 1000 - unix)
        const n = (v, one) => v + " " + one + (v === 1 ? "" : "s") + " ago"
        if (s < 3600) return n(Math.max(1, Math.round(s / 60)), "minute")
        if (s < 48 * 3600) return n(Math.round(s / 3600), "hour")
        return n(Math.round(s / 86400), "day")
    }
    // Where the wind comes from, in words: "the southwest".
    function windFromText(deg) {
        const names = ["north", "northeast", "east", "southeast", "south", "southwest", "west", "northwest"]
        return "the " + names[Math.round(((deg % 360) + 360) % 360 / 45) % 8]
    }
    // Download the forecast for the area on the screen.
    function downloadWind() {
        const corners = shownChart.viewCorners()
        const lats = corners.map(c => c[0]), lons = corners.map(c => c[1])
        core.weatherDownload(Math.min(...lons), Math.min(...lats), Math.max(...lons), Math.max(...lats))
    }
    onWindLayerOnChanged: askWind()

    // ---- Other ships, from AIS (FR-DAT-010, ADR-0008 §6). Chart No. 1 has no symbol for them,
    // so as ECDIS draws AIS targets (IEC 62288): a narrow triangle pointing along the heading
    // (else the course), with a dashed course line to where it will be in 6 minutes, as for our
    // own boat. A ship that's moored, anchored or not moving is smaller, without a line, and named
    // only when zoomed in (a marina mustn't bury the chart). One that has missed its reports is
    // gray and crossed out. Under our own boat. ----
    readonly property bool shipsLayerOn: core.settings["map.ais"] !== false
    // Green, as ECDIS draws AIS targets: dark ink was lost among the chart's black symbols at the
    // docks.
    // Strings, not `color`s: MapLibre reads a QML color object as a function and draws the default
    // black (the course lines were black).
    readonly property string shipInk: Theme.mkeep("#138a3d")
    readonly property string shipLostInk: Theme.mkeep("#8a8f98")
    // Passing close (alarms.rs): red and bigger, as ECDIS draws a dangerous target, until it's
    // clear (silencing quiets it, the danger stays drawn). A rescue beacon: a red circle with a
    // cross.
    readonly property string shipAlarmInk: Theme.mkeep("#d92d20")
    // Still ships (moored, anchored) matter least zoomed out: hidden below zoom 9, unless passing
    // close (ADR-0008 §6).
    readonly property int stillShipsMinZoom: 9

    // ---- Markers (FR-NAV-014): an orange dot ringed in white, each where it was dropped, under
    // the ships and the boat (one dropped at the boat mustn't hide it). A tap opens its card
    // (explainAt). ----
    // What a marker can mark, in the core's markers::ICONS order: the icon
    // picked when one is dropped at a spot, and the words its card uses.
    readonly property var markerKinds: [
        { "id": "marker", "label": "Marker" },
        { "id": "fish", "label": "Fish" },
        { "id": "crab_pot", "label": "Crab pots" },
        { "id": "rock", "label": "Rock" },
        { "id": "obstruction", "label": "Obstruction" },
        { "id": "anchorage", "label": "Anchorage" },
        { "id": "favorite", "label": "Favorite" },
        { "id": "dive", "label": "Dive site" }
    ]
    function markerLabel(id) { return (markerKinds.find(k => k.id === id) || markerKinds[0]).label }
    // A marker's name (FR-NAV-014): its own, else what it marks.
    function markerName(m) { return m.name || markerLabel(m.icon) }
    // Each kind's icon, as an image file (drawn in chart_styles.cpp), for the map and the picker.
    readonly property var markerIcons: {
        const out = {}
        for (const k of markerKinds)
            out[k.id] = chartStyles.markerIcon(k.id, Theme.mkeep("#f08c00"), Theme.mkeep("#1e2a33"), Theme.m("#ffffff"),
                                               "marker-" + k.id + "-" + Theme.chart)
        return out
    }
    // ---- Tracks (FR-NAV-005): the ones shown from Storage and the one being recorded, as lines
    // under the markers. Fetched again when the core says they've changed. ----
    readonly property bool recording: !!core.trackRecording.start_unix
    property string tracksData: noShip
    property real tracksVersionSeen: -1
    // From the newest recorded point to the boat, moving with it: points are
    // taken only every so many meters, and the line stopping short of the boat looked as if
    // recording had stopped. Its own small source, so a fix doesn't send the whole track again.
    readonly property string trackTailData: {
        const last = core.trackRecording.last
        if (!last || !core.hasPosition || core.positionStale) return noShip
        return JSON.stringify({ type: "Feature", properties: {}, geometry: {
            type: "LineString", coordinates: [[last[1], last[0]], [core.longitude, core.latitude]] } })
    }

    // From zoom 10, as the tide stations: zoomed out further they'd crowd the
    // chart. Hidden markers can't be tapped.
    readonly property int markerMinZoom: 10

    // The arrow icons, drawn in main.cpp.
    // The boat in the course line's red, so boat and line read as one.
    readonly property string boatIcon: chartStyles.boatIcon(Theme.mkeep("#e0201b"), Theme.m("#ffffff"), "boat-red-" + Theme.chart)
    readonly property string boatIconStale: chartStyles.boatIcon(Theme.mkeep("#8a8f98"), Theme.m("#ffffff"), "boat-stale-" + Theme.chart)

    Component.onCompleted: {
        if (startPage !== "" && startPage !== "charts") {
            // "settings/units": a page, and a section in it ("storage/tracks": a section).
            const [p, section] = startPage.split("/")
            page = p
            if (section && p === "storage") storagePage.section = section
            // Test: "dashboard/t2" unlocked, setting up tile t2; "dashboard/t2/<path>", one of its bars.
            else if (section && p === "dashboard") dashboardPage.testOpen(startPage.split("/").slice(1))
            else if (section) settingsPage.section = section
        }
        // The chart's style objects (ChartView.addParameters), then the chart's restyling.
        if (tidesLayerOn) tideStationsJson = core.tideStations()
        chartView.addParameters()
        if (chartMode) chartView.restyleChart(true)
        chartView.addWindHiders()
        chartView.tryStart()
    }
    // Restyling only applies to a chart: add it when one appears, drop it when it goes.
    onChartModeChanged: chartView.restyleChart(chartMode)




    // No charts installed (the count is known: it is 0, not missing): wider than the 100 nm area.
    function noCharts() { return chartsState.installed_count === 0 }
    // An image file the core or ChartStyles wrote, as a URL QML can load.
    function fileUrl(path) {
        return !path ? "" : path.startsWith("/") ? "file://" + path : "file:///" + path
    }



    // ---- Tap to explain (FR-CHT-009): what's charted under the finger, in plain words, from
    // the core (enc::explain). It lists everything there, also symbols that gave way to
    // others where they crowd, so it doubles as the chart's legend, and the
    // safety issues there (bridges, overhead lines, wrecks, rocks, obstructions, buoys, beacons,
    // lights) from the finest chart covering the spot even where the map hasn't drawn them yet. ----
    // [lat, lon] of the explained spot; null: nothing open.
    property var tapAt: null
    // The last question [lat, lon, zoom, radius], asked again when a setting changes (units,
    // safety depth), so the words follow.
    property var explainAsked: null
    // ---- Ships in the chart card (FR-DAT-010): a tap near ships lists them
    // first in the card, then what's charted there, as the tide and the current are. ----
    // The ships tapped, by MMSI, nearest first.
    property var tappedShips: []
    // Their latest figures, while they're on the chart.
    readonly property var tappedShipViews: shipsLayerOn
        ? tappedShips.map(m => core.shipList.find(s => s.mmsi === m)).filter(s => !!s) : []
    // Ships being watched: ticked in their section of the card, they're
    // bracketed on the chart (as ECDIS marks a selected target) and kept in a row each above
    // the card, until unticked or forgotten. For this run only: ships come and go.
    property var watchedShips: []
    readonly property var watchedViews: shipsLayerOn
        ? watchedShips.map(m => core.shipList.find(s => s.mmsi === m)).filter(s => !!s) : []
    // The watched ship whose row is open, its brackets lit on the chart (0: none).
    property int openWatch: 0
    // The ships selected: in the card, or the open watched row.
    readonly property var selectedShips: openWatch && tappedShips.indexOf(openWatch) < 0
                                         ? tappedShips.concat([openWatch]) : tappedShips
    function watching(mmsi) { return watchedShips.indexOf(mmsi) >= 0 }
    function setWatching(mmsi, on) {
        watchedShips = on ? (watching(mmsi) ? watchedShips : watchedShips.concat([mmsi]))
                          : watchedShips.filter(m => m !== mmsi)
    }
    // A watched ship the core has forgotten (20 minutes unheard) leaves the list.
    Connections {
        target: window.core
        function onShipListChanged() {
            const left = window.watchedShips.filter(m => window.core.shipList.some(s => s.mmsi === m))
            if (left.length !== window.watchedShips.length) window.watchedShips = left
        }
    }
    onWatchedShipsChanged: if (!watching(openWatch)) openWatch = 0
    // The ships drawn within a finger's reach of `point`, nearest first: the ship, or with the
    // timeline ahead its ghost.
    function shipsAt(point) {
        if (!shownChart.shipsLayerOn) return []
        const near = []
        const hideStill = shownChart.mapViewNow().zoom < stillShipsMinZoom
        for (const s of core.shipList) {
            if (hideStill && s.still && !s.alarm) continue
            const marks = [s.position]
            if (timeOffset > 0 && s.ghost) marks.push(s.ghost)
            const d = Math.min(...marks.map(m => {
                const p = shownChart.latLonToScreen(m.lat, m.lon)
                return Math.hypot(p.x - point.x, p.y - point.y)
            }))
            if (d < shownChart.fingerPixels * 1.4) near.push([d, s.mmsi])
        }
        return near.sort((a, b) => a[0] - b[0]).map(n => n[1])
    }
    // Open the card on a ship (the alarm's words, a close pass on the timeline): where it is.
    function showShip(mmsi) {
        const s = core.shipList.find(x => x.mmsi === mmsi)
        if (!s) return
        explainSpot(s.position.lat, s.position.lon)
        tappedShips = [mmsi]
    }
    function explainAt(point) {
        const ships = shipsAt(point)
        const at = shownChart.screenToLatLon(point.x, point.y)
        explainSpot(at[0], at[1])
        tappedShips = ships
        boatTapped = boatAt(point)
        tappedMarker = markerAt(point)
        tappedTrack = trackAt(point)
    }
    // The boat tapped: its card, with its position, motion and GPS.
    property bool boatTapped: false
    function boatAt(point) {
        if (!core.hasPosition) return false
        const p = shownChart.latLonToScreen(core.latitude, core.longitude)
        return Math.hypot(p.x - point.x, p.y - point.y) < shownChart.fingerPixels * 1.4
    }
    // A marker tapped (FR-NAV-014): its index in core.markers, the nearest; -1 for none.
    property int tappedMarker: -1
    function markerAt(point) {
        if (map.zoomLevel < markerMinZoom) return -1
        let best = -1, bestD = shownChart.fingerPixels * 1.4
        core.markers.forEach((m, i) => {
            if (m.shown === false) return
            const p = shownChart.latLonToScreen(m.lat, m.lon)
            const d = Math.hypot(p.x - point.x, p.y - point.y)
            if (d < bestD) { best = i; bestD = d }
        })
        return best
    }
    // A shown track tapped: its id, the nearest line within a finger's
    // reach; "" for none. The one being recorded has its chip instead.
    property string tappedTrack: ""
    function trackAt(point) {
        let best = "", bestD = shownChart.fingerPixels
        for (const f of JSON.parse(tracksData).features) {
            if (!f.properties.id) continue
            for (const line of f.geometry.coordinates) {
                let a = shownChart.latLonToScreen(line[0][1], line[0][0])
                for (let i = 1; i < line.length; i++) {
                    const b = shownChart.latLonToScreen(line[i][1], line[i][0])
                    // From the tap to the nearest point of the piece a-b.
                    const dx = b.x - a.x, dy = b.y - a.y
                    const len2 = dx * dx + dy * dy
                    const t = len2 > 0 ? Math.max(0, Math.min(1, ((point.x - a.x) * dx + (point.y - a.y) * dy) / len2)) : 0
                    const d = Math.hypot(a.x + t * dx - point.x, a.y + t * dy - point.y)
                    if (d < bestD) { best = f.properties.id; bestD = d }
                    a = b
                }
            }
        }
        return best
    }
    function explainSpot(lat, lon) {
        const at = [lat, lon]
        selectedWp = -1
        layersOpen = false
        tapAt = at
        explainAsked = [at[0], at[1], map.zoomLevel, shownChart.fingerPixels * shownChart.metresPerPixel(at[0])]
        askExplain()
    }
    // Explain the spot, and the tide there, which depends on what's charted (FR-ENV-001).
    function askExplain() {
        const a = explainAsked
        const day = tideDay()
        core.explainAt(a[0], a[1], a[2], a[3], tideStationChosen, tideReach(), day[0], day[1])
        askCurrent()
        askWind()
    }
    // The wind at the spot, at the time shown, on any tap where a forecast kept covers it, the
    // wind layer on or not (FR-ENV-003).
    function askWind() {
        if (!tapAt) {
            core.windClear()
            return
        }
        const arrival = windRoutePoint ? windRoutePoint.arrival : 0
        core.windAt(tapAt[0], tapAt[1], arrival || 0)
    }
    // A route point tapped: the wind when the boat gets there. Null for any
    // other tap.
    readonly property var windRoutePoint: {
        const i = selectedWp
        const p = i >= 0 ? wps[i] : null
        if (!p || !tapAt || Math.abs(p[0] - tapAt[0]) > 1e-9 || Math.abs(p[1] - tapAt[1]) > 1e-9) return null
        return { "index": i, "arrival": (core.routePlan.arrivals || [])[i] || 0 }
    }
    onWindRoutePointChanged: askWind()
    Timer { id: windTapSlide; interval: 250; onTriggered: window.askWind() }
    // The wind for the spot shown, once it's the answer for it.
    readonly property var windHere: {
        const w = core.wind
        return tapAt && w.kn !== undefined && Math.abs(w.lat - tapAt[0]) < 1e-9
               && Math.abs(w.lon - tapAt[1]) < 1e-9 ? w : null
    }
    Connections {
        target: window.core
        function onSettingsChanged() {
            if (window.tapAt && window.explainAsked) window.askExplain()
        }
    }
    // The answer, once it's for the spot shown (until then: still looking). Compared within
    // 1e-9 degrees: the numbers come back through JSON, which may change the last digit.
    readonly property var explained: {
        const e = core.explain
        return tapAt && Math.abs(e.lat - tapAt[0]) < 1e-9 && Math.abs(e.lon - tapAt[1]) < 1e-9 ? e : null
    }
    // The card over the tapped spot: the map moves it clear (ChartView.clearOfCard), once the
    // card has its answer and again each time it grows over it (its tide and the rest come a
    // moment later, and a tall card would still cover it), until a finger moves the
    // map (coverChecked). While the map glides there, the glide goes on to the new place.
    function checkCardCover() {
        const c = shownChart
        if (!tapAt || !explainShown || !explainPanel.visible || c.coverChecked) return
        // (A glide following the boat, which turns or zooms: checked when it stops.)
        if (c.gliding && !c.panGliding()) {
            coverAgain.restart()
            return
        }
        const r = explainPanel.mapToItem(c.map, 0, 0, explainPanel.width, explainPanel.height)
        c.clearOfCard(tapAt[0], tapAt[1], r, explainPanel.side)
    }
    Timer { id: coverAgain; interval: 120; onTriggered: window.checkCardCover() }
    onExplainShownChanged: Qt.callLater(checkCardCover)
    Connections {
        target: explainPanel
        function onHeightChanged() { Qt.callLater(window.checkCardCover) }
        function onYChanged() { Qt.callLater(window.checkCardCover) }
    }
    // Always a panel: at least the position, how far from the boat, and
    // "Add route point"; then what's charted there, if anything.
    readonly property bool explainShown: !!explained
    onTapAtChanged: {
        // A new spot (or none): its ships, boat and marker, if any, are set after this (explainAt).
        tappedShips = []
        boatTapped = false
        tappedMarker = -1
        tappedTrack = ""
        markerSpot = null
        tideStationChosen = ""
        shownChart.coverChecked = false
        if (!tapAt) {
            core.tideClear(); core.currentClear(); core.windClear()
            // The card closed: the map back where it was if the card moved it (ChartView). Always,
            // with no setting for it as on Android.
            shownChart.moveBack()
        }
        // Somewhere else tapped, or the card closed: no hazard picked (but one picked in the
        // suggested route's list stays marked while the list is up).
        const h = hazardById(selectedHazard)
        if (h && !suggestCard.visible && !(tapAt && Math.abs(tapAt[0] - h.lat) < 1e-9 && Math.abs(tapAt[1] - h.lon) < 1e-9))
            selectedHazard = -1
    }

    // ---- Tide here (FR-ENV-001): on water with a charted depth or clearance,
    // that figure with the tide and the nearest station's tide, with others nearby to switch to.
    // A tap on a station is that station's tide alone. Times are this device's, so the day is its
    // local day. ----
    // The station picked from the list; empty: the nearest.
    property string tideStationChosen: ""
    // The day's curve and the other stations open. Stays as it was for the next tap.
    property bool tideOpen: false
    // The curve to have: a day either side of the time shown, so it can slide under the line in
    // the diagram ahead of the answers that follow it. On whole 10 minutes, as its points are.
    function tideDay() {
        const shown = Math.round((Date.now() / 1000 + timeOffset) / 600) * 600
        return [shown - 86400, shown + 86400]
    }
    // How close to a station a tap is a tap on it, in metres: only where they're drawn.
    function tideReach() {
        return shownChart.tidesLayerOn && explainAsked && explainAsked[2] >= tideMinZoom ? explainAsked[3] : 0
    }
    function askTide() {
        if (!tapAt) return
        const day = tideDay()
        core.tideAt(tapAt[0], tapAt[1], tideStationChosen, tideReach(), day[0], day[1])
    }
    // The height moves on, and the day ends.
    Timer {
        running: !!window.tapAt && window.chartShown
        interval: 60000
        repeat: true
        onTriggered: window.askTide()
    }
    // The answer, once it's for the spot shown. Compared as `explained` is.
    readonly property var tide: {
        const t = core.tide
        return tapAt && t.seq && Math.abs(t.lat - tapAt[0]) < 1e-9 && Math.abs(t.lon - tapAt[1]) < 1e-9 ? t : null
    }
    readonly property var tideStation: tide ? (tide.stations.find(s => s.id === tide.chosen) || null) : null
    // Tide heights in tenths, as tide tables give them; in feet where depths are in fathoms.
    function tideHeightText(metres) { return unitText("tide_height", metres) }
    // ---- Times of day (setting "units.time"): 24-hour (14:30), 12-hour
    // (2:30 PM), or as this device writes them (its regional settings: Qt says "AP" for a 12-hour
    // clock). Every time in the app is written through these. ----
    readonly property string timeSetting: core.settings["units.time"] ?? "device"
    readonly property bool clock12: timeSetting === "12h"
        || (timeSetting === "device" && /a/i.test(Qt.locale().timeFormat(Locale.ShortFormat)))
    // An hour and minute: "14:30" or "2:30 PM".
    function hmText(h, m) { return Times.hm(h, m, clock12) }
    // A Date's time of day, in this device's zone.
    function clockOf(date) { return hmText(date.getHours(), date.getMinutes()) }
    // An hour mark on a timeline or graph: "14:00" or "2 PM".
    function hourMark(date) { return Times.hourMark(date.getHours(), clock12) }
    function timeOfDay(unix) { return clockOf(new Date(unix * 1000)) }
    // A position as the tap card's header writes it (the core's explain.rs): degrees and decimal
    // minutes, "47°40.912′ N  122°24.601′ W".
    function positionText(lat, lon) {
        const part = (v, pos, neg, width) => {
            const a = Math.abs(v)
            let deg = Math.trunc(a)
            let min = Math.round((a - deg) * 60000) / 1000
            if (min >= 60) { deg += 1; min -= 60 }
            return String(deg).padStart(width, "0") + "°" + min.toFixed(3).padStart(6, "0") + "′ " + (v < 0 ? neg : pos)
        }
        return part(lat, "N", "S", 2) + "  " + part(lon, "E", "W", 3)
    }
    // A time gone by: just the clock today, else with the date.
    function pastTime(unix) {
        const at = new Date(unix * 1000)
        return (at.toDateString() === new Date().toDateString() ? "" : Qt.formatDate(at, "MMM d") + " ") + clockOf(at)
    }
    // The boat's speed, and its heading or course (FR-GPS-011), in a line.
    function boatMotionText() {
        const speed = "Speed " + speedText(core.sogKnots)
        // No heading and no course yet (e.g. a GPS that hasn't moved): speed only.
        if (!core.orientationSource) return speed
        const way = core.orientationSource === "heading" ? "heading "
                  : core.orientationSource === "cog" ? "course " : "last course "
        return speed + ", " + way + bearingText(core.orientationDeg)
    }

    // ---- Tidal current card (FR-ENV-002): tap a current station (the Currents
    // layer): its name, the speed now, and the day's current as a curve, flood above the line and
    // ebb below, under a red line pinned at the time shown, dragged like the tide's. Names are
    // never on the map, only here. ----
    // How close to a station a tap is a tap on it, metres: about half an arrow, only where they're drawn.
    function currentReach() {
        return shownChart.currentsLayerOn && explainAsked && explainAsked[2] >= shownChart.currentArrowZoom ? explainAsked[3] * 2.6 : 0
    }
    function askCurrent() {
        if (!tapAt) return
        const reach = currentReach()
        if (reach <= 0) return
        const day = tideDay()
        core.currentAt(tapAt[0], tapAt[1], reach, day[0], day[1])
    }
    // The answer, once it's for the spot shown (compared as `explained` is).
    readonly property var current: {
        const c = core.current
        return tapAt && c.seq && Math.abs(c.lat - tapAt[0]) < 1e-9 && Math.abs(c.lon - tapAt[1]) < 1e-9 ? c : null
    }
    // The card follows as the time moves, four times a second at most, and each minute.
    Timer { id: currentCardSlide; interval: 250; onTriggered: window.askCurrent() }
    Timer {
        running: !!window.tapAt && window.chartShown
        interval: 60000
        repeat: true
        onTriggered: window.askCurrent()
    }
    // The tap card showing a current, or the tide's curve: the shown chart's timeline opens, where
    // it has one, to move the time and watch it change.
    readonly property bool timeCardShown: explainShown && chartShown && !bench && ((!!current && currentOpen) || (!!tide && tideOpen))
    // The current's graph open, as the tide's. Stays as it was for the next tap.
    property bool currentOpen: false
    onTimeCardShownChanged: if (timeCardShown) openTimeBar()
    // The card's headline (the station's name says little): "Current 0.4 kn"
    // (its direction beside it, currentToward), or "Current: slack".
    function currentMoving(c) {
        return !!c && c.kn !== undefined && c.kn !== null && Math.abs(c.kn) >= c.slack_kn
    }
    function currentWords(c) {
        if (!c || c.kn === undefined || c.kn === null) return "Current —"
        if (!currentMoving(c)) return "Current: slack"
        return "Current " + (c.estimated ? "about " : "") + speedText(Math.abs(c.kn)) + ","
    }
    function currentToward(c) { return currentMoving(c) ? (c.kn > 0 ? c.flood_deg : c.ebb_deg) : 0 }
    // The next turn, from the time shown: "Slack at 8:17 PM, in 1 h 02", "Strongest 1.8 kn at
    // 9:40 PM, in 2 h 30". The slack itself, while already slack, is when it turns ("Slack" over
    // "Slack in 1 h 02" would read as two things).
    function currentNextWords(c) {
        const n = c.next
        if (!n) return ""
        const when = " at " + dayAndTime(n.unix) + ", in " + durationText(n.unix - c.at)
        if (n.kind === "slack") return (currentMoving(c) ? "Slack" : "Turns") + when
        return "Strongest " + speedText(Math.abs(n.kn)) + when
    }

    // New labels mean laying out every tile, unlike the areas' colours: not while the slider moves.
    readonly property bool timeSliding: timeBar.scrubbing || graphScrubbing
    // The tide diagram is being dragged.
    property bool graphScrubbing: false

    // ---- The timeline (FR-UI-013; docs/10 §10.7; TimeBar.qml): a bar
    // across the bottom that pushes the screen up, showing what happens at another time: the tide,
    // its depths, a ghost boat on the trip. Alarms and logs keep to the real time (the core's Clock). Closing it, a
    // change of page, or some minutes without a touch return to now. ----
    // Each chart has its own (a chart tile's along its bottom, ChartView's
    // timelineOpen); this is the shown chart's, which what's drawn over it follows.
    readonly property bool timeBarOpen: !!shownChart && shownChart.timelineOpen && shownChart.timelineAvailable
                                         && (page === "chart" || page === "dashboard")
    // Seconds from now of the time shown.
    property real timeOffset: 0
    readonly property real timeBarHeight: chartView.timelineOpen && page === "chart" ? 84 : 0
    // The time can be moved (the tide's and current's curves on the tap card): only where a
    // timeline shows it and leads back to now, the shown chart's or a dashboard's Timeline tile
    //.
    readonly property bool timeMovable: (!!shownChart && shownChart.timelineAvailable)
                                        || (page === "dashboard" && dashboardPage.hasTimeline)
    // The shown chart's timeline open, where it has one.
    function openTimeBar() {
        if (shownChart && shownChart.timelineAvailable) shownChart.timelineOpen = true
    }
    // Every chart's timeline closed and the time back to now: a change of page or dashboard,
    // some minutes without a touch.
    function backToNow() {
        chartView.timelineOpen = false
        if (dashChart) dashChart.timelineOpen = false
        setTimeOffset(0)
        // Fine is for the moment: the timeline opens at its usual scale.
        timeFine = false
    }
    // As far ahead as it goes, as in the core's clock.rs.
    readonly property real latestOffset: 365 * 86400
    // While the trip's grip is held: how far it has moved, seconds.
    property real planShift: 0
    readonly property bool timeShifted: timeOffset !== 0
    // How far back the time may go: never before now, so a few presses of
    // -1 h always end there; on a dashboard with a graph, as far back as its line goes.
    // And with a track being recorded and a chart on the screen, back along it.
    readonly property real trackBack: {
        const r = core.trackRecording
        const chartOnScreen = page === "chart" || (page === "dashboard" && dashboardPage.chartCount > 0)
        if (!r || !r.first_unix || !chartOnScreen) return 0
        return Math.max(0, Math.min(86400, clockNow / 1000 - r.first_unix))
    }
    readonly property real earliestOffset: bench ? 0 : -Math.max(trackBack, page === "dashboard" ? dashboardPage.historyBack : 0)
    // The timeline at a finer scale, to move it a few seconds at a time: a minute as long as an
    // hour usually is, in 1-second steps.
    property bool timeFine: false
    onEarliestOffsetChanged: if (timeOffset < earliestOffset) setTimeOffset(earliestOffset)
    function setTimeOffset(seconds) {
        const s = Math.max(earliestOffset, Math.min(latestOffset, seconds))
        if (s === timeOffset) return
        // So what's worked out from it agrees with what was asked for: it's up to 20 s old.
        clockNow = Date.now()
        timeOffset = s
        core.clockShift(s)
        timeIdle.restart()
        if (!tideSlide.running) tideSlide.start()
        shownChart.timeMoved()
        if (current && !currentCardSlide.running) currentCardSlide.start()
        if (tapAt && shownChart.windLayerOn && !windTapSlide.running) windTapSlide.start()
    }
    // To the nearest five minutes on the clock.
    function scrubTo(seconds) {
        if (timeFine) {
            setTimeOffset(Math.round(seconds))
            return
        }
        // Back at now is now: the nearest mark could be a little ahead of it.
        if (seconds <= 0 && seconds > -15) {
            setTimeOffset(0)
            return
        }
        // Back in time (a graph's past): half minutes, as a graph a point a second is 12 minutes.
        if (seconds < 0) {
            setTimeOffset(Math.round(seconds / 30) * 30)
            return
        }
        const now = Date.now() / 1000
        setTimeOffset(Math.round((now + seconds) / 300) * 300 - now)
    }
    // The shown chart's timeline closed (its ✕, its clock button): back to now, unless a
    // dashboard's timeline tile still shows the time (the two stay together).
    function closeTimeBar() {
        if (shownChart) shownChart.timelineOpen = false
        if (!(page === "dashboard" && dashboardPage.hasTimeline)) setTimeOffset(0)
    }
    function offsetText(seconds) {
        if (seconds === 0) return "Now"
        const m = Math.round(Math.abs(seconds) / 60)
        const h = Math.floor(m / 60), d = Math.floor(h / 24)
        // Under a minute (Fine, a graph's past): seconds, not "0 min".
        const parts = d > 0 ? d + " d " + (h % 24) + " h" : h > 0 ? h + " h " + (m % 60) + " min"
                    : m > 0 ? m + " min" : Math.round(Math.abs(seconds)) + " s"
        return (seconds > 0 ? "+" : "−") + parts
    }
    // Tide card follows as the time moves, four times a second at most.
    Timer {
        id: tideSlide
        interval: 250
        onTriggered: window.askTide()
    }
    Timer {
        id: timeIdle
        interval: (window.core.settings["display.time_return_minutes"] ?? 5) * 60000
        // The Chart page's bar, or a dashboard's timeline tile at another time.
        running: window.timeBarOpen || (window.page === "dashboard" && window.timeShifted)
        onTriggered: window.backToNow()
    }
    // Any touch anywhere counts. A PointHandler only watches, so what's under the finger
    // still gets it.
    Item {
        parent: window.contentItem
        anchors.fill: parent
        z: -1
        PointHandler { enabled: timeIdle.running; onActiveChanged: timeIdle.restart() }
    }

    // A route point tapped on the timeline: that place at the time the boat
    // arrives: the time moves there, the point is selected and in view, and its normal card opens.
    function timelinePick(index) {
        const arrival = (core.routePlan.arrivals || [])[index]
        const p = wps[index]
        if (arrival === null || arrival === undefined || !p) return
        setTimeOffset(arrival - Date.now() / 1000)
        selectedWp = index
        explainAtLatLon(p[0], p[1])
        shownChart.bringIntoView(p[0], p[1])
    }



    // ---- The route: one route of numbered waypoints, joined by a thick
    // line, drawn over the map like the tap ring (core.route). Editing, while not following: a
    // tap's panel adds a waypoint at the end; a selected end waypoint grows a short line with a
    // "+" at its tip, and each leg has a "+" at its middle: tap one to add a waypoint there, or
    // press and drag it to where it should go; a waypoint itself is dragged to move it. Follow
    // locks the route and shows the next waypoint and the times to it and to the end. ----
    readonly property var route: core.route || ({})
    readonly property var wps: route.waypoints || []
    readonly property bool routeFollowing: !!route.following
    readonly property bool routeEditable: wps.length > 0 && !routeFollowing && chartShown && shownChart.showRoute && !bench
    // The hazards to verify along it (FR-NAV-015; core hazards.rs): each a
    // yellow triangle on the route until acknowledged. The one picked (its id), or -1.
    readonly property var routeHazards: route.hazards || []
    property int selectedHazard: -1
    onRouteHazardsChanged: if (!hazardById(selectedHazard)) selectedHazard = -1
    function hazardById(id) { return routeHazards.find(h => h.id === id) || null }
    // A triangle tapped: its card, explaining the spot the hazard is at, with Ack.
    function openHazard(h) {
        selectedHazard = h.id
        explainAtLatLon(h.lat, h.lon)
    }
    // Picked in the suggested route's list: marked larger, and brought into view below the card
    // (the list mustn't hide it), close enough to see what it is.
    function showHazard(h) {
        selectedHazard = h.id
        const c = shownChart
        // Closing a tap card glides the map back where it was (moveBack), which would undo this
        // move: the second hazard picked would go back to where the first was picked from.
        // Picking one is a move of its own, with nothing to go back to.
        c.movedFrom = null
        tapAt = null
        const top = suggestCard.mapToItem(c.map, 0, suggestCard.height).y + 8
        c.bringIntoBox(h.at[0], h.at[1], 0, Math.max(0, top), c.map.width, c.map.height,
                       c.map.zoomLevel < 13 ? 14 : undefined)
    }
    // The waypoint tapped (0-based), or -1.
    property int selectedWp: -1
    onWpsChanged: if (selectedWp >= wps.length) selectedWp = -1
    readonly property color routeColour: Theme.mkeep("#1d4ed8")
    // Explain a position as if tapped there (a waypoint's own spot).
    function explainAtLatLon(lat, lon) {
        tapAt = [lat, lon]
        explainAsked = [lat, lon, map.zoomLevel, shownChart.fingerPixels * shownChart.metresPerPixel(lat)]
        askExplain()
    }
    // Distances in nautical miles, as plotters give them; times as h:mm or minutes.
    // Distances in the unit that goes with the speed unit: knots, nautical
    // miles; mph, statute miles (feet when under a tenth of a mile); km/h, kilometres (metres
    // under 100 m).
    function nmText(m) { return unitText("distance", m) }
    function bearingText(deg) { return unitText("bearing", deg) }
    function durationText(s) { return unitText("duration", s ?? NaN) }
    // An arrival time: just the clock today, with the weekday this week, else with the date (a
    // bare "10:59" 47 hours away reads as today). Reading clockNow makes a binding that shows this
    // refresh by itself: a route being planned at the dock doesn't change, but "if you left now" does.
    function clockText(s) {
        if (s === undefined || s === null || !isFinite(s)) return ""
        void clockNow
        const now = new Date()
        const at = new Date(now.getTime() + s * 1000)
        const days = Math.round((new Date(at).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 86400000)
        return (days === 0 ? "" : Qt.formatDate(at, days < 7 ? "ddd" : "MMM d") + " ") + clockOf(at)
    }
    // A time ahead, by the same rule, from unix seconds.
    function dayAndTime(unix) { return clockText(unix - Date.now() / 1000) }
    property real clockNow: Date.now()
    // The device's time zone changed (FR-UI-014): the QML engine keeps its own idea of it until
    // told, and every time on screen follows clockNow.
    Connections {
        target: window.core
        function onTimeZoneChanged() {
            Date.timeZoneUpdated()
            window.clockNow = Date.now()
        }
    }
    Timer {
        running: window.chartShown && !window.bench
        interval: 20000
        repeat: true
        onTriggered: window.clockNow = Date.now()
    }

    // ---- Follow: a bar at the top while there's a route to follow: its size,
    // how long it takes, Settings and Follow. While following, the strip and its card take its
    // place (as Android), on the Chart page and in a chart tile alike, with Stop
    // at the bottom of the card. ----
    RouteBar {
        id: routeBar
        app: window
        visible: window.wps.length > 0 && !window.routeFollowing && window.chartRoomy && window.shownChart.showRouteBar
                 && !window.bench
        z: 3
        // At the top, wider and roomier than it was at the bottom; the cards
        // along the top (banner, warnings, notices) start below it (window.messagesTop).
        anchors { top: chartArea.top; horizontalCenter: topLane.horizontalCenter
                  topMargin: beside ? 12 : 12 + window.stripShift
                  horizontalCenterOffset: beside ? chartMid + stripWidth / 2 + 6 - (topLane.x + topLane.width / 2) : 0 }
        // On the strip's row, to its right, the two centered together, where they fit (so the
        // strip doesn't sit above the bar); else below it.
        readonly property real stripWidth: window.speedChip ? window.speedChip.width : 0
        readonly property real chartMid: chartArea.x + chartArea.width / 2
        readonly property real pairWidth: stripWidth + 12 + wideWidth
        // What the two leave free on the side with less. Once below, it's beside again only with
        // room to spare: a digit more in the speed or the ETA doesn't move it to and fro.
        readonly property real besideSpare: Math.min(chartMid - topLane.x, topLane.x + topLane.width - chartMid) - 12 - pairWidth / 2
        property bool besideFits: false
        onBesideSpareChanged: besideFits = besideSpare >= (besideFits ? 0 : 30)
        // (Nor while why there's no position is below the strip, in the middle.)
        readonly property bool beside: !!window.speedChip && window.speedChip.visible && besideFits && !status.visible
        room: topLane.width - 24
    }

    // What the crew overboard button takes at the chart's left edge and top.
    readonly property real mobButtonRoom: shownChart.mobButtonShown ? 68 : 0

    // How far down what's at the top middle reaches: the speed, or why there's no position, and the
    // route bar while it's shown.
    readonly property real routeBarShift: !routeBar.visible ? stripShift
                                         : routeBar.beside ? Math.max(stripShift, routeBar.height + 12)
                                         : stripShift + routeBar.height + 12
    // Where the messages start (charts, notices, warnings): the second row, below the corner buttons
    // and the speed, also while there's no speed to show, so they don't move as it comes and goes.
    readonly property real messagesTop: 12 + Math.max(68, routeBarShift)
    // The strip moves left to make room for the route bar beside it.
    readonly property real stripNudge: routeBar.visible && routeBar.beside ? -(routeBar.wideWidth + 12) / 2 : 0
    // The strip at the top middle of the chart shown: what's below it starts lower.
    readonly property real speedShift: window.speedChip && window.speedChip.visible ? window.speedChip.height + 12 : 0
    // (And what's in its place with no position: why.)
    readonly property real stripShift: speedShift + (status.visible ? status.height + 12 : 0)
    // Where the cards along the top go (the chart banner, "Download charts?", the dangers-ahead
    // warning, notices) and the route bar: the stage, less the tap panel while it's open on the
    // left, so they never cover it or its close button.
    Item {
        id: topLane
        // (The ship card sits in the same place.)
        readonly property var leftCard: explainPanel.visible ? explainPanel : mobCard.visible ? mobCard
                                        : watchList.visible ? watchList : null
        // Clear of the buttons in the top corners: crew overboard, and Layers with the clock under it.
        readonly property real leftEdge: leftCard && leftCard.side ? leftCard.x + leftCard.width
                                         : chartArea.x + window.mobButtonRoom
        // (The strip, at the top middle, has them start below it: messagesTop.)
        readonly property real rightEdge: chartArea.x + chartArea.width - 68
        x: leftEdge
        y: chartArea.y
        width: rightEdge - leftEdge
        height: chartArea.height
    }

    // ---- Dangers ahead (FR-NAV-012): the core watches a corridor along the course (core.ahead)
    // and lists the rocks, wrecks, obstructions, shallow water and land in it, whatever the
    // zoom. Drawn here, over the map, like the tap ring and the course line: nothing is
    // re-tiled when it changes. ----
    readonly property var ahead: core.ahead || ({})
    // On a dashboard too: its warnings are the boat's, whatever is on the screen (docs/10 §10.12).
    readonly property bool aheadShown: !!ahead.active && (page === "chart" || page === "dashboard") && !bench
    // A danger not acknowledged yet: the corridor in warning colours, and the card.
    readonly property bool aheadAlert: aheadShown && !!ahead.alert
    // The countdown by the nearest danger: from the core's seconds at its
    // last look (every 2 s), counted down here each second in between.
    property real aheadSince: Date.now()
    property real aheadNow: Date.now()
    Connections {
        target: window.core
        function onAheadChanged() { window.aheadSince = Date.now(); window.aheadNow = window.aheadSince }
    }
    Timer {
        running: window.aheadShown && (window.ahead.hazards || []).length > 0
        interval: 1000
        repeat: true
        onTriggered: window.aheadNow = Date.now()
    }
    // "2:05", "0:45".
    function countdown(seconds) {
        const t = Math.max(0, Math.round(seconds - (aheadNow - aheadSince) / 1000))
        const s = t % 60
        return Math.floor(t / 60) + ":" + (s < 10 ? "0" : "") + s
    }

    // On a dashboard, below the buttons in the top corners of its charts where a card would cover one:
    // crew overboard is there to press whatever sounds (FR-NAV-010), on a chart too small for the
    // other buttons too.
    readonly property real dashButtonsShift: {
        if (page !== "dashboard" || dashboardPage.editing) return 0
        const wide = Math.min(560, pageLane.width - 24), left = pageLane.x + (pageLane.width - wide) / 2
        const covers = x => left < x + 56 && left + wide > x
        let shift = 0
        // From the top down, as a card moved below one chart's buttons may reach the next one's.
        const charts = dashboardPage.dashChartBoxes.filter(b => !!b.chart)
            .map(b => ({ chart: b.chart, at: dashboardPage.chartRectOf(b) })).sort((a, b) => a.at.y - b.at.y)
        for (const { chart, at } of charts) {
            const top = at.y - stage.y
            // (A card is about as high as a button. The clock is in the corner where there's no Layers button.)
            if (top < shift + 68 && top + 68 > shift
                && ((chart.mobButtonShown && covers(at.x + 12))
                    || ((chart.layersButton.visible || chart.timeButton.visible) && covers(at.x + chart.layersButton.x))))
                shift = top + 68
        }
        return shift
    }
    // Where the alarms' cards start, under what's at the top of the page.
    readonly property real alarmsTop: cardsOnPage ? 12 + dashButtonsShift
        : messagesTop + (bannerShown ? banner.height + 12 : 0) + (offerShown ? offerCard.height + 12 : 0)

    // The nearest danger ahead (AheadCard.qml).
    AheadCard {
        id: aheadCard
        app: window
        visible: window.aheadAlert && !!window.ahead.warning
        z: 4
        anchors { top: stage.top; horizontalCenter: pageLane.horizontalCenter
                  topMargin: window.alarmsTop }
        width: Math.min(560, pageLane.width - 24)
    }

    // ---- Crew overboard (FR-NAV-010, mob.rs): the core marks and keeps it. Pressed on any chart or
    // dashboard tile, it opens the Chart page with its card (MobCard) and the boat and the mark in
    // view. Pressed again, that's all it does: the mark never moves. ----
    readonly property var mob: alarm.mob || null
    readonly property bool mobOn: mob !== null
    // Pressed here, or on again after a restart or an undo.
    onMobOnChanged: mobOn ? showMob() : chartView.endMobFit()
    function pressMob() {
        core.mobMark()
        if (mobOn) showMob()
    }
    function showMob() {
        page = "chart"
        layersOpen = false
        windStyleOpen = false
        tapAt = null
        backToNow()
        // Once the card is there: the map makes room for it.
        if (chartView.startDone) Qt.callLater(() => { if (window.mobOn) chartView.startMobFit() })
    }
    // Active as the app starts: once the chart has its starting view.
    Connections {
        target: chartView
        function onStartDoneChanged() { if (window.mobOn && window.page === "chart") window.showMob() }
    }
    // "0:42", "1:02:05".
    function mobElapsed(s) {
        const t = Math.max(0, Math.floor(s || 0)), two = n => (n < 10 ? "0" : "") + n
        const h = Math.floor(t / 3600), m = Math.floor(t / 60) % 60
        return h > 0 ? h + ":" + two(m) + ":" + two(t % 60) : m + ":" + two(t % 60)
    }
    // Close by in feet or meters, as the anchor's distance: "0.1 nm" is too coarse to steer back by.
    function mobDistance(m) {
        if (typeof m !== "number") return "—"
        return m < 1000 ? unitText("whole_height", m) : nmText(m)
    }
    function mobAge(s) { return s < 120 ? Math.round(s) + " s" : durationText(s) }
    // While its alarm sounds, on every page; else "". (On the Chart page its card has the rest.)
    readonly property string mobAlarmText: mobOn && mob.sounding ? "Crew overboard" : ""
    // After that, on the other pages, a line that goes back to it; "" on the Chart page.
    readonly property string mobAwayText: !mobOn || mob.sounding || page === "chart" ? ""
        : "Crew overboard " + mobElapsed(mob.elapsed_s)
          + (typeof mob.distance_m === "number" ? " · " + mobDistance(mob.distance_m) + ", " + bearingText(mob.bearing_deg) : "")

    // ---- Ships passing close and rescue beacons (FR-DAT-010, ADR-0008 §6; alarms.rs): the core
    // decides, this card says which and how close, and sounds until silenced (core_bridge). The
    // ship stays red on the chart until it's clear. Tap the words: the ship's card. ----
    readonly property var alarm: core.alarm || ({})
    readonly property var alarmShip: {
        const first = (alarm.ships || [])[0]
        return first === undefined ? null : (core.shipList || []).find(s => s.mmsi === first) || null
    }
    // What the card says: "TEST FERRY will pass 0.3 nm away in 4 min", "Crew overboard beacon,
    // 0.4 nm away, 072° T".
    function alarmText(s) {
        if (!s) return ""
        const where = s.distance_m !== undefined && s.distance_m !== null
            ? nmText(s.distance_m) + " away, " + bearingText(s.bearing_deg) : ""
        const more = (alarm.ships || []).length > 1 ? " (and " + ((alarm.ships || []).length - 1) + " more)" : ""
        if (s.beacon) return (s.kind || "Rescue beacon") + (where ? ", " + where : "") + more
        const who = s.name || (s.kind ? "A " + s.kind.toLowerCase() : "A ship")
        // Under about 100 m, "0.02 nm" says less than the plain words.
        if (s.cpa_m < 100) return who + " is on a collision course, " + durationText(s.tcpa_s) + " away" + more
        return who + " will pass " + nmText(s.cpa_m) + " away in " + durationText(s.tcpa_s) + more
    }
    // The anchor alarm (FR-NAV-011, anchor.rs), on the same card and before the ships: sounding
    // and not silenced, what it says; else "".
    readonly property string anchorAlarmText: {
        const a = alarm.anchor
        if (!a || !a.alarm || a.silenced) return ""
        if (a.alarm === "no_position") return "Anchor alarm: no position, the anchor isn't being watched"
        return "Anchor dragging: " + unitText("whole_height", a.distance_m || 0) + " from the anchor"
    }
    function anchorLimitText(m) { return unitText("limit_height", m || 0) }
    // The countdown timer at zero (timer.rs): on the same card, so it can be
    // silenced from any page that shows it.
    readonly property string timerAlarmText: {
        const t = core.timer || {}
        return t.done && !t.silenced ? "Timer: time's up" : ""
    }
    // An alarm while this window is out of sight: minimized, or behind
    // another window. Windows shows a notification with what it is, Silence and Show
    // (alarm_notice.cpp), and the taskbar button flashes until the window is brought back.
    readonly property string alarmNoticeText: !alarm.sounding ? ""
        : mobOn && mob.sounding ? "Crew overboard"
        // The limit it's past, not how far: the distance changes with every position, and the
        // app's own card has it. As the anchor tile says it: feet by 5.
        : anchorAlarmText !== "" ? (alarm.anchor.alarm === "no_position" ? anchorAlarmText
            : "Anchor dragging: beyond the " + anchorLimitText(alarm.anchor.radius_m) + " limit")
        : alarmShip ? alarmText(alarmShip)
        : aheadAlert && !!ahead.warning ? ahead.warning
        : timerAlarmText !== "" ? timerAlarmText
        : testAlarmText !== "" ? testAlarmText : "Alarm"
    // Which alarm it is: the notification changes only when this does, with the words as they
    // were then. The anchor's distance, new with each position, would otherwise put up a new
    // notification each time, gone before it could be tapped.
    readonly property string alarmNoticeKind: !alarm.sounding ? ""
        : mobOn && mob.sounding ? "mob"
        : anchorAlarmText !== "" ? "anchor:" + alarm.anchor.alarm
        : alarmShip ? "ship:" + alarmShip.mmsi
        : aheadAlert && !!ahead.warning ? "ahead"
        : timerAlarmText !== "" ? "timer"
        : testAlarmText !== "" ? "test" : "alarm"
    readonly property bool outOfSight: visibility === Window.Minimized || visibility === Window.Hidden || !active
    readonly property string alarmNoticeNow: outOfSight && !bench ? alarmNoticeKind : ""
    onAlarmNoticeNowChanged: {
        core.alarmNotify(alarmNoticeNow !== "" ? alarmNoticeText : "")
        if (alarmNoticeNow !== "") alert(0)
    }
    // The test alarm from Settings, Alarms (test_alarm.rs): last, as on Android.
    readonly property string testAlarmText: alarm.test ? "Test alarm: this is how an alarm sounds" : ""
    // Crew overboard, over any other alarm (MobBanner.qml).
    MobBanner {
        id: mobBanner
        app: window
        visible: !window.bench && (window.mobAlarmText !== "" || window.mobAwayText !== "")
        z: 4
        anchors { top: aheadCard.visible ? aheadCard.bottom : stage.top; horizontalCenter: pageLane.horizontalCenter
                  topMargin: aheadCard.visible ? 8 : window.alarmsTop }
        // While it sounds, its few words beside its own card: narrow enough to leave the chart's buttons clear.
        width: Math.min(sounding ? 350 : 560, pageLane.width - 24)
    }
    // A sounding alarm (AlarmCard.qml).
    AlarmCard {
        id: shipAlarmCard
        app: window
        visible: !window.bench && !!window.alarm.sounding
                 && (!!window.alarmShip || window.anchorAlarmText !== "" || window.timerAlarmText !== ""
                     || window.testAlarmText !== "")
                 // The test's on any page too: it's started from Settings, and is there to be seen
                 // (its look, in each palette) as well as heard.
                 && (window.page === "chart" || window.page === "dashboard" || window.testAlarmText !== "")
        z: 4
        readonly property Item over: mobBanner.visible ? mobBanner : aheadCard.visible ? aheadCard : null
        anchors { top: over ? over.bottom : stage.top; horizontalCenter: pageLane.horizontalCenter
                  topMargin: over ? 8 : window.alarmsTop }
        width: Math.min(560, pageLane.width - 24)
    }


    // ---- No position: why, in plain words (hard rule 6), in the speed's place at the top middle, or
    // under it (following a route, the strip stays). With a position, where it comes from is on the
    // boat's card (FR-GPS-010). No link to Connections. ----
    NoPosition {
        id: status
        core: window.core
        visible: !window.bench && window.chartRoomy
                 && !(window.core.hasPosition && !window.core.positionStale)
        z: 3
        most: chartArea.width - 176
        anchors { top: chartArea.top; horizontalCenter: chartArea.horizontalCenter; topMargin: 12 + window.speedShift }
    }

    // ---- Chart status (FR-CUR-003, FR-CUR-004). All well: nothing. Something to do
    // (no charts yet, updates, not checked lately, withdrawn charts): a banner across the top
    // with one action and "Later" (after the first time, getting charts is
    // rare, so the app reminds rather than giving it a place of its own). ----
    readonly property var chartsState: core.charts
    // "Later" hides the banner until the status changes.
    property string bannerDismissed: ""
    readonly property string bannerKey: (chartsState.action || "") + "|" + (chartsState.indicator_text || "")
    // Waits while the tap panel leaves it too little room on a small screen, where its words and
    // buttons would overlap; it's back as soon as the panel closes.
    // Nor over the way back to somebody overboard.
    readonly property bool bannerShown: !bench && !mobOn && chartRoomy && !!chartsState.action
                                        && !chartsState.job && bannerKey !== bannerDismissed
                                        && topLane.width >= (page === "chart" && !(topLane.leftCard && topLane.leftCard.side) ? 240 : 380)
    function bannerAction() {
        const a = chartsState.action
        if (a === "update") core.chartsUpdateAll()
        else if (a === "check") core.chartsRefresh()
        else page = "charts"  // "get" or "review": the chart manager
    }

    // What to do about the charts (ChartBanner.qml).
    ChartBanner {
        id: banner
        app: window
        visible: window.bannerShown
        anchors { top: chartArea.top; horizontalCenter: topLane.horizontalCenter; topMargin: window.messagesTop }
        width: Math.min(640, topLane.width - 24)
    }

    // ---- "Download charts?": where the map, or the boat, is somewhere
    // NOAA has more detailed charts than this device (not only where there are
    // none), the core offers them (charts.offer). "Not now" and "Yes" both tell the core, so
    // it doesn't ask again near there; "Yes" downloads them. ----
    // The map's position goes to the core once it has settled, not at every step of a pan.
    Timer {
        id: mapViewTimer
        interval: 1000
        running: true  // once at start too: a map that never moves is still somewhere
        onTriggered: {
            window.core.chartsMapView(map.coordinate[0], map.coordinate[1], map.zoomLevel)
            if (shownChart.chartTideWanted && !window.tide) shownChart.askChartTide()
        }
    }
    Connections {
        target: map
        function onCoordinateChanged() { mapViewTimer.restart() }
        function onZoomLevelChanged() { mapViewTimer.restart() }
    }
    readonly property var offer: chartsState.offer || null
    readonly property bool offerShown: !!offer && !bench && !mobOn && shownChart.startDone && chartRoomy && !bannerShown
    function answerOffer(yes) {
        const o = offer
        core.chartsOfferDismiss()
        if (yes && o) downloadChartsAround(o.lat, o.lon)
    }
    // Downloads at once, the progress in the chip at the top: the
    // charts around the spot, as the chart manager would offer them for this view (what's on
    // the screen, at most 100 × 100 nm), centred on the spot (the boat may be off screen).
    function downloadChartsAround(lat, lon) {
        const corners = [[0, 0], [map.width, 0], [0, map.height], [map.width, map.height]]
            .map(c => shownChart.screenToLatLon(c[0], c[1]))
        const lats = corners.map(c => c[0]), lons = corners.map(c => c[1])
        const cos = Math.cos(lat * Math.PI / 180)
        const ns = Math.min(100, (Math.max(...lats) - Math.min(...lats)) * 60)
        const ew = Math.min(100, (Math.max(...lons) - Math.min(...lons)) * 60 * cos)
        const halfLat = ns / 2 / 60, halfLon = ew / 2 / 60 / Math.max(0.01, cos)
        core.chartsSetArea(lon - halfLon, lat - halfLat, lon + halfLon, lat + halfLat)
        core.chartsGet()
    }
    // More detailed charts here (ChartOffer.qml).
    ChartOffer {
        id: offerCard
        app: window
        visible: window.offerShown
        z: 5
        anchors { top: chartArea.top; horizontalCenter: topLane.horizontalCenter; topMargin: window.messagesTop + window.jobShift }
        width: Math.min(560, topLane.width - 24)
    }

    // Charts downloading (ChartJobChip.qml).
    ChartJobChip {
        id: chartStatus
        text: charts.jobText(window.chartsState.job)
        // A warning takes its place meanwhile.
        visible: !window.bench && window.chartRoomy && !!window.chartsState.job
                 && !aheadCard.visible && !mobBanner.visible && !shipAlarmCard.visible
        // On the messages' row whatever its width, which changes with its words. Below the suggested
        // route's card, and the watched ships' where that runs across the chart.
        anchors { top: chartArea.top; horizontalCenter: topLane.horizontalCenter
                  topMargin: window.messagesTop + (suggestCard.visible ? suggestCard.height + 8 : 0)
                             + (watchList.visible && !watchList.side ? watchList.height + 8 : 0) }
        maxWidth: topLane.width - 24
        onClicked: charts.open()
    }
    // Dangers ahead on a less detailed chart than there is, or none (AheadCharts.qml), in the same
    // place: not while charts download, nor under a message that asks for them. A warning says it
    // on its own card.
    AheadCharts {
        id: aheadCharts
        charts: window.ahead.charts || null
        // `needed`, not `charts`: here that name is the chart manager's id, which wins.
        visible: window.aheadShown && window.chartRoomy && needed && !window.chartsState.job
                 && !window.bannerShown && !window.offerShown && !window.mobOn
                 && !aheadCard.visible && !mobBanner.visible && !shipAlarmCard.visible
        z: 3
        anchors { top: chartArea.top; horizontalCenter: topLane.horizontalCenter; topMargin: chartStatus.anchors.topMargin }
        maxWidth: topLane.width - 24
        onDownload: (lat, lon) => window.downloadChartsAround(lat, lon)
    }
    // The room these take from the messages below them.
    readonly property real jobShift: {
        const chip = chartStatus.visible ? chartStatus : aheadCharts.visible ? aheadCharts : null
        return chip ? chip.anchors.topMargin + chip.height + 8 - messagesTop : 0
    }
    // How far down the chart's north marker keeps clear of what's at the top middle. The other
    // messages pass over it, but this one may stay for hours.
    readonly property real northShift: aheadCharts.visible ? aheadCharts.anchors.topMargin + aheadCharts.height : routeBarShift

    // The chart manager, over the map. Opening it stops following the boat, so the area
    // stays put while it's edited.
    ChartManager {
        id: charts
        anchors.fill: stage
        map: chartView.map
        core: window.core
        focus: opened
        // The area box assumes north is up: turn the map back while it's open.
        onOpenedChanged: {
            if (!opened) return
            shownChart.following = false
            if (shownChart.mapBearing !== 0) {
                map.easeTo({ "bearing": 0 }, { "duration": 0 })
                shownChart.mapBearing = 0
            }
        }
    }




    // The wind forecast's age, always there with its barbs (ADR-0010 §4), and a time outside it.
    // When a newer forecast is likely out (known from the clock), it says so, and when there's
    // no internet to get it, that too; in amber then.
    readonly property bool windStale: !!core.weather.newer_likely && !windDownloading
    // How far the whole update has got, 0 to 1: the models before this one done, and this one's
    // steps (core.weather.downloading_part, downloading).
    readonly property real windProgress: {
        const w = core.weather
        const d = w.downloading
        if (!d) return 0
        const part = w.downloading_part || [1, 1]
        const within = d[1] > 0 ? d[0] / d[1] : 0
        return Math.max(0, Math.min(1, (part[0] - 1 + within) / Math.max(1, part[1])))
    }
    // What's going on with the forecast, for the wind's box.
    function windStatusText() {
        const w = core.weather
        const f = windForecast
        const offline = !!w.offline
        const made = w.shown_made_unix
        const d = w.downloading
        // Which model, and where it is in the update (HRRR then GFS): one bar shows the whole
        //.
        if (d) {
            const model = w.downloading_model || ""
            const part = w.downloading_part || [1, 1]
            const which = part[1] > 1 ? " (" + part[0] + " of " + part[1] + ")" : ""
            return d[1] > 0 ? "Downloading the wind forecast: " + (model || "NOAA") + which + "…"
                            : "Looking for a newer " + (model ? model + " " : "") + "forecast" + which + "…"
        }
        // Hidden, nothing is shown to say how old: the newest forecast kept.
        if (!windDrawn) {
            if (!f) return offline ? "No forecast yet. It downloads when there's internet." : "No forecast yet."
            return windBehind(f.made_unix) ? "Forecast from " + windMadeAt(f.made_unix) + " (" + (f.source || "NOAA") + "). A newer one is out."
                                           : "Latest forecast (" + (f.source || "NOAA") + ", " + windMadeAt(f.made_unix) + "). Next one due "
                                             + windNextDue(f.made_unix) + "."
        }
        if (made === undefined || made === null) {
            if (f) {
                void clockNow
                const shown = Date.now() / 1000 + timeOffset
                if (shown > f.last_unix + 5400) return "The forecast ends " + dayAndTime(f.last_unix) + "."
            }
            if (w.busy) return "No forecast here. NOAA asked the app to wait; it tries again in an hour."
            return offline ? "No forecast here. It downloads when there's internet." : "No forecast here yet."
        }
        const shownModels = (w.shown_models || []).join(" + ") || "NOAA"
        if (!w.newer_likely)
            return "Latest forecast (" + shownModels + ", " + windMadeAt(made) + "). Next one due " + windNextDue(made) + "."
        const behind = "Forecast from " + windMadeAt(made) + " (" + shownModels + "). A newer one is out"
        if (offline) return behind + ", but there's no internet to get it."
        if (w.busy) return behind + "; NOAA asked the app to wait an hour."
        return behind + "."
    }

    // The timeline itself, below the stage (which gives up this much).
    TimeBar {
        id: timeBar
        app: window
        core: window.core
        z: 4
        visible: window.timeBarHeight > 0
        x: stage.x
        y: stage.y + stage.height
        width: stage.width
        height: window.timeBarHeight
    }

    // ---- Layers: what else to draw on the chart, on the right edge below
    // where the speed shows. Tides for now; currents and weather come here too. ----
    property bool layersOpen: false
    // A layer switched on the shown chart: on a dashboard's, that chart's own (each chart has
    // its layers independently; docs/10 §10.12); else the Chart page's.
    // A chart tile's wind and layers change only while it's shown (DashboardPage.chartsNow); how
    // the wind is drawn is every chart's.
    function setLayer(key, value) {
        if (page === "dashboard" && dashChart && key !== "wind_style") {
            if (key !== "wind_drawn") dashboardPage.setChartLayer(key, value)
        } else {
            core.setSetting("map." + key, value)
        }
    }
    // What else to draw on the chart (LayersCard.qml).
    LayersCard {
        id: layersCard
        app: window
        visible: window.layersOpen && layersButton.visible
        // Over the wind's key, which it can reach on a dashboard's narrow chart.
        z: window.page === "dashboard" ? 6 : 3
        // Beside the layers button, which is the chart's (ChartView): its place there, plus the chart's.
        x: Math.max(stage.x + 12, chartArea.x + (timeButton.visible ? timeButton.x : layersButton.x) - width - 10)
        // Below what's on the top row (the speed, or why there's no position; the route bar beside
        // it), where it would reach that.
        readonly property real topRowEnd: Math.max(window.speedShift > 0 ? chartArea.x + window.speedChip.x + window.speedChip.width : 0,
                                                   status.visible ? status.x + status.width : 0,
                                                   routeBar.visible && routeBar.beside ? routeBar.x + routeBar.width : 0)
        readonly property bool reaches: x < topRowEnd + 8
        // Settled as it opens; if it's reached while open it moves down, and stays there.
        property bool below: false
        onReachesChanged: if (reaches) below = true
        onVisibleChanged: below = visible && reaches
        y: chartArea.y + layersButton.y + (below ? Math.max(window.stripShift, routeBar.beside ? window.routeBarShift : 0) : 0)
        width: Math.min(300, stage.width - 100)
        // Scrolls on a small screen rather than running off its bottom.
        height: Math.min(fullHeight, stage.y + stage.height - y - 12)
    }

    // ---- The wind's key and style, bottom left while the wind is on: what
    // the colors mean, in the speed unit, and a tap for how the wind is drawn. It stays while the
    // tap panel is open, and moves above what would cover it. ----
    property bool windStyleOpen: false
    readonly property var windScaleColors: chartStyles.windScale(Theme.chart)
    // The wind where the boat will be, every half hour, for the timeline's band
    // (FR-UI-013): along the route, else at the boat, else at the map's middle. Asked
    // while the timeline is open and the wind layer on, again as the forecast, the route or
    // (with neither route nor boat) the view changes, and every minute.
    property var windAlongData: []
    // The chart in use: the Chart page's or a dashboard's chart tile, its timeline open and its
    // wind on.
    readonly property bool windAlongWanted: !!shownChart && shownChart.windLayerOn && timeBarOpen
                                            && (page === "chart" || page === "dashboard") && !bench
    function askWindAlong() {
        if (!windAlongWanted) {
            windAlongData = []
            return
        }
        const mid = shownChart.screenToLatLon(map.width / 2, map.height / 2)
        core.windAlongAsk(mid[0], mid[1])
    }
    Timer { id: windAlongSettle; interval: 500; onTriggered: window.askWindAlong() }
    Timer { running: window.windAlongWanted; interval: 60000; repeat: true; onTriggered: window.askWindAlong() }
    onWindAlongWantedChanged: windAlongSettle.restart()
    Connections {
        target: window.core
        function onWindAlongChanged() { window.windAlongData = window.windAlongWanted ? window.core.windAlong() : [] }
        function onRoutePlanChanged() { if (window.windAlongWanted) windAlongSettle.restart() }
        function onWeatherChanged() { if (window.windAlongWanted) windAlongSettle.restart() }
    }
    Connections {
        target: map
        function onCoordinateChanged() { if (window.windAlongWanted && window.wps.length === 0) windAlongSettle.restart() }
    }
    // The band's color for a speed, as the shading has it: as barbs round (calm under 3 kn, then
    // the nearest band; ChartStyles::windColors), for the swatch on the wind card.
    function windBandColor(kn) {
        const x = kn / windBandKn
        const band = Math.min(windScaleColors.length - 1, x < 0.6 ? 0 : Math.max(1, Math.round(x)))
        return windScaleColors[band] || "transparent"
    }
    // The wind's button (as Android): where its key opens, while the wind is
    // off; on charts with the layers button.
    MapButton {
        id: windButton
        accessibleName: "Wind"
        visible: !window.shownChart.windLayerOn && window.chartRoomy && window.shownChart.windButtonShown
        // Under the tap card: over it, it would hide the card's words.
        z: 3
        x: chartArea.x + 12
        y: windKey.bottomEdge - height
        onTapped: {
            window.setLayer("wind", true)
            if (!window.shownChart.windDrawn) window.setLayer("wind_drawn", true)
        }
        // Android's wind icon (Icons.kt), drawn at this size (30 for its 24), smoothed.
        Shape {
            anchors.centerIn: parent
            width: 30; height: 30
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeColor: windButton.ink
                strokeWidth: 2.5
                fillColor: "transparent"
                capStyle: ShapePath.RoundCap
                joinStyle: ShapePath.RoundJoin
                PathSvg { path: "M3.75 11.25h13.75a3.75 3.75 0 1 0-3.75-3.75 M3.75 17.5h18.75a3.75 3.75 0 1 1-3.75 3.75" }
            }
        }
    }
    WindKey {
        id: windKey
        core: window.core
        app: window
        visible: window.shownChart.windLayerOn && window.chartRoomy && !window.bench
        z: 3
        x: chartArea.x + 12
        // Above the tide chip when they'd touch. The tap card goes over it
        // (in landscape the card stops above the box, explainPanel.keyRoom).
        readonly property real bottomEdge: {
            let bottom = Math.min(chartArea.y + chartArea.height, timeBar.y) - 12
            // (The tide chip is the chart's: its place there, plus the chart's.)
            if (tideChipBox.visible && chartArea.x + tideChipBox.x < x + width + 8) bottom = Math.min(bottom, chartArea.y + tideChipBox.y - 8)
            return bottom
        }
        y: bottomEdge - height
        roomAbove: bottomEdge - chartArea.y
        maxWidth: chartArea.width - 24
    }



    // The watched ships (WatchList.qml).
    WatchList {
        id: watchList
        app: window
        readonly property bool side: chartArea.width >= chartArea.height
        visible: window.watchedViews.length > 0 && window.chartShown && !window.bench && !(mobCard.visible && mobCard.side)
        x: chartArea.x + 12
        y: chartArea.y + 12 + window.mobButtonRoom
        width: side ? Math.min(400, chartArea.width * 0.45) : chartArea.width - 24
    }

    // What's at the tapped spot (TapCard.qml).
    TapCard {
        id: explainPanel
        app: window
        // Over the wind's button.
        z: 4
        visible: window.explainShown && window.chartShown && !window.bench
        // Beside the spot on a wide chart; along the bottom on a tall or narrow one (a chart tile).
        side: chartArea.width >= chartArea.height && (window.page === "chart" || chartArea.width * 0.45 >= minWidth)
        // Below the crew overboard button and the watched ships, in landscape.
        readonly property real below: side ? window.mobButtonRoom + (watchList.visible ? watchList.height + 8 : 0) : 0
        x: Math.max(stage.x + 12, Math.min(chartArea.x + 12, stage.x + stage.width - width - 12))
        y: side ? chartArea.y + 12 + below : Math.max(stage.y + 12, chartArea.y + chartArea.height - height - 12)
        width: side ? Math.min(400, chartArea.width * 0.45) : Math.min(stage.width - 24, Math.max(minWidth, chartArea.width - 24))
        // Up to the chart (landscape) or half of it (portrait, at least room for a few lines on a
        // small chart tile). In landscape, ending above the wind's key, so it doesn't hide it.
        readonly property real keyRoom: side && windKey.visible ? chartArea.y + chartArea.height - windKey.y + 8 - 12 : 0
        height: Math.min(side ? chartArea.height - 24 - below - keyRoom : Math.max(chartArea.height * 0.5, Math.min(240, stage.height - 24)),
                         fullHeight)
    }

    // Somebody overboard: the way back (MobCard.qml), in the tap card's place, below its button.
    // A spot tapped meanwhile shows its card instead, until it's closed or the button is pressed.
    MobCard {
        id: mobCard
        app: window
        mob: window.mob
        z: 4
        visible: window.mobOn && window.page === "chart" && !window.explainShown && !window.bench
        readonly property bool side: chartArea.width >= chartArea.height
        room: chartArea.height - 24 - window.mobButtonRoom
        x: chartArea.x + 12
        y: side ? chartArea.y + 12 + window.mobButtonRoom : chartArea.y + chartArea.height - height - 12
        width: side ? Math.min(415, chartArea.width * 0.45) : chartArea.width - 24
    }
    // What the card and the buttons leave free of the chart, for the boat and the mark.
    Binding {
        target: chartView
        property: "mobRoom"
        when: mobCard.visible
        value: mobCard.side ? Qt.rect(mobCard.x - chartArea.x + mobCard.width, 0,
                                      chartArea.width - (mobCard.x - chartArea.x) - mobCard.width - 68, chartArea.height)
                            : Qt.rect(0, 68, chartArea.width - 68, mobCard.y - chartArea.y - 68)
    }

    // Canceled, for a while: undo it (mob.rs says how long). On every page, as it may be a real one.
    Rectangle {
        id: mobUndo
        visible: !!window.alarm.mob_canceled && !window.bench
        z: 10
        anchors { bottom: stage.bottom; bottomMargin: window.recording && window.page === "chart" ? 88 : 20
                  horizontalCenter: stage.horizontalCenter }
        width: mobUndoRow.implicitWidth + 32
        height: 60
        radius: 30
        color: Theme.keep("#1e2a33")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
        Row {
            id: mobUndoRow
            anchors.centerIn: parent
            spacing: 14
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: "Crew overboard canceled"
                font.pixelSize: 18
                color: Theme.keep("#ffffff")
            }
            AppButton {
                height: 44
                radius: 22
                frame: 0
                fill: Theme.keep("#ffffff")
                textColor: Theme.keep("#1b1f24")
                font.pixelSize: 18
                font.bold: true
                text: "Undo"
                onClicked: window.core.mobUndo()
            }
        }
    }


    // ---- Speed: top right whenever the boat moves. Speed over ground; if
    // the boat sends none, the core works it out from the last positions (vessel crate). ----
    readonly property real shownSpeed: core.hasSog ? core.sogKnots : NaN
    // The strip: sitting still (the core says when) and not following a
    // route, none, so the chart is free for planning.
    // While following, always (with "—" for what isn't known yet, as with no position): the strip
    // and its card are where Stop is.
    readonly property bool speedShown: chartShown && !bench && stripCells.length > 0
                                       && (stripChoosing || routeFollowing
                                           || (core.hasPosition && !core.positionStale && core.moving))

    // ---- What the strip shows (Strip.js): chosen, up to 5, in order, kept on this device
    // ("chart.strip"). A tap on it: every figure, in a card under it. ----
    readonly property var stripChoices: Strip.CHOICES
    readonly property int stripMost: Strip.most(chartArea.width >= 600)
    readonly property var stripIds: Strip.ids(core.settings["chart.strip"] || "", chartArea.width >= 600)
    // A value from the boat that's fresh, the first of `paths` there is.
    function freshValue(paths) {
        for (const p of paths) {
            const v = (core.boatValues || []).find(x => x.path === p && !x.stale)
            if (v && typeof v.value === "number") return v
        }
        return null
    }
    // The boat's own figures, as the strip and its card show them ({text, unit}, or null).
    readonly property var stripFigures: {
        const fresh = core.hasPosition && !core.positionStale
        const depth = freshValue(["environment.depth.belowTransducer", "environment.depth.belowKeel",
                                  "environment.depth.belowSurface"])
        const wind = freshValue(["environment.wind.speedApparent"])
        const way = core.orientationSource === "heading" ? "Heading"
                  : core.orientationSource === "cog" || core.orientationSource === "last_cog" ? "Course" : ""
        return {
            "speed": fresh && isFinite(shownSpeed) ? shownValue("speed", "", shownSpeed * 1852 / 3600) : null,
            "course": fresh && way ? { "name": way, "text": bearingText(core.orientationDeg).replace(/ T$/, ""), "unit": "" } : null,
            "depth": depth ? shownValue("depth", depth.path, depth.value) : null,
            "wind": wind ? shownValue("speed", wind.path, wind.value) : null
        }
    }
    // One figure as the strip shows it (Strip.cell), with this window's unit texts.
    function stripCell(id) { return Strip.cell(id, stripFigures, route, routeFollowing, window) }
    // The strip's cells, in order (the route's only while following). None that apply (the
    // route's, not following): the speed, so the pill is never empty.
    readonly property var stripCells: {
        const out = stripIds.map(id => stripCell(id)).filter(c => !!c)
        return out.length ? out : [stripCell("speed")]
    }
    // Choosing: the strip's places, each its figure as the strip shows it ("—" for the route's
    // while not following), or {empty} for one with nothing.
    readonly property var stripPlaces: {
        const out = []
        for (let i = 0; i < stripMost; i++) {
            const id = stripIds[i]
            out.push(id ? (stripCell(id) || { "id": id, "text": "—", "unit": "" }) : { "empty": true })
        }
        return out
    }
    property int stripPlace: 0
    function stripPick(id) { core.setSetting("chart.strip", Strip.put(stripIds, stripPlace, id, stripMost).join(",")) }
    property bool stripCardOpen: false
    property bool stripChoosing: false
    onSpeedShownChanged: if (!speedShown) stripCardOpen = false


    // The card under the strip: every figure, in panels (mock-up "1 · Panels"):
    // each group a gray panel with lines between its figures, its name a small label above. A tap
    // beside it closes it.
    MouseArea {
        visible: window.stripCardOpen && window.speedShown
        z: 19
        anchors.fill: stage
        onClicked: window.stripCardOpen = false
        onWheel: wheel => { window.stripCardOpen = false; wheel.accepted = false }
    }
    // Under the strip of the chart it's on, in the middle (the card, and the list while choosing).
    readonly property point stripFoot: (stripCardOpen || stripChoosing) && speedChip && speedChip.visible
        ? speedChip.mapToItem(stage, speedChip.width / 2, speedChip.height) : Qt.point(0, 0)
    // Choose what the strip shows: a pencil at the strip's right end while its card is open.
    // Over the room the strip keeps for it, since the tap-beside area above covers the strip.
    Rectangle {
        visible: window.stripCardOpen && window.speedShown && !!window.speedChip && window.speedChip.visible
        z: 21
        readonly property point at: visible
            ? window.speedChip.mapToItem(stage, window.speedChip.width - 10 - width, (window.speedChip.height - height) / 2) : Qt.point(0, 0)
        x: stage.x + at.x
        y: stage.y + at.y
        width: 40; height: 40; radius: 20
        color: Theme.c("#e6edfd")
        Canvas {
            anchors.centerIn: parent
            width: 22; height: 22
            onPaint: {
                const c = getContext("2d")
                c.reset()
                c.strokeStyle = Theme.c("#1a43b8")
                c.lineWidth = 2
                c.lineJoin = "round"
                c.beginPath()
                c.moveTo(4, 18); c.lineTo(5, 13); c.lineTo(15, 3); c.lineTo(19, 7); c.lineTo(9, 17); c.closePath()
                c.moveTo(13, 5); c.lineTo(17, 9)
                c.stroke()
            }
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: { window.stripCardOpen = false; window.stripPlace = 0; window.stripChoosing = true }
        }
    }
    // The strip's card: every figure (StripCard.qml).
    StripCard {
        id: stripCard
        app: window
        visible: window.stripCardOpen && window.speedShown
        z: 20
        x: stage.x + Math.max(8, Math.min(stage.width - width - 8, window.stripFoot.x - width / 2))
        y: stage.y + window.stripFoot.y + 8
        width: Math.min(420, stage.width - 16)
        height: Math.min(stage.height - window.stripFoot.y - 16, fullHeight)
    }

    // Choosing what the strip shows (StripChooser.qml).
    StripChooser {
        id: stripChooser
        app: window
        visible: window.stripChoosing && window.speedShown
        z: 20
        x: stage.x + Math.max(8, Math.min(stage.width - width - 8, window.stripFoot.x - width / 2))
        y: stage.y + window.stripFoot.y + 8
        width: Math.min(420, stage.width - 16)
        height: Math.min(stage.height - window.stripFoot.y - 16, fullHeight)
    }
    onChartShownChanged: if (!chartShown) stripChoosing = false

    // ---- Dropping a marker (one step): what it marks (a grid of
    // icons) and its name, which is what it marks until something else is typed; Drop marker puts
    // it there, Cancel (or a tap beside the panel) drops nothing. The spot is where the chart was
    // tapped, or where the boat was when its card's Drop marker was pressed. ----
    // [lat, lon] while the dialog is open (MarkerDrop.qml), else null.
    property var markerSpot: null
    function openMarkerPick(spot) { markerDrop.open(spot) }
    // Dropping a marker (MarkerDrop.qml).
    MarkerDrop {
        id: markerDrop
        app: window
        visible: !!window.markerSpot && window.chartShown
        z: 20
        anchors.fill: stage
    }

    // ---- Estimates: the boat's usual speed and fuel burn, for the route's time
    // and fuel before following. The same two values are in Settings → Boat. ----
    property bool estimatesOpen: false
    // Saved from the dialog since it opened: it says so until it closes.
    property bool routeJustSaved: false
    onEstimatesOpenChanged: {
        routeSettings.reset(); routeName.shown = false; routeJustSaved = false
    }
    RouteSettings {
        id: routeSettings
        app: window
        visible: window.estimatesOpen && window.chartShown
        z: 20
        anchors.fill: stage
    }

    // The saved route the route on the chart came from or was saved to, if any.
    readonly property var linkedRoute: core.savedRoutes.find(r => r.id === core.settings["nav.route_saved"]) || null

    // ---- A suggested route (FR-NAV-015). First the values it
    // will use, each with where it comes from and −/+ to change it for this route, and what the
    // charts measure depths and clearances from (plain words, the datum in brackets);
    // Plan route works it out (in the core) and puts it on the chart as the route. Then a card
    // under the route bar: check it against the chart, the values used, its narrow legs, and
    // Change values. ----
    readonly property var suggest: core.suggestedRoute
    readonly property string suggestStage: suggest.stage || ""
    function suggestDatums(list) { return (list || []).join(" or ") }
    readonly property bool suggestDialogOpen: chartShown && ["ask", "working", "failed"].indexOf(suggestStage) >= 0
    SuggestDialog {
        id: suggestDialog
        app: window
        visible: window.suggestDialogOpen
        z: 20
        anchors.fill: stage
    }

    // The suggested route on the chart: check it, what it kept to, how many hazards (Review
    // lists them; a tap shows what's there), Change limits, and Accept.
    SuggestCard {
        id: suggestCard
        app: window
        visible: window.suggestStage === "done" && routeBar.visible && !window.routeFollowing
        z: 3
        anchors { top: routeBar.bottom; topMargin: 8; horizontalCenter: routeBar.horizontalCenter }
        width: Math.min(routeBar.room, 620)
    }

    // ---- A name for the route, before saving it: the first Save and Save as.
    // The core offers one from the places at its ends and the date, to keep or change. ----
    function askRouteName() { routeName.ask() }
    // A name for the route, before saving it (RouteName.qml).
    RouteName {
        id: routeName
        app: window
        visible: shown && window.estimatesOpen && window.chartShown
        z: 21
        anchors.fill: stage
    }

    // ---- From Storage (ADR-0009): a saved route opened on the chart and shown whole; a marker
    // shown with its card. ----
    function openSavedRoute(id) {
        const r = core.savedRoutes.find(x => x.id === id)
        core.routeOpen(id)
        selectedWp = -1
        page = "chart"
        if (r && r.bounds) showBounds(r.bounds)
    }
    // Centre the chart on [south, west, north, east], zoomed out to show it all.
    function showBounds(b) {
        const [s, w, n, e] = b
        const lat = (s + n) / 2
        const acrossNm = Math.max(n - s, (e - w) * Math.cos(lat * Math.PI / 180)) * 60 * 1.3 + 0.3
        shownChart.following = false
        map.coordinate = [lat, (w + e) / 2]
        map.zoomLevel = Math.max(3, Math.min(16, shownChart.viewAcross(acrossNm, lat)))
    }
    // The route on the chart, shown whole (Storage's "On the chart" badge).
    function showRouteOnChart() {
        page = "chart"
        if (linkedRoute && linkedRoute.bounds) showBounds(linkedRoute.bounds)
    }
    function showTrack(id) {
        const t = core.tracks.find(x => x.id === id)
        core.trackShow(id, true)
        page = "chart"
        if (t && t.bounds) showBounds(t.bounds)
    }
    function showMarker(index) {
        const m = core.markers[index]
        if (!m) return
        if (m.shown === false) core.markerShow(index, m.at_unix, true)
        page = "chart"
        explainSpot(m.lat, m.lon)
        tappedShips = []
        boatTapped = false
        tappedMarker = index
        shownChart.bringIntoView(m.lat, m.lon)
    }

    // ---- First run (FR-UI-008): the notice, once per person, before anything else; on a new
    // install, setting up the position, the boat's connection and the charts (FirstRun.qml). ----
    FirstRun {
        core: window.core
        hidden: window.bench || window.scripted
        onOpenCharts: charts.open()
    }

    // ---- After the first-run notice, once, when on Wi-Fi (ADR-0008 §3): is this the boat's Wi-Fi?
    BoatWifiAsk {
        core: window.core
        hidden: window.bench || window.scripted
        z: 50
        anchors.fill: parent
    }

    // ---- Recording a track (FR-NAV-005): the chip while it goes, then the name it was saved under.
    TrackChip {
        visible: window.recording && window.chartShown && !window.bench
        z: 9
        anchors { horizontalCenter: chartArea.horizontalCenter; bottom: chartArea.bottom; bottomMargin: window.timeBarHeight + 16 }
        core: window.core
        app: window
    }
    TrackSaved {
        id: trackSaved
        allowed: window.chartShown
        z: 21
        anchors.fill: stage
        core: window.core
        app: window
        onNotice: (text) => noticeChip.show(text)
    }

    // ---- A download on a limited connection (FR-ACQ-006): this time, always, or not now.
    MeteredAsk {
        z: 40
        anchors.fill: parent
        core: window.core
        app: window
    }

    // ---- Notices (FR-GPS-009): shown briefly at the top, then gone.
    NoticeChip {
        id: noticeChip
        core: window.core
        visible: text !== "" && !window.bench
        z: 10
        anchors { top: stage.top; horizontalCenter: pageLane.horizontalCenter
                  topMargin: window.cardsOnPage ? 12 : window.messagesTop + window.jobShift + (window.bannerShown ? banner.height + 12 : 0) }
        maxWidth: pageLane.width - 24
    }

    // ---- The other pages, over the chart ----
    DashboardPage {
        id: dashboardPage
        // Under the cards and panels drawn over its chart tile (declared above it).
        z: -1
        visible: window.page === "dashboard"
        anchors.fill: stage
        window: window
    }
    StoragePage {
        id: storagePage
        visible: window.page === "storage"
        anchors.fill: stage
        core: window.core
        app: window
    }
    SettingsPage {
        id: settingsPage
        visible: window.page === "settings"
        anchors.fill: stage
        core: window.core
        app: window
        onOpenCharts: window.page = "charts"
    }
    // ---- Benchmark (Bench.qml) ----
    Bench {
        app: window
        visible: window.bench
        anchors.fill: stage
    }

    Text {
        // Not on a chart tile too small for the tap panel, but for the
        // OpenStreetMap credit, which its licence needs wherever the map shows.
        visible: (window.chartShown || window.page === "charts"
                  || (window.page === "dashboard" && !!window.dashChart && window.dayStyleUrl === window.osmStyleUrl))
                 && !(window.page === "dashboard" && window.dashControlsUp)
        anchors { right: chartArea.right; bottom: chartArea.bottom; margins: 4 }
        // With the zoom level first, if wanted (Settings → Display → Advanced).
        text: (window.core.settings["display.show_zoom"] === true && window.chartShown ? "Zoom " + window.zoomShown(map.zoomLevel) + " · " : "")
            + (window.chartMode ? "NOAA ENC data. Test only: not for navigation"
            : window.dayStyleUrl === window.osmStyleUrl ? "© OpenStreetMap contributors"
            : "World map: Natural Earth. Not for navigation")
        font.pixelSize: 11
        color: Theme.c("#555555")
    }

    // --touch-targets: crosshairs to tap, for calibrating a touch screen.
    Loader {
        active: window.touchTargets
        z: 950
        anchors.fill: parent
        sourceComponent: TouchTargets {}
    }

    // Over everything but the dimming below: along the bottom of the screen, as wide as it is.
    OnScreenKeyboard {
        id: keyboard
        visible: window.keyboardShown
        z: 900
        target: window.typingInto
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        // Each new field starts on letters, without Shift.
        onTargetChanged: { mode = "letters"; shift = 0 }
        onHideAsked: {
            window.keyboardWanted = false
            window.keyboardDismissed = window.typingInto
        }
    }
    // The keyboard button: on a touch screen, and always on the Pi, the F10R and Linux, where
    // a screen may not be found to be touch.
    KeyboardButton {
        field: window.typingInto
        visible: (window.touchScreen || window.keyboardAlways || Qt.platform.os === "linux")
                 && field !== null && !window.keyboardShown
        z: 899
        onAsked: { window.keyboardWanted = true; window.keyboardDismissed = null }
    }

    // Brightness (FR-CHT-005, docs/09: "brightness down to nearly off"). The core dims the
    // screen itself where it can (a panel's backlight, or a monitor over HDMI); otherwise,
    // e.g. on Windows, the picture is dimmed here: over everything, taps passing through.
    Rectangle {
        anchors.fill: parent
        z: 1000
        color: "black" // bare color: dims the picture, the same at night
        opacity: window.core.display.hardware ? 0 : 1 - window.brightness
        visible: opacity > 0.01
    }
}
