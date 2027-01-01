// The chart: the MapLibre map and every style object drawn on it (own-ship, AIS, routes,
// tracks, markers, tides, currents, wind, the chart's restyling): the Chart page's, and one in
// each dashboard chart tile (docs/10 §10.12), each with its own view and layer choices.
// What it shows is otherwise the window's state (`window`: the boat, the settings, the route).
// Main.qml uses only what's under "What Main.qml uses" below: the map, the buttons and chips it
// places its cards by, and what to do when the time or the tapped spot changes.
import QtQuick
import QtQuick.Shapes
import QtQuick.Window
import MapLibre 4.0
import "Mercator.js" as M
import "CurrentArrows.js" as CurrentArrows

Item {
    id: chart

    // The app's window: its state (the boat, the settings, the layers switched on).
    required property var window
    // The core (CoreBridge): the boat, the settings, the answers for this chart's view.
    required property CoreBridge core
    // The chart's styles in day, dusk and night colors (ChartStyles).
    required property ChartStyles chartStyles

    // Which chart this is, for what it asks the core about its own view (docs/10 §10.12): "home"
    // for the Home chart; a dashboard's chart tile has its own.
    property string viewName: "home"
    // The Chart page's chart; a chart tile is one of a dashboard's.
    readonly property bool isHome: viewName === "home"
    // The chart on the screen to use (Main.qml's shownChart): the Chart page's, or the
    // dashboard's chart tile while it isn't being edited. A chart tile works as the Chart page's
    // does: tap-to-explain, route editing, the Layers button, the speed and
    // tide chips. Not the timeline, which is the Chart page's alone for now.
    readonly property bool active: window.shownChart === chart && window.chartShown
    // Tap-to-explain needs room for its panel: a chart tile it fits inside, at its narrowest
    // (320 px, a phone's width) and a few lines tall (5 cm let it spread past
    // a 210 px tile). Smaller, it's the map alone (pan, zoom), without the zoom level and notice.
    readonly property bool wideEnough: isHome || (width >= 340 && height >= 240)
    // A --view start position is the Home chart's.
    readonly property bool startView: isHome && window.hasStartView

    // ---- What this chart shows (docs/10 §10.12) ----
    // Whether it's on the screen: the Home chart while Home is the page (a dashboard's chart
    // tile, while its dashboard is). Not shown, it asks the core for nothing and takes no taps.
    property bool shown: window.page === "chart"
    // The Home chart is also the map of the chart manager's page, where it's panned and zoomed to
    // pick an area.
    readonly property bool onChartsPage: viewName === "home" && window.page === "charts"
    // Its own layer choices (a dashboard's chart tile: any of {ais, tides, currents, wind,
    // wind_style, wind_drawn}); empty, the Home chart's settings (Layers).
    property var layers: ({})
    // A chart tile's choices: the planned route drawn (and edited), and the
    // route bar over it. The Chart page shows both.
    property bool showRoute: true
    property bool showRouteBar: true
    // ...and the boat's speed in the top right corner.
    property bool showSpeed: true
    // ...and the Layers button, for a chart tile with its own layers.
    property bool showLayersButton: true
    // The timeline: a chart tile's button for it, its own; open along the
    // bottom of this chart (the Chart page's below the page, Main.qml; a tile's below its map,
    // DashboardPage). Every timeline shows the one Clock, so they stay together.
    property bool showTimelineButton: true
    // A chart tile's zoom buttons, and its follow buttons. Without the follow
    // buttons it's north up, and only the button back to the boat shows, once panned away.
    property bool showZoomButtons: true
    property bool showFollowButtons: true
    // A chart tile's card for a tapped spot (Android's info_card): off, a tap
    // on its map does nothing.
    property bool showInfoCard: true
    // A chart tile's wind button (`wind_button`): without it, the wind it opens with stays.
    property bool showWindButton: true
    // The wind's button and the ‹ on its key, Main.qml's: the Chart page's beside its Layers.
    readonly property bool windButtonShown: active && !window.bench && (isHome ? showLayersButton : showWindButton)
    // A chart tile's crew overboard button (`mob_button`); the Chart page's is always there (FR-NAV-010).
    property bool showMobButton: true
    // On a tile too small for a chart's other buttons too: only a thumbnail goes without.
    readonly property bool mobButtonShown: overlaysShown && !window.bench && (isHome || (showMobButton && width >= 150 && height >= 150))
    property bool timelineOpen: false
    // A chart tile's timeline needs room for itself and, above it, the chart's overlays (240 px):
    // measured on the whole tile (`roomHeight`, set by it), not on the map, which the open timeline
    // shrinks (else it would close itself and open again).
    readonly property real timelineHeight: 84
    property real roomHeight: height
    readonly property bool timelineRoom: width >= 340 && roomHeight >= 240 + timelineHeight
    readonly property bool timelineAvailable: isHome || (showTimelineButton && timelineRoom && !backdrop)
    // The chart as a picture behind something else (the anchor tile's circle):
    // put where it's told (showAt), it doesn't follow the boat, save its view, take a finger or
    // draw anything over the map (the boat, buttons, the route).
    property bool backdrop: false
    readonly property bool overlaysShown: shown && !backdrop
    // Look at `lat`, `lon` at `metresPerPx` (the picture's scale), north up.
    function showAt(lat, lon, metresPerPx) {
        if (isNaN(lat) || isNaN(lon) || !(metresPerPx > 0)) return
        map.coordinate = [lat, lon]
        map.zoomLevel = Math.max(minZoom, Math.min(20, Math.log2(40075016.686 * Math.cos(lat * Math.PI / 180) / (512 * metresPerPx))))
    }
    readonly property bool shipsLayerOn: layers.ais ?? window.shipsLayerOn
    readonly property bool tidesLayerOn: layers.tides ?? window.tidesLayerOn
    readonly property bool currentsLayerOn: layers.currents ?? window.currentsLayerOn
    // This chart's own tides on while the Chart page's are off: the stations are still wanted.
    onTidesLayerOnChanged: if (tidesLayerOn && window.tideStationsJson === "") window.tideStationsJson = chart.core.tideStations()
    // Shown: on, and drawn (two settings from when the wind was a layer
    // with a switch on its key; one button now). Showing it sets both.
    readonly property bool windLayerOn: (layers.wind ?? window.windLayerOn) && (layers.wind_drawn ?? window.windDrawn)
    readonly property string windStyle: layers.wind_style ?? window.windStyle
    readonly property bool windDrawn: layers.wind_drawn ?? window.windDrawn
    // The barbs' images are made the first time this chart shows wind.
    onWindLayerOnChanged: if (windLayerOn) windImagesWanted = true
    // A chart tile gone (its dashboard closed or changed): the core forgets its answers.
    // A chart tile goes when another dashboard is shown: it keeps where it was looking, its
    // zoom too, for when it's back (else it comes back at the starting zoom, as the
    // view is saved only every 2 minutes).
    Component.onDestruction: {
        if (isHome) return
        if (startDone && !window.bench && !startView && !backdrop && chart.core.settingsReady) saveView(true)
        chart.core.viewClose(viewName)
    }

    // ---- What Main.qml uses: the map, and the buttons and chips it places its cards by ----
    readonly property alias map: map
    readonly property alias layersButton: layersButton
    readonly property alias timeButton: timeButton
    readonly property alias speedChip: speedChip
    readonly property alias tideChipBox: tideChipBox
    // The timeline moved (Main.qml's setTimeOffset): the chart's tide, current arrows and wind
    // barbs glide to the new time, a few times a second while it's dragged.
    function timeMoved() {
        if (!chartTideSlide.running) chartTideSlide.start()
        if (currentArrowsWanted && !currentSlide.running) currentSlide.start()
        if (windBarbsWanted && !windSlide.running) windSlide.start()
    }
    // The map moved: the current arrows and wind barbs for the new view, once it settles; the
    // tide too once the view has changed enough to change which depths it holds (tideViewMoved).
    Connections {
        target: map
        function onCoordinateChanged() { chart.mapMoved() }
        function onZoomLevelChanged() { chart.mapMoved() }
        function onWidthChanged() { chart.mapMoved() }
        function onHeightChanged() { chart.mapMoved() }
    }
    onMapBearingChanged: mapMoved()
    function mapMoved() {
        if (chartTideWanted && tideViewMoved()) chartTideSettle.restart()
        if (currentArrowsWanted) currentSettle.restart()
        if (windBarbsWanted) windSettle.restart()
        if (enlargedWanted && !enlargedSoon.running) enlargedSoon.start()
    }

    // ---- The boat, ships, currents and plain land and water: colors and the map layers'
    // expressions, shared by the layers below ----
    // A position to follow: the buttons for following and orientation show only then.
    readonly property bool gpsOk: chart.core.hasPosition && !chart.core.positionStale
    // Following, own-ship is drawn on the screen (shipOverlay), not by MapLibre: see there.
    // Always, not only while following (the boat and its course line over the
    // route, which is drawn over the map too); where the map has it when not following.
    readonly property bool shipOnScreen: chart.core.hasPosition && !chart.window.bench
    // The same arrow as a button icon, in the buttons' ink (see MapButton): dark, or white on a
    // selected button. No outline: the button is its background.
    readonly property string arrowInk: chart.chartStyles.boatIcon(Theme.c("#1b1f24"), "transparent", "arrow-ink-" + Theme.palette)
    readonly property string arrowInkSelected: chart.chartStyles.boatIcon(Theme.c("#ffffff"), "transparent", "arrow-ink-selected-" + Theme.palette)
    // AIS targets (alarms.rs): one not passing close, and one that is neither a rescue beacon nor
    // an aid to navigation. One passing close is red and bigger (Main.qml's shipAlarmInk).
    readonly property var notAlarming: ["==", ["get", "alarm"], ""]
    readonly property var notBeacon: ["all", ["==", ["get", "beacon"], ""], ["==", ["get", "aton"], ""]]
    // Aids to navigation sending AIS (Chart No. 1 S 17-18, ECDIS): the chart's magenta radio
    // station circle around a real one (the buoy itself is charted); for a virtual one, its
    // mark's function inside the circle and "V-AIS" beside it.
    readonly property string atonInk: Theme.mkeep("#b03c95")
    readonly property var shipIconImage: ["case", ["!", chart.notAlarming], "ais-ship-alarm", ["get", "lost"], "ais-ship-lost", "ais-ship"]
    // Smaller when zoomed out, where a busy harbor would be a pile of full-size triangles:
    // full size from zoom 10, 60% by zoom 7; a ship passing close stays full size.
    readonly property var shipIconSize: ["interpolate", ["linear"], ["zoom"],
        7, ["case", ["!", chart.notAlarming], 0.7, ["get", "still"], 0.24, 0.33],
        10, ["case", ["!", chart.notAlarming], 0.7, ["get", "still"], 0.4, 0.55]]
    readonly property var shipShownAtZoom: ["any", ["!=", ["get", "still"], true], ["!", chart.notAlarming],
                                            [">=", ["zoom"], chart.window.stillShipsMinZoom]]
    // What it is doing: one small black triangle just behind the arrow's
    // tail, pointing the same way as the head while the current builds, and the opposite way while
    // it eases. None near its strongest, nor at slack. Each arrow length has its own place for it, an
    // offset in the arrow's own direction behind the tail (the icons are drawn at 2x).
    readonly property color currentMarkInk: Theme.mkeep("#10151a")
    function currentMarkLayout(image, places) {
        const at = x => ["literal", [x, 0]]
        return {
            "icon-image": image,
            "icon-anchor": "center",
            "icon-offset": ["step", ["get", "kn"], at(places[0]), 0.5, at(places[1]), 1, at(places[2]), 1.5, at(places[3]),
                            2.5, at(places[4]), 3.5, at(places[5]), 4.5, at(places[6]), 5.5, at(places[7])],
            "icon-rotate": ["-", ["get", "heading"], 90],
            "icon-rotation-alignment": "map",
            "icon-size": 0.5,
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        }
    }
    // ---- Under the wind's colors: the chart's land and water show through,
    // each one flat color, so the colors read the same everywhere on the water and plainly
    // darker on land (lighter at night). Depth shades, and the edges where charts meet, would show
    // as patches. ----
    readonly property string plainWater: Theme.m("#ffffff")
    readonly property string plainLand: Theme.m("#1b1f24")
    // The world map's fade, as the style has it (chart_styles.cpp, addWorldMap).
    readonly property var worldFade: ["interpolate", ["linear"], ["zoom"], 8, 1, 9, 0]
    // The chart's names while plain: towns and land only, not the bays, channels and
    // landmarks. Otherwise the style's own filter (enc::style, the names layer).
    readonly property var namesShown: [">=", ["zoom"], ["coalesce", ["get", "minz"], 0]]
    // The route point being steered for, while following.
    readonly property color nextColour: Theme.mkeep("#f59e0b")
    function angleOrZero(deg) { return isNaN(deg) ? 0 : deg }

    // ---- Route editing's hand-off between handlers (RouteDrag below) ----
    // Dragging a waypoint or a "+" on the route: it takes the finger from anything (the map's
    // drag, and its own TapHandler, which holds the finger from the press), and lets a pinch
    // (another kind of handler) take it, but not the map's drag (the same kind: approving
    // that, the finger went back and forth between them, the map moved, and each time the
    // "+" let go it added a waypoint). A pinch with one finger on a waypoint zoomed and
    // dragged the waypoint at once. A drag a pinch takes over is cut
    // short, and one that starts during a pinch (taking a finger over from it) does nothing:
    // it leapt by all that finger had moved. Nothing moves either way.
    readonly property int routeGrab: PointerHandler.CanTakeOverFromAnything
                                     | PointerHandler.ApprovesTakeOverByHandlersOfDifferentType
    // Which handler holds a finger while route points are dragged, for tracing a hand-off that
    // goes wrong. Off unless asked for: QT_LOGGING_RULES="chartplotter.route.debug=true".
    LoggingCategory {
        id: routeLogging
        name: "chartplotter.route"
        defaultLogLevel: LoggingCategory.Warning
    }
    function routeLog(what) {
        console.debug(routeLogging, Date.now() % 1000000, what, "| drag=" + routeLayer.dragKind + "/" + routeLayer.dragIndex,
                      "pinch=" + pinch.active, "pan=" + mapDrag.active)
    }
    // A route handle was let go: place the point where it was dropped (FR-NAV route editing).
    // `kind` "move" moves waypoint `index`; "insert" adds one before it; "add" adds at the end.
    function routeCommit(kind, index, p) {
        routeLog("COMMIT " + kind + " " + index)
        const ll = screenToLatLon(p.x, p.y)
        if (kind === "move") {
            chart.core.routeMove(index, ll[0], ll[1])
            window.selectedWp = index
        } else if (kind === "add") {
            chart.core.routeAdd(ll[0], ll[1])
            window.selectedWp = window.wps.length
        } else {
            chart.core.routeInsert(index, ll[0], ll[1])
            window.selectedWp = index
        }
    }
    function onRouteLayer(handler) { return routeLayer.mapFromItem(null, handler.centroid.scenePosition) }

    // ---- The chart's own view (docs/10 §10.12): where it looks, following the boat, its
    // bearing, the glides, how it starts and saves where it was, and screen <-> position. ----

    // The map's camera now, for Settings → About (asked for, not bound: a binding would run at
    // every frame of a pan).
    function mapViewNow() { return { "zoom": map.zoomLevel, "lat": map.coordinate[0], "lon": map.coordinate[1] } }

    // Keep own-ship in the middle of the map. Dragging the map turns this off. A --view
    // start position means "look here", so following starts off.
    property bool following: !startView && !backdrop

    // Which way is up while following (FR-CHT-004): north, or the course
    // over ground. Heading-up comes later. Each chart its own: the Chart
    // page's is a setting of this screen ("map.orientation"); a chart tile's is kept with its
    // view ("dashboards.views"). A tile following the Chart page's turned its boat and course
    // line for a map that wasn't turned.
    property string tileOrientation: "north_up"
    readonly property bool courseUp: (isHome ? (chart.core.settings["map.orientation"] ?? "north_up")
                                      : showFollowButtons ? tileOrientation : "north_up") === "course_up"

    // The map's bearing as last set here (the MapLibre item doesn't report it).
    property real mapBearing: 0

    // Course up: the course the map is turned to, smoothed from the readings (NaN: none yet).
    property real shownCourse: NaN

    readonly property point boatScreenPoint: following && !gliding ? boatOnScreen
        : nearOnScreen(chart.core.latitude, chart.core.longitude)

    readonly property real markPixels: chart.core.sogKnots * 185.2 / (40075016.686 * Math.cos(chart.core.latitude * Math.PI / 180)
                                                               / (512 * Math.pow(2, map.zoomLevel)))

    // The world is 512 px wide at zoom 0 and twice that each level: as wide as the map from
    // here; zoom 1 at least.
    readonly property real minZoom: Math.max(1, Math.log2(Math.max(1, map.width) / 512))

    // The screen's corners as [lat, lon], longitudes counted from the view's middle so a view
    // across the date line comes out east of its west edge, not round the world (else a
    // view of the Pacific has no wind): -190 rather than 170.
    // Zoomed out to a world or more across (any way round, so the diagonal), the corners would
    // wrap onto each other: then the middle and 180 degrees either side.
    function viewCorners() {
        const mid = screenToLatLon(map.width / 2, map.height / 2)[1]
        const corners = [[0, 0], [map.width, 0], [0, map.height], [map.width, map.height]]
            .map(c => screenToLatLon(c[0], c[1]))
            .map(c => [c[0], mid + ((c[1] - mid + 540) % 360 + 360) % 360 - 180])
        const worldPx = 512 * Math.pow(2, map.zoomLevel)
        if (Math.hypot(map.width, map.height) >= worldPx - 1)
            return corners.map((c, i) => [c[0], mid + (i % 2 === 0 ? -180 : 180)])
        return corners
    }

    // When a style has loaded, put MapLibre's camera back where this item says it is. A style
    // that loads before the item's first camera update gets MapLibre's default camera instead,
    // and the map then disagrees with map.coordinate and map.zoomLevel (seen at start-up, when
    // the chart set replaces the first style). The chart manager draws its box from those two,
    // so they must match what's on screen. Setting a different zoom and back forces the update.
    Connections {
        target: map
        function onStyleLoadedChanged() {
            if (!map.styleLoaded) return
            const z = map.zoomLevel
            map.zoomLevel = z + 0.001
            map.zoomLevel = z
        }
    }

    // Follow own-ship. Underway the boat moves a pixel or two a second (6 kn at zoom 14 is
    // under one), so the map just steps there: a few frames per position. Gliding to each one
    // kept the map animating 80 % of the time, at full frame rate, for as long as the boat
    // moved: half a core on the Pi (NFR-PERF-004). A long way (the first fix, a jump in
    // position) still glides, so it's clear where the map went.
    // Course up turns the map with a smoothed course, a little at each reading. Stopped,
    // there's no course: the map stays as it was. A step of less than a pixel isn't taken
    // (a slow boat, or zoomed out): the map isn't redrawn for nothing.
    Connections {
        target: chart.core
        function onOwnShipChanged() {
            if (!chart.following || !chart.core.hasPosition || window.bench || !chart.startDone) return
            // Not while the map glides: setting the camera stops the glide where it is.
            if (chart.gliding) return
            chart.updateShownCourse()
            const to = chart.cameraFor(chart.core.latitude, chart.core.longitude, chart.mapBearing)
            if (chart.pixelsBetween(map.coordinate, to) > 100)
                chart.followCamera(800, chart.courseUp)
            else if (chart.courseUp && !isNaN(chart.shownCourse) && chart.shownCourse !== chart.mapBearing)
                chart.followCamera(0, chart.courseUp)
            else if (chart.pixelsBetween(map.coordinate, to) >= 1)
                map.coordinate = to
        }
    }

    // Each position moves the shown course a third of the way to the course read (about a
    // 2-second smoothing at one a second), and within half a degree onto it; a big change (a
    // tack, a start after a stop) at once. At every position, not only when the reading
    // changes: after a turn the course stays the same, and the shown course stopped part way,
    // the course line and the map a few degrees off the boat's arrow.
    function updateShownCourse() {
        const c = chart.core.cogDeg
        if (!courseUp || !following) {
            shownCourse = NaN
        } else if (!isNaN(c)) {
            const off = ((c - shownCourse) % 360 + 540) % 360 - 180
            shownCourse = isNaN(shownCourse) || Math.abs(off) > 30 || Math.abs(off) < 0.5 ? c
                        : Math.round(((shownCourse + off / 3) % 360 + 360) % 360 * 10) / 10
        }
    }

    // The map's bearing for an orientation: 0 for north up, the shown course for course up,
    // or null when there's no course yet (leave it as it is).
    function wantedBearing(up) {
        if (!up) return 0
        if (isNaN(shownCourse)) shownCourse = chart.core.cogDeg
        return isNaN(shownCourse) ? null : shownCourse
    }

    // Put the camera on the boat, turned for the orientation; `duration` 0: at once.
    // A glide (easeTo with a duration) is under way. Setting the camera meanwhile (a step to
    // the next position) stops it where it is: switching north up / course up, a position
    // arriving within the 0.4 s turn left the map part way round, while everything drawn over
    // it (the boat, the course line, the dangers-ahead corridor and rings) took the bearing
    // as set, and the further from the middle the further off they were.
    property bool gliding: false

    // The zoom the glide goes to (NaN: as it was), for settleTimer.
    property real glideZoom: NaN

    // `zoom`: also zoom to it, in the same glide (none: as it is).
    function followCamera(duration, up, zoom) {
        glide.stop()
        const bearing = wantedBearing(up)
        if (duration > 0) {
            const turnTo = bearing === null ? mapBearing : bearing
            const to = cameraFor(chart.core.latitude, chart.core.longitude, turnTo)
            gliding = true
            glideZoom = zoom === undefined ? NaN : zoom
            glideFrom = [map.coordinate[0], map.coordinate[1], map.zoomLevel, mapBearing]
            glideTo = [to[0], M.lonNear(to[1], map.coordinate[1]), zoom === undefined ? map.zoomLevel : zoom,
                       // The short way round.
                       mapBearing + ((turnTo - mapBearing) % 360 + 540) % 360 - 180]
            glide.duration = duration
            glide.start()
            return
        }
        const camera = { "center": cameraFor(chart.core.latitude, chart.core.longitude, bearing === null ? mapBearing : bearing) }
        glideZoom = zoom === undefined ? NaN : zoom
        if (zoom !== undefined) camera.zoom = zoom
        if (bearing !== null) {
            camera.bearing = bearing
            mapBearing = bearing
        }
        map.easeTo(camera, { "duration": duration })
        settleTimer.interval = duration + 100
        settleTimer.restart()
    }

    // A glide is the app's own, a step a frame, not MapLibre's easeTo: the item's coordinate and
    // zoom then stay true throughout, and everything drawn over the map from them (the route, the
    // boat, the tap ring, the dangers) moves with it. With easeTo they stayed put and jumped when it
    // ended. It costs frames only while it lasts.
    property var glideFrom: []

    property var glideTo: []

    property real glideAt: 0

    onGlideAtChanged: {
        if (!gliding || glideFrom.length === 0) return
        const part = (i) => glideFrom[i] + (glideTo[i] - glideFrom[i]) * glideAt
        map.coordinate = [part(0), M.lonNear(part(1), 0)]
        map.zoomLevel = part(2)
        if (glideTo[3] !== glideFrom[3]) {
            mapBearing = (part(3) % 360 + 360) % 360
            map.easeTo({ "center": map.coordinate, "zoom": map.zoomLevel, "bearing": mapBearing }, { "duration": 0 })
        }
    }

    NumberAnimation {
        id: glide
        target: chart
        property: "glideAt"
        from: 0
        to: 1
        easing.type: Easing.OutCubic
        onFinished: {
            chart.gliding = false
            chart.glideZoom = NaN
            chart.keepOnBoat()
            chart.fitMob(false)
        }
    }

    // Glide the map's middle to a place, as it is otherwise (zoom, bearing): a card moving the map
    // clear of the tapped spot, and back when it closes (300 ms, as Android's).
    function glideCenter(at, duration) { glideCamera(at, map.zoomLevel, duration) }
    // The same, with a zoom.
    function glideCamera(at, zoom, duration) {
        glide.stop()
        gliding = true
        glideZoom = NaN
        glideFrom = [map.coordinate[0], map.coordinate[1], map.zoomLevel, mapBearing]
        glideTo = [at[0], M.lonNear(at[1], map.coordinate[1]), zoom, mapBearing]
        glide.duration = duration
        glide.start()
    }

    // A finger on the map, taking it away from following, stops a glide where it is.
    onFollowingChanged: {
        if (following) mobFit = false
        if (!following && gliding) {
            glide.stop()
            gliding = false
            glideZoom = NaN
        }
    }

    // MapLibre's easeTo reads the camera back as it *starts* moving, so afterwards the item's
    // coordinate is where the glide began; and before the map is set up, easeTo does nothing.
    // A boat that moves gets the next position a second later and all is well, but a boat at
    // rest sends the same one for ever, and the map stayed wherever it was: once off Africa,
    // MapLibre's default camera. So when the glide is over, set the camera
    // to the boat, and while following check now and then that it's still there. Neither
    // costs a frame when it already is.
    // After a jump: the bearing as set, at once, and the boat where it should be.
    Timer {
        id: settleTimer
        onTriggered: {
            if (chart.gliding) return
            // With the zoom and centre as they are: the item reads the zoom back from MapLibre
            // after easeTo, and while the map is still being set up that's the whole world
            // (seen 1 in 5 starting in course up). It reads back where the glide began, so a
            // glide that zoomed: its zoom (else it went back to the old one).
            const zoom = isNaN(chart.glideZoom) ? map.zoomLevel : chart.glideZoom
            chart.glideZoom = NaN
            if (map.styleLoaded)
                map.easeTo({ "center": map.coordinate, "zoom": zoom, "bearing": chart.mapBearing },
                           { "duration": 0 })
            chart.keepOnBoat()
        }
    }

    Timer {
        running: chart.following && chart.startDone && chart.core.hasPosition && !window.bench
        interval: 3000
        repeat: true
        onTriggered: chart.keepOnBoat()
    }

    function keepOnBoat() {
        if (!following || !chart.core.hasPosition || window.bench || gliding) return
        const to = cameraFor(chart.core.latitude, chart.core.longitude, mapBearing)
        if (pixelsBetween(map.coordinate, to) >= 1) map.coordinate = to
    }

    // ---- Course up, zoomed in: the boat lower on the screen, so more of what's ahead shows.
    // In the middle at zoom 12 and out, a quarter of the way up from the
    // bottom at zoom 15 and in, sliding between. North up: always in the middle. ----
    readonly property real boatBelowMiddle: following && courseUp && !window.bench
        ? map.height * 0.25 * Math.max(0, Math.min(1, (map.zoomLevel - 12) / 3)) : 0

    // Where the boat is on the screen while following.
    readonly property point boatOnScreen: Qt.point(map.width / 2, map.height / 2 + boatBelowMiddle)

    // The map's centre that puts the boat at [lat, lon] there: ahead of it along the screen's
    // up, which is `bearing` (the map's, or the one it's turning to).
    function cameraFor(lat, lon, bearing) {
        return chart.core.movedBy(lat, lon, bearing, boatBelowMiddle * metresPerPixel(lat))
    }

    // Zooming changes how low the boat sits: keep the map on it at once, not at the next
    // position.
    onBoatBelowMiddleChanged: keepOnBoat()

    // ---- Where the chart opens: 1. where it was last time (map.last_view);
    // else 2. the boat, 30 nm across, if a position comes within a few seconds (a connection
    // that works gets 2 s more); else 3. a fixed spot in the charts, 30 nm across, so it's
    // always the same place. --view overrides all of it.
    // With no charts yet, the boat's view is zoomed out to show the 100 × 100 nm area that "Get
    // charts" would download, so it can be seen where charts will come in; with no position and
    // no charts it is 0, 0 (the world map is drawn at this zoom). A position that comes later
    // takes the map to the boat, as long as the map hasn't been touched. ----
    readonly property real fallbackZoom: 3

    property bool fallbackStart: false

    property bool startDone: startView || window.bench || backdrop

    property bool startWaitingForFix: false

    function viewAcross(nm, lat) {
        const metresPerPixel = nm * 1852 / Math.max(1, Math.min(chart.width, chart.height))
        return Math.log2(40075016.686 * Math.cos(lat * Math.PI / 180) / (512 * metresPerPixel))
    }

    function finishStart(lat, lon, zoom, follow) {
        startDone = true
        startTimer.stop()
        map.coordinate = [lat, lon]
        map.zoomLevel = Math.max(minZoom, Math.min(18, zoom))
        following = follow
        if (follow && courseUp) followCamera(0, true)
    }

    function startAtBoat() {
        finishStart(chart.core.latitude, chart.core.longitude, viewAcross(window.noCharts() ? 130 : 30, chart.core.latitude), true)
    }

    function atFallbackView() {
        const c = map.coordinate
        return Math.abs(c[0]) < 0.01 && Math.abs(c[1]) < 0.01 && Math.abs(map.zoomLevel - fallbackZoom) < 0.01
    }

    // A position came after the map was left at the fallback view: go to the boat, unless the
    // map has been moved since.
    function leaveFallbackStart() {
        const untouched = atFallbackView()
        fallbackStart = false
        if (untouched) startAtBoat()
    }

    // Where this chart was last time, "lat,lon,zoom,follow": the Home chart's setting
    // "map.last_view", a chart tile's entry in "dashboards.views" (by its view name).
    function savedViewText() {
        if (isHome) return String(chart.core.settings["map.last_view"] || "")
        return String((chart.core.settings["dashboards.views"] || {})[viewName] || "")
    }
    function writeViewText(text) {
        if (isHome) {
            chart.core.setSetting("map.last_view", text)
            return
        }
        // The list as the bridge has it, with any tile's view written a moment ago (setSetting
        // shows a change at once), so two tiles going at once keep both views.
        const all = Object.assign({}, chart.core.settings["dashboards.views"] || {})
        all[viewName] = text
        chart.core.setSetting("dashboards.views", all)
    }

    // A chart tile waits until it has a size: it starts at 0 x 0, and Home's view of that moment is
    // zoomed right out (zoom 3), with no chart detail. Without a saved view it starts as Home does,
    // on the boat; a saved view zoomed out to the world (zoom 4 or less) is ignored for the same
    // reason.
    function tryStart() {
        if (startDone || !chart.core.settingsReady) return
        if (!isHome && (width < 50 || height < 50 || viewName === "dash_none")) return
        const saved = savedViewText().split(",").map(Number)
        // A tile's has a fifth: 1 course up, 0 north up.
        if (!isHome && saved.length >= 5) tileOrientation = saved[4] === 1 ? "course_up" : "north_up"
        if (saved.length >= 4 && saved.slice(0, 4).every(v => !isNaN(v)) && Math.abs(saved[0]) <= 85 && Math.abs(saved[1]) <= 180
                && (isHome || saved[2] > 4)) {
            finishStart(saved[0], saved[1], saved[2], saved[3] === 1)
            lastSavedView = saved
        } else if (chart.gpsOk) {
            startAtBoat()
        } else if (!startTimer.running) {
            startTimer.start()
        }
    }

    // A chart tile gets its size after it is made: it starts then.
    onWidthChanged: if (!isHome && !startDone) tryStart()
    onViewNameChanged: if (!isHome && !startDone) tryStart()
    onHeightChanged: if (!isHome && !startDone) tryStart()

    Timer {
        id: startTimer
        interval: 3000
        onTriggered: {
            if (chart.startDone) return
            if (chart.gpsOk) { chart.startAtBoat(); return }
            // A connection that's receiving: 2 s more for a position.
            if (!chart.startWaitingForFix && chart.core.connections.some(c => c.status === "receiving")) {
                chart.startWaitingForFix = true
                interval = 2000
                restart()
                return
            }
            // The core's fixed spot in the charts (charts.home: the middle of the most
            // detailed installed chart); the middle of all the charts can be open sea.
            const home = window.chartsState.home
            if (home) {
                chart.finishStart(home[0], home[1], chart.viewAcross(30, home[0]), true)
            } else {
                // No charts and no position: 0, 0 (where the map starts), the world in view.
                chart.fallbackStart = true
                chart.finishStart(0, 0, chart.fallbackZoom, false)
            }
        }
    }

    // A chart tile made after the settings came (a dashboard opened later, a chart just added)
    // starts now: no change to the settings may come to start it, and it would stay gray.
    // A chart tile adds its own style objects, as Main.qml does for the Chart page's when the
    // app starts: without them it draws no ships, purple depths, currents or wind colors.
    Component.onCompleted: {
        if (!isHome) {
            addParameters()
            if (window.chartMode) restyleChart(true)
            addWindHiders()
        }
        tryStart()
    }
    // Restyling only applies to a chart: a tile's added when one appears, dropped when it goes
    // (the Chart page's by Main.qml).
    Connections {
        target: window
        enabled: !chart.isHome
        function onChartModeChanged() { chart.restyleChart(window.chartMode) }
    }
    Connections {
        target: chart.core
        function onSettingsChanged() { chart.tryStart() }
        function onStateChanged() {
            if (!chart.startDone && startTimer.running && chart.gpsOk) chart.startAtBoat()
            else if (chart.fallbackStart && chart.gpsOk) chart.leaveFallbackStart()
        }
    }

    // Save the view now and then: at most every 2 minutes, and only when it moved more than a
    // little (half a kilometre, half a zoom level) or following changed. A boat at 6 kn writes
    // about every 3 minutes, a still one never: a few small SQLite writes an hour.
    property var lastSavedView: null

    Timer {
        running: chart.startDone && !window.bench && !chart.startView && !chart.backdrop && chart.core.settingsReady
        interval: 120000
        repeat: true
        onTriggered: chart.saveView()
    }

    // `exact`: even a small move (a tile going away keeps just what it showed).
    function saveView(exact) {
        if (fallbackStart && atFallbackView()) return   // not yet anywhere: don't keep 0, 0
        const v = [map.coordinate[0], map.coordinate[1], map.zoomLevel, following ? 1 : 0, courseUp ? 1 : 0]
        const old = lastSavedView
        if (old && (isHome || old[4] === v[4])) {
            if (exact && old.every((x, i) => Math.abs(x - v[i]) < 1e-6)) return
            const metres = chart.core.metresBetween(old[0], old[1], v[0], v[1])
            if (!exact && metres < 500 && Math.abs(v[2] - old[2]) < 0.5 && v[3] === old[3]) return
        }
        lastSavedView = v
        writeViewText(v[0].toFixed(5) + "," + v[1].toFixed(5) + "," + v[2].toFixed(2) + "," + v[3]
                      + (isHome ? "" : "," + v[4]))
    }

    // Its follow buttons taken away while course up: north up again.
    onShowFollowButtonsChanged: {
        if (showFollowButtons || isHome || mapBearing === 0) return
        shownCourse = NaN
        if (following && chart.core.hasPosition) {
            followCamera(400, false)
        } else {
            mapBearing = 0
            map.easeTo({ "center": map.coordinate, "zoom": map.zoomLevel, "bearing": 0 }, { "duration": 0 })
        }
    }
    function setOrientation(mode) {
        if (isHome) {
            chart.core.setSetting("map.orientation", mode)
        } else {
            tileOrientation = mode
            saveView()
        }
        shownCourse = NaN
        followCamera(400, mode === "course_up")
    }

    // Back to the boat, in the orientation used last; zoomed out wider than this (nm across the
    // screen's short side), zoomed in to it, close enough to see what's around the boat.
    // Closer in already: as it is. Up to a whole zoom level: tiles are
    // made per level, and just under one (8.99) the map shows the next level down's charts,
    // which can be the coarse overview (1:700,000 over Puget Sound below zoom 9).
    readonly property real followAcrossNm: 50

    function followAgain() {
        following = true
        shownCourse = NaN
        const close = Math.ceil(viewAcross(followAcrossNm, chart.core.latitude) - 0.05)
        followCamera(500, courseUp, map.zoomLevel < close ? close : undefined)
    }

    // ---- Crew overboard (FR-NAV-010): the boat and the mark kept in view, in the part of the chart
    // the card leaves free (`mobRoom`, in the map's pixels: Main.qml), until a finger moves or zooms
    // the map, or the boat is followed again. ----
    property bool mobFit: false
    property rect mobRoom: Qt.rect(0, 0, width, height)
    onMobRoomChanged: fitMob(false)
    // Where the map was before, for when it's canceled.
    property var beforeMob: null
    // Close enough for the boat's own length to show; no closer, as a GPS position is a few metres off.
    readonly property real mobClosest: 16.5
    function startMobFit() {
        // No position marked: nothing to keep in view but the boat, so following it goes on.
        if (!window.mob || typeof window.mob.lat !== "number") return
        if (!beforeMob) beforeMob = { "at": [map.coordinate[0], map.coordinate[1]], "zoom": map.zoomLevel, "followed": following }
        movedFrom = null
        following = false
        mobFit = true
        fitMob(true)
    }
    // Canceled: back to where the map was, unless it has been moved by hand since.
    function endMobFit() {
        const b = beforeMob, was = mobFit
        beforeMob = null
        mobFit = false
        if (!b || !was) return
        if (b.followed && chart.core.hasPosition) {
            following = true
            followCamera(500, courseUp, b.zoom)
        } else {
            glideCamera(b.at, b.zoom, 500)
        }
    }
    // `now`: even if both are in view already. Otherwise only when one is about to leave it, or
    // the boat has come so much closer that they'd fit much larger: the map stays still in
    // between, and costs no frames.
    function fitMob(now) {
        const m = window.mob
        if (!mobFit || !startDone || !m || typeof m.lat !== "number" || window.tapAt !== null || (gliding && !now)) return
        const r = mobRoom
        if (r.width < 40 || r.height < 40) return
        // (The short way round between them, across the date line too.)
        const boat = chart.core.hasPosition ? [chart.core.latitude, chart.core.longitude] : [m.lat, m.lon]
        const boatLon = M.lonNear(boat[1], map.coordinate[1]), markLon = M.lonNear(m.lon, boatLon)
        const a = latLonToScreen(boat[0], boatLon), b = latLonToScreen(m.lat, markLon)
        const edgeX = Math.min(48, r.width / 5), edgeY = Math.min(48, r.height / 5)
        const inside = [a, b].every(p => p.x >= r.x + edgeX && p.x <= r.x + r.width - edgeX
                                         && p.y >= r.y + edgeY && p.y <= r.y + r.height - edgeY)
        // How much larger they'd fit, with a quarter of the room to spare to move in.
        const larger = 0.75 * Math.min((r.width - 2 * edgeX) / Math.max(1, Math.abs(a.x - b.x)),
                                       (r.height - 2 * edgeY) / Math.max(1, Math.abs(a.y - b.y)))
        const zoom = Math.max(minZoom, Math.min(mobClosest, map.zoomLevel + Math.log2(larger)))
        if (!now && inside && zoom - map.zoomLevel < 1.5) return
        glideCamera(centreToShow((boat[0] + m.lat) / 2, (boatLon + markLon) / 2, zoom, r.x + r.width / 2, r.y + r.height / 2), zoom, 500)
    }
    Connections {
        target: chart.core
        enabled: chart.mobFit
        function onOwnShipChanged() { chart.fitMob(false) }
    }

    // Where a pinch or wheel zoom is centred: at `point`, or at the boat while following it.
    function zoomCentre(point) {
        return following && chart.core.hasPosition ? boatOnScreen : point
    }

    // Where a finger is now on the route layer: from its place in the window, mapped through
    // the turned picture (ScreenTurn, the F10R), as a DragHandler's translation isn't (it's in
    // the window's coordinates: drags went a quarter turn off).
    // One line per hand-off between the handlers that can
    // hold a finger on the route, to the journal, so a stuck bit of route or extra route points can
    // be traced afterwards (journalctl --user -u chartplotter | grep "route ").
    // When a pinch last ended. A pinch can switch off and on every 30 ms as the fingers move (the
    // F10R), and in each gap a route handle under a finger would start a drag of its own and move a
    // point when the fingers lift: a finger that has just pinched isn't a drag.
    property double lastPinchEnd: 0

    readonly property int pinchSettleMs: 1500

    // Roughly how far apart two [lat, lon] points are on screen at the map's zoom.
    function pixelsBetween(a, b) {
        return chart.core.metresBetween(a[0], a[1], b[0], b[1]) / metresPerPixel(a[0])
    }

    // How far from the finger counts as "under it", in screen pixels (a fingertip on the 7-inch
    // Pi screen, about 8 mm across).
    readonly property real fingerPixels: 22

    function metresPerPixel(lat) {
        return 40075016.686 * Math.cos(lat * Math.PI / 180) / (512 * Math.pow(2, map.zoomLevel))
    }

    // A card moved the map to show its spot (bringIntoBox): where the map was and whether it
    // followed the boat. Closing the card goes back (as Android): following
    // again, or to where it was. A finger moving the map meanwhile forgets it.
    property var movedFrom: null
    function moveBack() {
        const m = movedFrom
        movedFrom = null
        if (!m) return
        if (m.followed && chart.core.hasPosition) {
            following = true
            followCamera(500, courseUp)
        } else {
            glideCenter(m.at, 300)
        }
    }
    // The tap card covers the tapped spot (as Android's clearOfCard): glide the
    // map so the spot shows just above the card in portrait, or just beside it in landscape (a
    // finger's room and a bit from its edge, or the middle of what's left if that's nearer;
    // the middle is too far), clear of the buttons at the right edge. A spot
    // in view already stays put. True when it moved. Checked again as the card grows, until the
    // map has moved once or a finger moves it (`coverChecked`; Main.qml).
    property bool coverChecked: false
    readonly property real fingerRoom: 36
    function clearOfCard(lat, lon, r, beside) {
        const room = fingerRoom
        // Mid-glide (the card grew while the map moved): where the glide ends counts, and a new
        // glide from here goes on to the new place in one movement (waiting
        // for the first to end would make a pause). `base`: the middle of the screen where it ends.
        const mid = Qt.point(map.width / 2, map.height / 2)
        const base = panGliding() ? nearOnScreen(glideTo[0], glideTo[1]) : mid
        const now = nearOnScreen(lat, lon)
        const p = Qt.point(now.x - base.x + mid.x, now.y - base.y + mid.y)
        const under = p.x > r.x - room && p.x < r.x + r.width + room && p.y > r.y - room && p.y < r.y + r.height + room
        // Off the chart: not tapped, but asked for (a route point on the timeline).
        const off = p.x < 0 || p.x > map.width || p.y < 0 || p.y > map.height
        if (!under && !off) return false
        const right = r.x + r.width
        const near = room * 2
        const wanted = beside
            ? Qt.point(Math.min(right + near, right + (map.width - right) / 2), off ? map.height / 2 : Math.max(p.y, room))
            : Qt.point(off ? map.width / 2 : Math.max(room, Math.min(p.x, map.width - 64 - room)), Math.max(r.y / 2, r.y - near))
        if (!movedFrom) movedFrom = { "at": [map.coordinate[0], map.coordinate[1]], "followed": following }
        following = false
        glideCenter(screenToLatLon(base.x + p.x - wanted.x, base.y + p.y - wanted.y), 300)
        return true
    }
    // A glide that only pans (glideCenter's): its end can be moved on while it goes.
    function panGliding() {
        return gliding && glideTo.length === 4 && glideTo[2] === glideFrom[2] && glideTo[3] === glideFrom[3]
    }
    // Pan so a place is on the chart where the panel leaves it free, if it isn't already.
    function bringIntoView(lat, lon) {
        const side = window.explainPanelItem.side
        const left = side ? window.explainPanelItem.width + 24 : 0
        const bottom = side ? map.height : map.height * 0.5
        bringIntoBox(lat, lon, left, 0, map.width, bottom)
    }
    // Pan so a place is inside the part of the chart from (left, top) to (right, bottom), in
    // its pixels, if it isn't already: in the middle of it.
    // `zoom`: zoomed to it there too, and in the box's middle.
    function bringIntoBox(lat, lon, left, top, right, bottom, zoom) {
        if (zoom === undefined) {
            const at = latLonToScreen(lat, lon)
            const inView = at.x > left + 40 && at.x < right - 40 && at.y > top + 40 && at.y < bottom - 40
            if (inView) return
        }
        // Where it was, the first time a card moves it (moveBack).
        if (!movedFrom) movedFrom = { "at": [map.coordinate[0], map.coordinate[1]], "followed": following }
        following = false
        if (zoom !== undefined) map.zoomLevel = zoom
        map.coordinate = centreToShow(lat, lon, zoom === undefined ? map.zoomLevel : zoom,
                                      (left + right) / 2, (top + bottom) / 2)
    }

    // The centre that puts `lat`, `lon` at screen point x, y at `zoom`: worked out, not measured on
    // the map just moved and zoomed, which put a hazard picked in the suggested route's list while
    // zoomed out under the list.
    function centreToShow(lat, lon, zoom, x, y) {
        const b = mapBearing * Math.PI / 180
        const w = M.worldSize(zoom)
        const dx = map.width / 2 - x, dy = map.height / 2 - y
        return [M.latOf(M.mercY(lat) + (dx * Math.sin(b) + dy * Math.cos(b)) / w),
                M.lonOf(M.mercX(lon) + (dx * Math.cos(b) - dy * Math.sin(b)) / w)]
    }

    // Screen and position, with the map turned by its bearing (course up): a screen offset
    // turned by the bearing is the offset on the map. Web Mercator as in ChartManager.qml.
    function screenToLatLon(x, y) {
        const b = mapBearing * Math.PI / 180
        const dx = x - map.width / 2, dy = y - map.height / 2
        const w = M.worldSize(map.zoomLevel)
        return [M.latOf(M.mercY(map.coordinate[0]) + (dx * Math.sin(b) + dy * Math.cos(b)) / w),
                M.lonOf(M.mercX(map.coordinate[1]) + (dx * Math.cos(b) - dy * Math.sin(b)) / w)]
    }

    function latLonToScreen(lat, lon) {
        const b = mapBearing * Math.PI / 180
        const w = M.worldSize(map.zoomLevel)
        const mx = (M.mercX(lon) - M.mercX(map.coordinate[1])) * w
        const my = (M.mercY(lat) - M.mercY(map.coordinate[0])) * w
        return Qt.point(map.width / 2 + mx * Math.cos(b) + my * Math.sin(b),
                        map.height / 2 - mx * Math.sin(b) + my * Math.cos(b))
    }

    // A single place, the short way round from the map's middle across the date line. Not for the
    // points of a line, which could end up on either side of the world.
    function nearOnScreen(lat, lon) { return latLonToScreen(lat, M.lonNear(lon, map.coordinate[1])) }

    // ---- The chart's own data layers (docs/10 §10.12): its current arrows, wind barbs and
    // colors, and the tide its soundings use, asked of the core for this chart's view
    // (`viewName`). Moved from Main.qml (step 1c-ii). ----

    // The arrows, from zoom 10, for the places in view at the time shown (FR-ENV-002): the way the
    // water runs, one color and one thickness, longer the faster it is (thickness and
    // dots confuse). Centered on the station, which has no mark of
    // its own. Slack: a short arrow with a head at each end, along the channel. Places with only
    // offsets from another are drawn the same, by the speed estimated for them. No names on the
    // map: the station's name goes on its card. Asked of the core for the box in view, after a
    // pan, as the time moves, and each minute.
    readonly property int currentArrowZoom: 10

    // From zoom 10 on this chart's own map (a chart tile with its own layers would
    // draw them zoomed right out if the rule were on the window's switch).
    readonly property bool currentArrowsWanted: chart.currentsLayerOn && window.chartMode && chart.shown && !window.bench && !windPlain
                                                && map.zoomLevel >= currentArrowZoom

    property string currentArrowsJson: ""

    function askCurrentArrows() {
        if (!currentArrowsWanted) {
            chart.core.currentsMapClear(viewName)
            return
        }
        const corners = [[0, 0], [map.width, 0], [0, map.height], [map.width, map.height]]
            .map(c => chart.screenToLatLon(c[0], c[1]))
        const lats = corners.map(c => c[0]), lons = corners.map(c => c[1])
        const south = Math.min(...lats), north = Math.max(...lats), west = Math.min(...lons), east = Math.max(...lons)
        // A little beyond the edges, so a pan shows arrows at once.
        const padLat = (north - south) * 0.2, padLon = (east - west) * 0.2
        chart.core.currentsMap(viewName, west - padLon, south - padLat, east + padLon, north + padLat)
    }

    onCurrentArrowsWantedChanged: currentSettle.restart()

    // The window's windModel changed (it's the app's, not the chart's).
    Connections { target: window; function onWindModelChanged() { windSettle.restart() } }

    readonly property bool windColorsWanted: windBarbsWanted && (chart.windStyle === "colors" || chart.windStyle === "colors_barbs")

    // While the colors show, the chart is plain (on a busy chart the colors
    // can't be read): land, water and the shore only, under the colors; our boat, other ships,
    // the arrows or barbs, and the user's own route, marks and tracks over them. No depths,
    // names, marks, areas, cables, tides, currents or chart-coverage shading.
    // Only once the colors are there (else the chart goes white, black at night,
    // while they loaded). Ready: a picture with speeds is on the map (after its swap,
    // windColorsSwap).
    property bool windColorsReady: false
    property bool windPlain: false
    readonly property bool windShouldPlain: windColorsWanted && windColorsReady
    // Going plain and back makes the map lay its tiles out again, with black patches meanwhile
    // (on the Pi). So, as Android's MapFade: a still picture of the map goes
    // over it, the change is made underneath, and the picture fades out once the map has had
    // time to draw. The map isn't redrawn for the fade.
    onWindShouldPlainChanged: windChange()
    function windChange() {
        if (windShouldPlain === windPlain) return
        // A change already under a picture: made at its end (windCoverFade).
        if (windCover.busy) return
        windCover.busy = true
        const asked = map.visible && map.width > 0 && !window.bench && map.grabToImage(result => {
            windCover.shot = result
            windCover.source = result.url
            windCover.opacity = 1
            windApply()
            windCoverHold.restart()
        })
        // No picture to be had: only the change.
        if (!asked) {
            windApply()
            windCover.busy = false
        }
    }
    function windApply() {
        windPlain = windShouldPlain
        if (!windColorsWanted) clearWindColors()
    }
    // Dropped at once if the map moves: the picture is of where it was.
    function windCoverDrop() {
        windCoverHold.stop()
        windCoverFade.stop()
        windCover.opacity = 0
        windCover.source = ""
        windCover.shot = null
        windCover.busy = false
        windChange()
    }

    // The chart's layers that stay: what land and water are, and the shoreline.
    readonly property var windPlainKeep: ["background", "under", "depare", "coalne", "streams", "world-sea", "world-land",
                                          "world-lakes", "wind-colors-a", "wind-colors-b", "wind-coast",
                                          // The seawalls and piers: the shore where the coastline stops.
                                          "structures-edge",
                                          // Place names to find one's way by:
                                          // the chart's towns and land, the world map's cities.
                                          "names", "world-places"]

    // One for each other layer of the chart, made once and kept: taking one off the map would
    // take its layer away with it. Each turns its layer off while the chart is plain.
    property var windHiders: ({})

    function addWindHiders() {
        const layers = (window.chartset && window.chartset.layers ? window.chartset.layers : [])
            .concat([{ "id": "world-lake-names", "type": "symbol" }])
        for (const l of layers) {
            if (windPlainKeep.includes(l.id) || windHiders[l.id]) continue
            const p = windHider.createObject(chart, { "styleId": l.id, "type": l.type })
            windHiders[l.id] = p
            map.addStyleParameter(p)
        }
    }

    // The window's chartset changed (it's the app's, not the chart's).
    Connections { target: window; function onChartsetChanged() { chart.addWindHiders() } }

    // The window's windBandKn changed (it's the app's, not the chart's).
    Connections { target: window; function onWindBandKnChanged() { chart.showWindColors() } }

    // Only once the map's style is loaded: barbs that arrive before that aren't drawn until the
    // next ones do (seen at start-up, with the layer already on). A style reloading (the chart set
    // replacing the first one) asks again. Asked with no forecast yet too: that's when the core
    // fills the view in.
    readonly property bool windBarbsWanted: chart.windLayerOn && chart.windDrawn && chart.shown && !window.bench && map.styleLoaded

    property string windBarbsJson: ""

    // An image per barb (every 5 knots to 100, and calm), each way round for the hemispheres,
    // made the first time the layer is on and kept. The barbs' source and layer are added to the
    // map only after them: MapLibre adds everything again in that order whenever the style
    // reloads, and barbs laid out before their images exist stay blank until new ones arrive
    // (seen at start-up, about one start in three).
    property bool windImagesWanted: false

    property bool windLayersAdded: false

    // Zooming out squeezes the barbs made for the zoom before together until new ones come
    // (hidden rather than shown squashed). Zooming in only spreads
    // them, which reads fine. The core answers only the latest question, so the barbs shown are
    // for the zoom last asked about.
    property real windAskedZoom: 0

    property real windBarbsZoom: 0

    readonly property bool windBarbsSquashed: map.zoomLevel < windBarbsZoom - 0.15
    // Hidden as squashed: ask for this zoom's, whatever zoomed it out (else the
    // arrows stay away: only the chart in use asks again when its map moves).
    onWindBarbsSquashedChanged: if (windBarbsSquashed && windBarbsWanted) windSettle.restart()
    // The arrows and barbs held back a moment after the chart is shown again: MapLibre lays out
    // symbols whose picture isn't back yet blank, and the same data again doesn't lay them out
    // anew (else no arrows on the Chart page after a dashboard).
    property bool windHeld: false
    // A route point being dragged on this chart (a dashboard's swipe keeps off it).
    readonly property bool routeDragging: routeLayer.holders > 0
    onShownChanged: if (shown) { windHeld = true; refreshWindLayers(); windRelease.restart() }
    Timer { id: windRelease; interval: 600; onTriggered: chart.windHeld = false }
    // The barbs' and arrows' pictures and layers given to the map again, on top.
        // The Chart page's are added at start-up, before its map has loaded
    // its style, and the map lost them. Again each time it's shown and each time a style loads.
    Connections {
        target: map
        function onStyleLoadedChanged() { if (map.styleLoaded) chart.refreshWindLayers() }
    }
    function refreshWindLayers() {
        if (!windLayersAdded) return
        for (let i = 0; i < windImages.count; i++) {
            const o = windImages.objectAt(i)
            if (!o) continue
            map.removeStyleParameter(o)
            map.addStyleParameter(o)
        }
        for (const p of [windArrowImage, windLayer, windArrowLayer, windBarbFilter, windArrowFilter]) {
            map.removeStyleParameter(p)
            map.addStyleParameter(p)
        }
    }

    readonly property var windNone: ["==", ["get", "b"], -1]

    // Which is shown: 0 for a, 1 for b.
    property int windColorsShown: 0

    property var windSpeedsNow: null

    function showWindColors() {
        const sp = windColorsWanted ? windSpeedsNow : null
        if (!sp || !sp.data) {
            windColorsReady = false
            // Off while the chart is plain: cleared under the picture (windApply). Else at once.
            if (!windColorsWanted && windPlain) return
            clearWindColors()
            return
        }
        const corners = [[sp.west, sp.north], [sp.east, sp.north], [sp.east, sp.south], [sp.west, sp.south]]
        const url = chart.chartStyles.windColors(sp.data, sp.cols, sp.rows, Theme.chart, window.windBandKn)
        // The same place as the one shown (the time moved, the timeline playing:
        // else the colors stand still while it plays, the swap put off each time): into
        // the one shown, which keeps the old picture where it is until the new one has loaded.
        const shown = windColorsShown === 0 ? windColorsA : windColorsB
        if (!windColorsSwap.running && JSON.stringify(shown.coordinates) === JSON.stringify(corners)) {
            shown.url = url
            // Just turned on: loading, as a new place would be.
            if (!windColorsReady) windReadyWait.restart()
            return
        }
        // A new place: into the other one, shown once it has had time to load.
        const next = 1 - windColorsShown
        const target = next === 0 ? windColorsA : windColorsB
        target.coordinates = corners
        target.url = url
        windColorsSwap.next = next
        if (!windColorsSwap.running) windColorsSwap.start()
    }

    onWindColorsWantedChanged: showWindColors()

    // Clear: nothing to put in the wrong place, so both at once.
    function clearWindColors() {
        windColorsSwap.stop()
        windReadyWait.stop()
        windColorsA.url = chart.chartStyles.windColorsNone()
        windColorsB.url = chart.chartStyles.windColorsNone()
    }

    // Where and for what the barbs were last asked: the map moving a little (following the boat)
    // doesn't ask again (else about once a second, each a new answer worked
    // out); a new zoom, time, forecast, model or minute, or a tenth of the view moved, does.
    property var windAskedAt: null
    function askWindBarbs() {
        if (!windBarbsWanted) {
            // Still on the screen until the chart goes back (windSource): ask again then.
            if (windPlain) { windSettle.restart(); return }
            windAskedAt = null
            chart.core.windMapClear(viewName)
            return
        }
        const corners = chart.viewCorners()
        const lats = corners.map(c => c[0]), lons = corners.map(c => c[1])
        const south = Math.min(...lats), north = Math.max(...lats), west = Math.min(...lons), east = Math.max(...lons)
        // The view's size too: a tile resized or the screen turned (F10R) asks for its new edges.
        const key = [map.zoomLevel.toFixed(2), window.windModel, Math.round(window.timeOffset),
                     Math.floor(Date.now() / 60000), window.windForecast ? window.windForecast.last_unix : 0,
                     Math.round(map.width), Math.round(map.height)].join("|")
        const c = map.coordinate, a = windAskedAt
        if (a && a.key === key && windBarbsSeq > 0
                && Math.abs(c[0] - a.lat) < (north - south) * 0.1 && Math.abs(c[1] - a.lon) < (east - west) * 0.1)
            return
        windAskedAt = { "lat": c[0], "lon": c[1], "key": key }
        // A little beyond the edges, so a pan shows barbs at once.
        const padLat = (north - south) * 0.2, padLon = (east - west) * 0.2
        windAskedZoom = map.zoomLevel
        chart.core.windMap(viewName, west - padLon, south - padLat, east + padLon, north + padLat, map.zoomLevel)
    }

    onWindBarbsWantedChanged: windSettle.restart()

    // A new forecast: its barbs.
    // The window's windForecast changed (it's the app's, not the chart's).
    Connections { target: window; function onWindForecastChanged() { windSettle.restart() } }

    // ---- How much the charts are enlarged (FR-CHT-011): the label bottom right, and the stripes on
    // the water a coarser chart fills in with beside a more detailed one. Asked of the core for this
    // chart's view, four times a second at most while it moves. Not while the wind's colors show:
    // the chart is plain, its depths hidden. ----
    readonly property bool enlargedWanted: window.chartMode && chart.shown && !window.bench && !windPlain

    function askEnlarged() {
        if (!enlargedWanted) {
            chart.core.chartsEnlargedClear(viewName)
            return
        }
        const corners = chart.viewCorners()
        const lats = corners.map(c => c[0]), lons = corners.map(c => c[1])
        chart.core.chartsEnlarged(viewName, map.coordinate[0], map.coordinate[1], map.zoomLevel,
                                  Math.min(...lons), Math.min(...lats), Math.max(...lons), Math.max(...lats))
    }

    onEnlargedWantedChanged: enlargedSoon.start()

    Timer { id: enlargedSoon; interval: 250; running: true; onTriggered: chart.askEnlarged() }

    // Another chart set: its own outlines.
    Connections { target: window; function onChartsetChanged() { enlargedSoon.start() } }

    readonly property var enlarged: (chart.core.viewAnswers[viewName] || {}).enlarged || ({})
    // As text, so the map restyles its tiles only when it's another one, not at each answer.
    readonly property string stripesOpacity: JSON.stringify(enlarged.opacity ?? 0)

    // ---- The chart's soundings with the tide (FR-ENV-004): with the tides
    // layer on, from zoom 10, each tidal sounding is the charted depth plus the height at the time
    // shown, from the station "Tide here" names, else the nearest to the middle of the map. For
    // reading only: the look-ahead, dangers, alarms and the safety contour keep to charted depths. ----
    readonly property bool chartTideWanted: chart.tidesLayerOn && window.chartMode && chart.shown && !window.bench
                                            && map.zoomLevel >= window.tideMinZoom

    readonly property string chartTideStation: window.tide ? (window.tide.chosen || "") : ""

    function askChartTide() {
        if (!chartTideWanted) {
            chart.core.tideChartClear(viewName)
            return
        }
        // The view's box, so the answer says whether any purple depths are in it (depths_shown);
        // across the date line its longitudes go past 180 (viewCorners), as the core expects.
        const corners = chart.viewCorners()
        const lats = corners.map(c => c[0]), lons = corners.map(c => c[1])
        tideAskedAt = [map.coordinate[0], map.coordinate[1], map.zoomLevel, chart.mapBearing, map.width, map.height]
        chart.core.tideChartView(viewName, map.coordinate[0], map.coordinate[1], chartTideStation, map.zoomLevel,
                                 Math.min(...lons), Math.min(...lats), Math.max(...lons), Math.max(...lats))
    }

    // Where the tide was last asked for: [lat, lon, zoom, bearing, width, height].
    property var tideAskedAt: null

    // Whether the view has changed enough since the tide was asked for to change which depths it
    // holds: a tenth of a zoom level, a quarter of the chart's width or height, 10° of turn, or a
    // new size (a tile resized). Not each small step while following the boat, which moves the
    // map with every fix.
    function tideViewMoved() {
        if (!tideAskedAt) return true
        if (Math.abs(map.zoomLevel - tideAskedAt[2]) >= 0.1) return true
        const turned = Math.abs(((chart.mapBearing - tideAskedAt[3]) % 360 + 540) % 360 - 180)
        if (turned >= 10 || map.width !== tideAskedAt[4] || map.height !== tideAskedAt[5]) return true
        const p = chart.latLonToScreen(tideAskedAt[0], tideAskedAt[1])
        return Math.abs(p.x - map.width / 2) > map.width / 4 || Math.abs(p.y - map.height / 2) > map.height / 4
    }

    onChartTideWantedChanged: chartTideSettle.restart()

    onChartTideStationChanged: chartTideSettle.restart()

    // After a pan has stopped.
    Timer { id: chartTideSettle; interval: 400; onTriggered: chart.askChartTide() }

    // As the slider moves, four times a second at most, for the drying areas.
    Timer { id: chartTideSlide; interval: 250; onTriggered: chart.askChartTide() }

    // The timeline moved (the Chart page's, or a dashboard's timeline tile):
    // every chart follows at once, four times a second at most, not only the one on the screen to
    // use; else a dashboard's chart kept the old depths, currents and wind for up to a minute.
    Connections {
        target: window
        function onTimeOffsetChanged() {
            if (chart.chartTideWanted && !chartTideSlide.running) chartTideSlide.start()
            if (chart.currentArrowsWanted && !currentSlide.running) currentSlide.start()
            if (chart.windBarbsWanted && !windSlide.running) windSlide.start()
        }
    }

    Timer {
        running: chart.chartTideWanted
        interval: 60000
        repeat: true
        onTriggered: chart.askChartTide()
    }

    readonly property var chartTide: (chart.core.viewAnswers[viewName] || {}).chartTide || ({})

    readonly property bool labelTideOn: chartTideWanted && chartTide.height_m !== undefined && !windPlain

    // In steps of 3 cm (a tenth of a foot), so the map is redone only when something could
    // change: a real that stays the same doesn't re-run the bindings that read it.
    readonly property real areaTide: labelTideOn ? Math.round(chartTide.height_m / 0.03) * 0.03 : 0

    property real labelTide: 0

    function updateLabelTide() { if (!window.timeSliding) labelTide = areaTide }

    onAreaTideChanged: updateLabelTide()

    // The window's timeSliding changed (it's the app's, not the chart's).
    Connections { target: window; function onTimeSlidingChanged() { chart.updateLabelTide() } }

    // Style objects for the map, sources before the layers that use them. MapLibre keeps them
    // and adds them again whenever the style reloads.
    function addParameters() {
        for (const p of [windColorsA, windColorsB, windColorsLayerA, windColorsLayerB, windCoastLayer, plainCoast, plainStructures, veilSource, veilLayer, tideSource, tideDots, tideLetters,
                         currentImage0, currentImage1, currentImage2, currentImage3,
                         currentImage4, currentImage5, currentImage6, currentImage7, currentSlackImage,
                         currentArrowSource, currentMovingLayer, currentSlackLayer,
                         currentMovingFilter, currentSlackFilter, currentForwardImage, currentTrailImage,
                         currentBuildingMark, currentEasingMark, currentBuildingFilter, currentEasingFilter,
                         shipImage, shipLostImage, shipAlarmImage, beaconImage,
                         atonReal, atonVirtual, atonNorth, atonEast, atonSouth, atonWest, atonPort, atonStarboard,
                         atonDanger, atonSafe, atonSpecial,
                         markerImage0, markerImage1, markerImage2, markerImage3,
                         markerImage4, markerImage5, markerImage6, markerImage7,
                         // Both dark edges under both yellows: no dark notch where they meet.
                         trackSource, trackTailSource, trackCasing, trackTailCasing,
                         trackLayer, trackTailLayer,
                         markerSource, markerLayer,
                         aisSource, aisAtonLayer, aisGhostLayer, aisVectorLayer, aisUprightLayer, aisShipLayer, aisBeaconLayer, aisNameLayer,
                         aisAtonFilter, aisGhostFilter, aisVectorFilter, aisShipFilter, aisUprightFilter, aisBeaconFilter, aisNameFilter,
                         shipSource, boatImage, boatStaleImage,
                         cogLayer, cogMarkLayer, shipArrowLayer,
                         cogFilter, cogMarkFilter, shipArrowFilter])
            map.addStyleParameter(p)
    }
    // Restyling only applies to a chart: added when one appears, dropped when it goes.
    function restyleChart(on) {
        for (const p of [underStyle, depareStyle, underStripes, depareStripes, plainBackground, plainWorldSea, plainWorldLand, plainWorldLakes, plainNames, plainNamesInk, plainPlacesInk,
                           streamsStyle, depcntStyle, soundgStyle, depcntLabelStyle, dangersStyle,
                           overheadLabelStyle]) {
            if (on) map.addStyleParameter(p)
            else map.removeStyleParameter(p)
        }
    }

    MapLibre {
        id: map
        anchors.fill: parent
        focus: true

        style: window.styleUrl
        // [latitude, longitude]: 0, 0 until the start logic below knows better.
        coordinate: chart.startView ? [window.view[0], window.view[1]] : [0, 0]
        zoomLevel: chart.startView ? window.view[2] : window.chartMode ? 14 : chart.fallbackZoom
        // Never so far out that the world is narrower than the map (below
        // zoom 1 the continents would repeat side by side): whichever way the zoom changed (a
        // wheel, a pinch, a button, the start), it stops there.
        onZoomLevelChanged: if (zoomLevel < chart.minZoom - 1e-6) zoomLevel = chart.minZoom
    }

    // The still picture over the map while it goes plain or back (windChange). Declared here so
    // the boat and the rest drawn on the screen stay above it.
    Image {
        id: windCover
        property bool busy: false
        property var shot: null  // kept, or its picture goes
        anchors.fill: map
        opacity: 0
        visible: opacity > 0
        cache: false
    }
    // Long enough for the Pi to lay the tiles out again.
    Timer { id: windCoverHold; interval: 900; onTriggered: windCoverFade.start() }
    NumberAnimation {
        id: windCoverFade
        target: windCover
        property: "opacity"
        to: 0
        duration: 300
        onFinished: chart.windCoverDrop()
    }
    Connections {
        target: map
        function onZoomLevelChanged() { if (windCover.opacity > 0) chart.windCoverDrop() }
    }
    Connections {
        target: mapDrag
        function onActiveChanged() { if (mapDrag.active && windCover.opacity > 0) chart.windCoverDrop() }
    }

    // ---- Where the user has charts: everywhere else is under a light veil, so downloaded
    // areas stand out even zoomed out to the whole world (like
    // Navionics). The core works out the shape (charts::footprint). It fades out with the
    // world map between zoom 8 and 9, so it never dims a chart the user is navigating on. ----
    SourceParameter {
        id: veilSource
        styleId: "charts-veil"
        type: "geojson"
        property string data: chart.windPlain ? window.noShip : chart.core.chartsVeil
    }

    LayerParameter {
        id: veilLayer
        styleId: "charts-veil-fill"
        type: "fill"
        property string source: "charts-veil"
        paint: ({ "fill-color": Theme.m("#eef0f2"),
                  "fill-opacity": ["interpolate", ["linear"], ["zoom"], 8, 0.55, 9, 0] })
    }

    // Each station is its "T", unnamed, so the chart stays readable where stations are close
    // together; its card names it, beside the same "T" (FR-ENV-001).
    SourceParameter {
        id: tideSource
        styleId: "tide-stations"
        type: "geojson"
        property string data: chart.tidesLayerOn && window.tideStationsJson !== "" && !chart.windPlain
                              ? window.tideStationsJson : window.noShip
    }

    LayerParameter {
        id: tideDots
        styleId: "tide-stations-dot"
        type: "circle"
        property string source: "tide-stations"
        property real minzoom: window.tideMinZoom
        paint: ({ "circle-radius": 9,
                  "circle-color": Theme.mkeep("#0b6fa4"),
                  "circle-stroke-color": Theme.mkeep("#ffffff"),
                  "circle-stroke-width": 1.5 })
    }

    LayerParameter {
        id: tideLetters
        styleId: "tide-stations-label"
        type: "symbol"
        property string source: "tide-stations"
        property real minzoom: window.tideMinZoom
        layout: ({ "text-field": "T",
                   "text-font": ["Noto Sans Regular"],
                   "text-size": 13,
                   "text-allow-overlap": true,
                   "text-ignore-placement": true })
        paint: ({ "text-color": Theme.mkeep("#ffffff") })
    }

    // Eight lengths in steps of about half a knot, each its own image of one thickness.
    ImageParameter { id: currentImage0; styleId: "cur-0"; source: chart.chartStyles.currentIcon(window.currentInk, Theme.m("#ffffff"), "cur-0-" + Theme.chart, 70) }

    ImageParameter { id: currentImage1; styleId: "cur-1"; source: chart.chartStyles.currentIcon(window.currentInk, Theme.m("#ffffff"), "cur-1-" + Theme.chart, 90) }

    ImageParameter { id: currentImage2; styleId: "cur-2"; source: chart.chartStyles.currentIcon(window.currentInk, Theme.m("#ffffff"), "cur-2-" + Theme.chart, 110) }

    ImageParameter { id: currentImage3; styleId: "cur-3"; source: chart.chartStyles.currentIcon(window.currentInk, Theme.m("#ffffff"), "cur-3-" + Theme.chart, 130) }

    ImageParameter { id: currentImage4; styleId: "cur-4"; source: chart.chartStyles.currentIcon(window.currentInk, Theme.m("#ffffff"), "cur-4-" + Theme.chart, 154) }

    ImageParameter { id: currentImage5; styleId: "cur-5"; source: chart.chartStyles.currentIcon(window.currentInk, Theme.m("#ffffff"), "cur-5-" + Theme.chart, 178) }

    ImageParameter { id: currentImage6; styleId: "cur-6"; source: chart.chartStyles.currentIcon(window.currentInk, Theme.m("#ffffff"), "cur-6-" + Theme.chart, 200) }

    ImageParameter { id: currentImage7; styleId: "cur-7"; source: chart.chartStyles.currentIcon(window.currentInk, Theme.m("#ffffff"), "cur-7-" + Theme.chart, 220) }

    ImageParameter { id: currentSlackImage; styleId: "cur-slack"; source: chart.chartStyles.currentSlackIcon(window.currentInk, Theme.m("#ffffff"), "cur-slack-" + Theme.chart, 80) }

    SourceParameter {
        id: currentArrowSource
        styleId: "current-arrows"
        type: "geojson"
        property string data: chart.currentArrowsJson !== "" ? chart.currentArrowsJson : window.noShip
    }

    FilterParameter { id: currentMovingFilter; styleId: "current-arrows-moving"; expression: ["!=", ["get", "trend"], "slack"] }

    FilterParameter { id: currentSlackFilter; styleId: "current-arrows-slack"; expression: ["==", ["get", "trend"], "slack"] }

    LayerParameter {
        id: currentMovingLayer
        styleId: "current-arrows-moving"
        type: "symbol"
        property string source: "current-arrows"
        layout: ({
            "icon-image": ["step", ["get", "kn"], "cur-0", 0.5, "cur-1", 1, "cur-2", 1.5, "cur-3",
                           2.5, "cur-4", 3.5, "cur-5", 4.5, "cur-6", 5.5, "cur-7"],
            "icon-anchor": "center",
            "icon-rotate": ["-", ["get", "heading"], 90],
            "icon-rotation-alignment": "map",
            // The icons are drawn at 2x, shown at half size.
            "icon-size": 0.5,
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
    }

    LayerParameter {
        id: currentSlackLayer
        styleId: "current-arrows-slack"
        type: "symbol"
        property string source: "current-arrows"
        layout: ({
            "icon-image": "cur-slack",
            "icon-anchor": "center",
            "icon-rotate": ["-", ["get", "heading"], 90],
            "icon-rotation-alignment": "map",
            "icon-size": 0.5,
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
    }

    ImageParameter { id: currentForwardImage; styleId: "cur-mark-forward"; source: chart.chartStyles.currentMarkIcon(chart.currentMarkInk, "cur-mark-forward-" + Theme.chart, true) }

    ImageParameter { id: currentTrailImage; styleId: "cur-mark-back"; source: chart.chartStyles.currentMarkIcon(chart.currentMarkInk, "cur-mark-back-" + Theme.chart, false) }

    FilterParameter { id: currentBuildingFilter; styleId: "current-mark-building"; expression: ["==", ["get", "trend"], "building"] }

    FilterParameter { id: currentEasingFilter; styleId: "current-mark-easing"; expression: ["==", ["get", "trend"], "easing"] }

    LayerParameter {
        id: currentBuildingMark
        styleId: "current-mark-building"
        type: "symbol"
        property string source: "current-arrows"
        layout: chart.currentMarkLayout("cur-mark-forward", [-40, -50, -60, -70, -82, -94, -105, -115])
    }

    LayerParameter {
        id: currentEasingMark
        styleId: "current-mark-easing"
        type: "symbol"
        property string source: "current-arrows"
        layout: chart.currentMarkLayout("cur-mark-back", [-40, -50, -60, -70, -82, -94, -105, -115])
    }

    // This chart's arrows are ready (its view's answer changed): fetch them.
    readonly property int currentArrowsSeq: (chart.core.viewAnswers[viewName] || {}).currentArrowsSeq || 0
    onCurrentArrowsSeqChanged: chart.currentArrowsJson = currentArrowsSeq > 0 ? thinCurrents(chart.core.currentArrows(viewName)) : ""

    // Arrows no closer than this on the screen (at zoom 10, in a channel with
    // many stations, they'd pile into a tangle). Where several would touch, the strongest current
    // is kept, slack last; tapping the water still finds the station under the finger.
    readonly property real currentSpacing: 34
    function thinCurrents(json) { return CurrentArrows.thin(json, map.zoomLevel, currentSpacing) }

    // After a pan has stopped; and as the slider moves, four times a second at most.
    Timer { id: currentSettle; interval: 400; onTriggered: chart.askCurrentArrows() }

    Timer { id: currentSlide; interval: 250; onTriggered: chart.askCurrentArrows() }

    Timer {
        running: chart.currentArrowsWanted
        interval: 60000
        repeat: true
        onTriggered: chart.askCurrentArrows()
    }

    Component {
        id: windHider
        LayerParameter {
            layout: ({ "visibility": chart.windPlain ? "none" : "visible" })
        }
    }

    // The world map's shore over the colors, zoomed out where the chart's own isn't drawn.
    LayerParameter {
        id: windCoastLayer
        styleId: "wind-coast"
        type: "line"
        layout: ({ "visibility": chart.windPlain ? "visible" : "none" })
        paint: chart.plainShore
    }

    // Over the colors the shore is black, thinner zoomed out, or narrow inlets close up. Otherwise
    // as the chart's style has it (core/enc/src/style.rs).
    readonly property var plainShore: ({ "line-color": Theme.m("#000000"),
                                         "line-width": ["interpolate", ["linear"], ["zoom"], 5, 0.75, 9, 1.5] })
    LayerParameter {
        id: plainCoast
        styleId: "coalne"
        type: "line"
        paint: chart.windPlain ? chart.plainShore : ({ "line-color": Theme.m("#4d4031"), "line-width": 1.2 })
    }
    LayerParameter {
        id: plainStructures
        styleId: "structures-edge"
        type: "line"
        paint: chart.windPlain ? chart.plainShore
                               : ({ "line-color": Theme.m("#4d4031"),
                                    "line-width": ["case", ["==", ["geometry-type"], "Polygon"], 1, 2] })
    }

    Instantiator {
        id: windImages
        active: chart.windLayerOn || chart.windImagesWanted
        model: 42
        delegate: ImageParameter {
            required property int index
            readonly property int knots: (index % 21) * 5
            readonly property bool south: index >= 21
            readonly property string barbName: "barb-" + knots + (south ? "-s" : "")
            styleId: barbName
            source: chart.chartStyles.windBarbIcon(Theme.m("#1b1f24"), Theme.m("#ffffff"),
                                             barbName + "-" + Theme.chart, knots, south)
        }
        onObjectAdded: (index, object) => {
            map.addStyleParameter(object)
            if (windImages.count === 42 && !chart.windLayersAdded) {
                chart.windLayersAdded = true
                map.addStyleParameter(windArrowImage)
                map.addStyleParameter(windSource)
                map.addStyleParameter(windLayer)
                map.addStyleParameter(windArrowLayer)
                map.addStyleParameter(windBarbFilter)
                map.addStyleParameter(windArrowFilter)
                windSettle.restart()
            }
        }
    }

    SourceParameter {
        id: windSource
        styleId: "wind-barbs"
        type: "geojson"
        // Hidden: kept until the chart under the cover picture goes back (windPlain), else they
        // went before the picture, which still had them, came over.
        property string data: (chart.windBarbsWanted || chart.windPlain) && chart.windBarbsJson !== "" && !chart.windBarbsSquashed && !chart.windHeld
                              ? chart.windBarbsJson : window.noShip
    }

    LayerParameter {
        id: windLayer
        styleId: "wind-barbs"
        type: "symbol"
        property string source: "wind-barbs"
        layout: ({
            "icon-image": ["concat", "barb-", ["to-string", ["get", "b"]], ["case", ["get", "s"], "-s", ""]],
            "icon-anchor": "center",
            "icon-rotate": ["get", "from"],
            "icon-rotation-alignment": "map",
            // Drawn at 2x; a little over half size, so the feathers can be counted.
            "icon-size": 0.6,
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
    }

    // The colors' way of showing the direction: an arrow the way the wind blows, on the barbs'
    // points. The style picks barbs or arrows by filter (a layer's look can't be changed once
    // it's on the map, but its filter can).
    ImageParameter {
        id: windArrowImage
        styleId: "wind-arrow"
        source: chart.chartStyles.windArrowIcon(Theme.m("#1b1f24"), Theme.m("#ffffff"), "wind-arrow-" + Theme.chart)
    }

    LayerParameter {
        id: windArrowLayer
        styleId: "wind-arrows"
        type: "symbol"
        property string source: "wind-barbs"
        layout: ({
            "icon-image": "wind-arrow",
            "icon-anchor": "center",
            "icon-rotate": ["+", ["get", "from"], 180],
            "icon-rotation-alignment": "map",
            "icon-size": 0.5,
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
    }

    FilterParameter { id: windBarbFilter; styleId: "wind-barbs"; expression: chart.windStyle === "colors_barbs" || chart.windStyle === "barbs" ? ["has", "b"] : chart.windNone }

    FilterParameter { id: windArrowFilter; styleId: "wind-arrows"; expression: chart.windStyle === "colors" ? ["has", "b"] : chart.windNone }

    // ---- The color shading (FR-ENV-003): the speed over the box the barbs
    // are for, as a see-through picture the core's speeds are colored into (ChartStyles::
    // windColors), on the chart style's own sources and layers, under the chart's shore. Two,
    // taking turns (else after a pan the colors jump back and forth): MapLibre
    // moves a picture to its new place at once but loads the new picture in the background, so
    // for a moment the old one showed at the new place. The new one loads into the one not
    // shown, which is shown (and the other hidden) once it has had time to load. Until then the
    // old one stays where it belongs. A clear picture when off. ----
    component WindColorsSource: SourceParameter {
        type: "image"
        property string url: chart.chartStyles.windColorsNone()
        property var coordinates: [[-180, 85], [180, 85], [180, -85], [-180, -85]]
    }

    WindColorsSource { id: windColorsA; styleId: "wind-colors-a" }

    WindColorsSource { id: windColorsB; styleId: "wind-colors-b" }

    LayerParameter {
        id: windColorsLayerA
        styleId: "wind-colors-a"
        type: "raster"
        paint: ({ "raster-opacity": chart.windColorsShown === 0 && chart.windPlain ? 1 : 0 })
    }

    LayerParameter {
        id: windColorsLayerB
        styleId: "wind-colors-b"
        type: "raster"
        paint: ({ "raster-opacity": chart.windColorsShown === 1 && chart.windPlain ? 1 : 0 })
    }

    // Long enough to read a picture from the disk, on the Pi too.
    Timer {
        id: windColorsSwap
        interval: 400
        property int next: 0
        onTriggered: {
            chart.windColorsShown = next
            if (chart.windColorsWanted) chart.windColorsReady = true
        }
    }
    // As long, for a picture loaded in place.
    Timer {
        id: windReadyWait
        interval: 400
        onTriggered: if (chart.windColorsWanted) chart.windColorsReady = true
    }

    Connections {
        target: Theme
        function onChartChanged() { chart.showWindColors() }
    }

    // This chart's barbs are ready: fetch them, and the speeds for the colors.
    readonly property int windBarbsSeq: (chart.core.viewAnswers[viewName] || {}).windBarbsSeq || 0
    onWindBarbsSeqChanged: {
        chart.windBarbsJson = windBarbsSeq > 0 ? chart.core.windBarbs(viewName) : ""
        chart.windBarbsZoom = chart.windAskedZoom
        chart.windSpeedsNow = windBarbsSeq > 0 ? chart.core.windSpeeds(viewName) : null
        chart.showWindColors()
    }

    Timer { id: windSettle; interval: 400; onTriggered: chart.askWindBarbs() }

    Timer { id: windSlide; interval: 250; onTriggered: chart.askWindBarbs() }

    Timer {
        running: chart.windBarbsWanted
        interval: 60000
        repeat: true
        onTriggered: chart.askWindBarbs()
    }

    ImageParameter { id: atonReal; styleId: "ais-aton-real"; source: chart.chartStyles.atonIcon("real", chart.atonInk, Theme.m("#ffffff"), "ais-aton-real-" + Theme.chart) }

    ImageParameter { id: atonVirtual; styleId: "ais-aton-virtual"; source: chart.chartStyles.atonIcon("virtual", chart.atonInk, Theme.m("#ffffff"), "ais-aton-virtual-" + Theme.chart) }

    ImageParameter { id: atonNorth; styleId: "ais-aton-north"; source: chart.chartStyles.atonIcon("north", chart.atonInk, Theme.m("#ffffff"), "ais-aton-north-" + Theme.chart) }

    ImageParameter { id: atonEast; styleId: "ais-aton-east"; source: chart.chartStyles.atonIcon("east", chart.atonInk, Theme.m("#ffffff"), "ais-aton-east-" + Theme.chart) }

    ImageParameter { id: atonSouth; styleId: "ais-aton-south"; source: chart.chartStyles.atonIcon("south", chart.atonInk, Theme.m("#ffffff"), "ais-aton-south-" + Theme.chart) }

    ImageParameter { id: atonWest; styleId: "ais-aton-west"; source: chart.chartStyles.atonIcon("west", chart.atonInk, Theme.m("#ffffff"), "ais-aton-west-" + Theme.chart) }

    ImageParameter { id: atonPort; styleId: "ais-aton-port"; source: chart.chartStyles.atonIcon("port", chart.atonInk, Theme.m("#ffffff"), "ais-aton-port-" + Theme.chart) }

    ImageParameter { id: atonStarboard; styleId: "ais-aton-starboard"; source: chart.chartStyles.atonIcon("starboard", chart.atonInk, Theme.m("#ffffff"), "ais-aton-starboard-" + Theme.chart) }

    ImageParameter { id: atonDanger; styleId: "ais-aton-danger"; source: chart.chartStyles.atonIcon("danger", chart.atonInk, Theme.m("#ffffff"), "ais-aton-danger-" + Theme.chart) }

    ImageParameter { id: atonSafe; styleId: "ais-aton-safe"; source: chart.chartStyles.atonIcon("safe", chart.atonInk, Theme.m("#ffffff"), "ais-aton-safe-" + Theme.chart) }

    ImageParameter { id: atonSpecial; styleId: "ais-aton-special"; source: chart.chartStyles.atonIcon("special", chart.atonInk, Theme.m("#ffffff"), "ais-aton-special-" + Theme.chart) }

    FilterParameter { id: aisAtonFilter; styleId: "ais-aton"; expression: ["all", ["==", ["get", "part"], "ship"], ["!=", ["get", "aton"], ""]] }

    LayerParameter {
        id: aisAtonLayer
        styleId: "ais-aton"
        type: "symbol"
        property string source: "ais"
        layout: ({
            "icon-image": ["concat", "ais-aton-", ["get", "aton"]],
            "icon-size": 0.5,
            "icon-rotation-alignment": "viewport",
            "icon-allow-overlap": true,
            "icon-ignore-placement": true,
            "text-field": ["case", ["get", "virtual"], "V-AIS", ""],
            "text-font": ["Noto Sans Regular"],
            "text-size": 11,
            "text-anchor": "left",
            "text-offset": [1.5, 0],
            "text-allow-overlap": true
        })
        paint: ({ "text-color": chart.atonInk, "text-halo-color": Theme.m("#ffffff"), "text-halo-width": 1.5 })
    }

    ImageParameter { id: shipImage; styleId: "ais-ship"; source: chart.chartStyles.shipIcon(window.shipInk, Theme.m("#ffffff"), "ais-ship-" + Theme.chart, false) }

    ImageParameter { id: shipLostImage; styleId: "ais-ship-lost"; source: chart.chartStyles.shipIcon(window.shipLostInk, Theme.m("#ffffff"), "ais-ship-lost-" + Theme.chart, true) }

    ImageParameter { id: shipAlarmImage; styleId: "ais-ship-alarm"; source: chart.chartStyles.shipIcon(window.shipAlarmInk, Theme.m("#ffffff"), "ais-ship-alarm-" + Theme.chart, false) }

    ImageParameter { id: beaconImage; styleId: "ais-beacon"; source: chart.chartStyles.beaconIcon(window.shipAlarmInk, Theme.m("#ffffff"), "ais-beacon-" + Theme.chart) }

    SourceParameter {
        id: aisSource
        styleId: "ais"
        type: "geojson"
        property string data: chart.shipsLayerOn ? chart.core.ships : window.noShip
    }

    FilterParameter { id: aisVectorFilter; styleId: "ais-vector-line"; expression: ["==", ["get", "part"], "vector"] }

    FilterParameter { id: aisShipFilter; styleId: "ais-ship-symbol"; expression: ["all", ["==", ["get", "part"], "ship"], chart.notBeacon, [">=", ["get", "deg"], 0], chart.shipShownAtZoom] }

    FilterParameter { id: aisUprightFilter; styleId: "ais-ship-upright"; expression: ["all", ["==", ["get", "part"], "ship"], chart.notBeacon, ["<", ["get", "deg"], 0], chart.shipShownAtZoom] }

    FilterParameter { id: aisBeaconFilter; styleId: "ais-beacon"; expression: ["all", ["==", ["get", "part"], "ship"], ["!=", ["get", "beacon"], ""]] }

    FilterParameter { id: aisGhostFilter; styleId: "ais-ghost"; expression: ["==", ["get", "part"], "ghost"] }

    // With the timeline ahead of now (FR-UI-013): each moving ship's ghost
    // where it will be at the time shown, faded as our boat's ghost is, so a close pass can be
    // seen by moving the time to it.
    LayerParameter {
        id: aisGhostLayer
        styleId: "ais-ghost"
        type: "symbol"
        property string source: "ais"
        layout: ({
            "icon-image": ["case", chart.notAlarming, "ais-ship", "ais-ship-alarm"],
            "icon-size": 0.55,
            "icon-rotate": ["get", "deg"],
            "icon-rotation-alignment": "map",
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
        paint: ({ "icon-opacity": 0.5 })
    }

    FilterParameter { id: aisNameFilter; styleId: "ais-ship-name"; expression: ["==", ["get", "part"], "ship"] }

    LayerParameter {
        id: aisVectorLayer
        styleId: "ais-vector-line"
        type: "line"
        property string source: "ais"
        paint: ({ "line-color": ["case", chart.notAlarming, window.shipInk, window.shipAlarmInk],
                  "line-width": ["case", chart.notAlarming, 2, 3], "line-dasharray": [3, 2] })
    }

    // No heading, and no course worth showing: the triangle upright on the screen, as ECDIS
    // draws it (IEC 62288), not turned to a direction it doesn't have. (A dot was mistaken for
    // the chart's piles and posts at the docks.)
    LayerParameter {
        id: aisUprightLayer
        styleId: "ais-ship-upright"
        type: "symbol"
        property string source: "ais"
        layout: ({
            "icon-image": chart.shipIconImage,
            "icon-size": chart.shipIconSize,
            "icon-rotation-alignment": "viewport",
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
    }

    LayerParameter {
        id: aisShipLayer
        styleId: "ais-ship-symbol"
        type: "symbol"
        property string source: "ais"
        layout: ({
            "icon-image": chart.shipIconImage,
            // Drawn at 2x: from zoom 10 about 35 px long moving, 25 still, 45 passing close;
            // smaller zoomed out (Main.qml shipIconSize).
            "icon-size": chart.shipIconSize,
            "icon-rotate": ["get", "deg"],
            "icon-rotation-alignment": "map",
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
    }

    LayerParameter {
        id: aisBeaconLayer
        styleId: "ais-beacon"
        type: "symbol"
        property string source: "ais"
        layout: ({
            "icon-image": "ais-beacon",
            "icon-size": 0.6,
            "icon-rotation-alignment": "viewport",
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
    }

    LayerParameter {
        id: aisNameLayer
        styleId: "ais-ship-name"
        type: "symbol"
        property string source: "ais"
        // Moving ships named from zoom 11, still ones from 14 (ADR-0008 §6). An aid's name goes
        // under it, as "V-AIS" is beside it.
        layout: ({
            "text-field": ["step", ["zoom"], "", 11, ["case", ["get", "still"], "", ["get", "name"]], 14, ["get", "name"]],
            "text-font": ["Noto Sans Regular"],
            "text-size": 12,
            "text-anchor": ["case", ["==", ["get", "aton"], ""], "left", "top"],
            "text-offset": ["case", ["==", ["get", "aton"], ""], ["literal", [1.1, 0]], ["literal", [0, 1.3]]],
            "text-optional": true
        })
        paint: ({ "text-color": Theme.m("#24313d"),
                  "text-halo-color": Theme.m("#ffffff"),
                  "text-halo-width": 1.5 })
    }

    ImageParameter { id: markerImage0; styleId: "marker-marker"; source: window.markerIcons["marker"] }

    ImageParameter { id: markerImage1; styleId: "marker-fish"; source: window.markerIcons["fish"] }

    ImageParameter { id: markerImage2; styleId: "marker-crab_pot"; source: window.markerIcons["crab_pot"] }

    ImageParameter { id: markerImage3; styleId: "marker-rock"; source: window.markerIcons["rock"] }

    ImageParameter { id: markerImage4; styleId: "marker-obstruction"; source: window.markerIcons["obstruction"] }

    ImageParameter { id: markerImage5; styleId: "marker-anchorage"; source: window.markerIcons["anchorage"] }

    ImageParameter { id: markerImage6; styleId: "marker-favorite"; source: window.markerIcons["favorite"] }

    ImageParameter { id: markerImage7; styleId: "marker-dive"; source: window.markerIcons["dive"] }

    Connections {
        target: chart.core
        function onTracksChanged() {
            if (chart.core.tracksVersion === window.tracksVersionSeen) return
            window.tracksVersionSeen = chart.core.tracksVersion
            window.tracksData = chart.core.tracksJson()
        }
    }

    SourceParameter {
        id: trackSource
        styleId: "tracks"
        type: "geojson"
        property string data: window.tracksData
    }

    // Yellow on a dark edge, so it shows on the pale land as well as the water.
    LayerParameter {
        id: trackCasing
        styleId: "tracks-casing"
        type: "line"
        property string source: "tracks"
        layout: ({ "line-join": "round", "line-cap": "round" })
        paint: ({ "line-color": Theme.mkeep("#713f12"), "line-width": 5, "line-opacity": 0.7 })
    }

    LayerParameter {
        id: trackLayer
        styleId: "tracks-line"
        type: "line"
        property string source: "tracks"
        layout: ({ "line-join": "round", "line-cap": "round" })
        paint: ({ "line-color": Theme.mkeep("#facc15"), "line-width": 3 })
    }

    SourceParameter {
        id: trackTailSource
        styleId: "track-tail"
        type: "geojson"
        property string data: window.trackTailData
    }

    LayerParameter {
        id: trackTailCasing
        styleId: "track-tail-casing"
        type: "line"
        property string source: "track-tail"
        layout: ({ "line-join": "round", "line-cap": "round" })
        paint: trackCasing.paint
    }

    LayerParameter {
        id: trackTailLayer
        styleId: "track-tail-line"
        type: "line"
        property string source: "track-tail"
        layout: ({ "line-join": "round", "line-cap": "round" })
        paint: trackLayer.paint
    }

    SourceParameter {
        id: markerSource
        styleId: "markers"
        type: "geojson"
        // Those cleared from the chart are kept, not drawn.
        property string data: JSON.stringify({ "type": "FeatureCollection", "features": chart.core.markers
            .filter(m => m.shown !== false).map(m => (
            { "type": "Feature", "properties": { "icon": m.icon || "marker" },
              "geometry": { "type": "Point", "coordinates": [m.lon, m.lat] } })) })
    }

    LayerParameter {
        id: markerLayer
        styleId: "markers-icon"
        type: "symbol"
        property string source: "markers"
        property real minzoom: window.markerMinZoom
        layout: ({
            "icon-image": ["concat", "marker-", ["get", "icon"]],
            "icon-size": 0.55,
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        })
    }

    // ---- Own-ship, drawn by MapLibre itself as GeoJSON layers (one renderer, one
    // projection: docs/03-architecture.md). The core supplies the positions; changing a
    // source's `data` makes MapLibre redraw. ----
    // One source for all of it (each update is a re-tile and a frame); each layer draws its
    // "part" of it, picked by a filter.
    SourceParameter {
        id: shipSource
        styleId: "ownship"
        type: "geojson"
        // Empty while following: own-ship is drawn on the screen then (shipOverlay).
        property string data: chart.shipOnScreen ? window.noShip : chart.core.ownShip
    }

    FilterParameter { id: cogFilter; styleId: "ownship-cog-line"; expression: ["==", ["get", "part"], "cog"] }

    FilterParameter { id: cogMarkFilter; styleId: "ownship-cog-mark-dot"; expression: ["==", ["get", "part"], "mark"] }

    FilterParameter { id: shipArrowFilter; styleId: "ownship-arrow-symbol"; expression: ["==", ["get", "part"], "boat"] }

    ImageParameter {
        id: boatImage
        styleId: "ownship-arrow"
        source: window.boatIcon
    }

    ImageParameter {
        id: boatStaleImage
        styleId: "ownship-arrow-stale"
        source: window.boatIconStale
    }

    // Course over ground (FR-NAV-002): dashed, to the edge of the screen, so it shows which
    // point ahead the boat will actually reach, current and leeway included.
    LayerParameter {
        id: cogLayer
        styleId: "ownship-cog-line"
        type: "line"
        property string source: "ownship"
        // Solid red (as Navionics): it must stand out from the chart's own
        // dashed lines (cables, area limits, routes).
        paint: ({ "line-color": Theme.mkeep("#e0201b"), "line-width": 3 })
    }

    // Where the boat will be in 6 minutes: a dot on the course line. Its distance from the
    // boat shows the speed, which a line to the edge of the screen no longer does.
    LayerParameter {
        id: cogMarkLayer
        styleId: "ownship-cog-mark-dot"
        type: "circle"
        property string source: "ownship"
        // Subtle: solid, in the line's colour, a quarter of the arrow's size
        // (the arrow is 32 px, so 8 px across). To become a display setting.
        // Solid red, a little wider than the line so it shows on it.
        paint: ({ "circle-radius": 5.5, "circle-color": Theme.mkeep("#e0201b") })
    }

    // The boat: an arrowhead turned to the heading (the arrow shows the
    // heading, the line shows the course; no separate heading line). Grey when the
    // position is stale (FR-DAT-005); faded when the direction is only the last known course,
    // or pointing north with none known yet: one symbol for the boat.
    LayerParameter {
        id: shipArrowLayer
        styleId: "ownship-arrow-symbol"
        type: "symbol"
        property string source: "ownship"
        layout: {
            "icon-image": ["case", ["get", "stale"], "ownship-arrow-stale", "ownship-arrow"],
            "icon-size": 0.5,
            "icon-rotate": ["get", "deg"],
            "icon-rotation-alignment": "map",
            "icon-allow-overlap": true,
            "icon-ignore-placement": true
        }
        paint: {
            "icon-opacity": ["case", ["get", "uncertain"], 0.55, 1]
        }
    }

    // ---- Chart restyling. A LayerParameter whose styleId names a layer that is already in
    // the style doesn't add a layer: MapLibre just applies its paint and layout properties to
    // the existing one. These bindings re-run whenever the depth settings or the tide change, so
    // the chart is restyled in place: no new tiles, no reload.
    // The looks are the core's (chartcore::looks::depth_restyle, shared with Android). Paint
    // (colours) follows the tide now; layout (the numbers) follows labelTide, which waits while
    // the time slider moves, so the labels aren't placed again at every step. ----
    readonly property var areaLooks: chart.chartStyles.depthLooks(window.chartContours, window.depthUnit,
        window.safetyDepth, labelTideOn, areaTide, Theme.chart)
    readonly property var labelLooks: chart.chartStyles.depthLooks(window.chartContours, window.depthUnit,
        window.safetyDepth, labelTideOn, labelTide, Theme.chart)
    function looks(set, layer, part) { return ((set[layer] || {})[part]) || ({}) }

    LayerParameter {
        id: depareStyle
        styleId: "depare"
        type: "fill"
        property string source: "enc"
        // Land is in this layer too, flagged "land" (the chart's style).
        paint: chart.windPlain ? ({ "fill-color": ["case", ["has", "land"], chart.plainLand, chart.plainWater],
                                    // No edge: a coarser chart's land would show its own through a
                                    // finer one's water, faintly.
                                    "fill-outline-color": "rgba(0, 0, 0, 0)" })
                               : chart.looks(chart.areaLooks, "depare", "paint")
    }

    // The same for what fills the gaps between charts, which has land in it too.
    LayerParameter {
        id: underStyle
        styleId: "under"
        type: "fill"
        property string source: "enc"
        paint: chart.windPlain ? ({ "fill-color": ["case", ["has", "land"], chart.plainLand, chart.plainWater] })
                               : chart.looks(chart.areaLooks, "under", "paint")
    }

    LayerParameter {
        id: underStripes
        styleId: "under-enlarged"
        type: "fill"
        property string source: "enc"
        paint: ({ "fill-opacity": JSON.parse(chart.stripesOpacity) })
    }

    LayerParameter {
        id: depareStripes
        styleId: "depare-enlarged"
        type: "fill"
        property string source: "enc"
        paint: ({ "fill-opacity": JSON.parse(chart.stripesOpacity) })
    }

    // Water too narrow for its area to show, a line. Under the wind it's the shore's: over the
    // wind's colors, so its own color would show unblended.
    LayerParameter {
        id: streamsStyle
        styleId: "streams"
        type: "line"
        property string source: "enc"
        paint: chart.windPlain ? chart.plainShore : chart.looks(chart.areaLooks, "streams", "paint")
    }

    FilterParameter {
        id: plainNames
        styleId: "names"
        expression: chart.windPlain ? ["all", chart.namesShown, ["match", ["get", "kind"], ["town", "land"], true, false]]
                                     : chart.namesShown
    }

    // Over the colors: dark with a white edge, the towns bold. Otherwise as the styles have them
    // (core/enc/src/style.rs, names; chart_styles.cpp, addWorldMap); the sizes are the chart
    // style's in both.
    LayerParameter {
        id: plainNamesInk
        styleId: "names"
        type: "symbol"
        paint: ({ "text-color": chart.windPlain ? Theme.m("#1b1f24")
                                : ["match", ["get", "kind"], "sea", Theme.m("#2f5f8a"), "land", Theme.m("#6b5532"), Theme.m("#2b2f33")],
                  "text-halo-color": Theme.m("#ffffff"),
                  "text-halo-width": chart.windPlain ? 2.4 : 1.2 })
        layout: chart.windPlain
            ? ({ "text-font": ["match", ["get", "kind"], "town", ["literal", ["Noto Sans Bold"]], ["literal", ["Noto Sans Italic"]]] })
            : ({ "text-font": ["match", ["get", "kind"], "town", ["literal", ["Noto Sans Regular"]],
                               "landmark", ["case", ["get", "conspicuous"], ["literal", ["Noto Sans Bold"]], ["literal", ["Noto Sans Regular"]]],
                               ["literal", ["Noto Sans Italic"]]] })
    }

    LayerParameter {
        id: plainPlacesInk
        styleId: "world-places"
        type: "symbol"
        paint: ({ "text-color": chart.windPlain ? Theme.m("#1b1f24") : Theme.m("#4f4637"),
                  "text-halo-color": chart.windPlain ? Theme.m("#ffffff") : Theme.m("#f4f1ea"),
                  "text-halo-width": chart.windPlain ? 2.4 : 1.5 })
        layout: ({ "text-size": chart.windPlain ? 15 : 12,
                   "text-font": [chart.windPlain ? "Noto Sans Bold" : "Noto Sans Regular"] })
    }

    LayerParameter {
        id: plainBackground
        styleId: "background"
        type: "background"
        paint: ({ "background-color": chart.windPlain ? chart.plainWater : Theme.m("#d3d6d9") })
    }

    LayerParameter {
        id: plainWorldSea
        styleId: "world-sea"
        type: "background"
        paint: ({ "background-color": chart.windPlain ? chart.plainWater : Theme.m("#a6cbe6"),
                  "background-opacity": chart.windPlain ? 1 : chart.worldFade })
    }

    LayerParameter {
        id: plainWorldLand
        styleId: "world-land"
        type: "fill"
        property string source: "world-land"
        paint: ({ "fill-color": chart.windPlain ? chart.plainLand : Theme.m("#efe2bf"),
                  "fill-outline-color": chart.windPlain ? chart.plainLand : Theme.m("#b8a77c"),
                  "fill-opacity": chart.windPlain ? 1 : chart.worldFade })
    }

    LayerParameter {
        id: plainWorldLakes
        styleId: "world-lakes"
        type: "fill"
        property string source: "world-lakes"
        paint: ({ "fill-color": chart.windPlain ? chart.plainWater : Theme.m("#a6cbe6"),
                  "fill-outline-color": chart.windPlain ? chart.plainWater : Theme.m("#b8a77c"),
                  "fill-opacity": chart.windPlain ? 1 : chart.worldFade })
    }

    LayerParameter {
        id: depcntStyle
        styleId: "depcnt"
        type: "line"
        property string source: "enc"
        paint: chart.looks(chart.areaLooks, "depcnt", "paint")
    }

    // With the tide (FR-ENV-004): purple italics, so they can't be taken for charted numbers.
    LayerParameter {
        id: soundgStyle
        styleId: "soundg"
        type: "symbol"
        property string source: "enc"
        paint: chart.looks(chart.areaLooks, "soundg", "paint")
        layout: chart.looks(chart.labelLooks, "soundg", "layout")
    }

    // Dangers as their ECDIS symbols, isolated by the safety contour, depths in the unit.
    LayerParameter {
        id: dangersStyle
        styleId: "dangers"
        type: "symbol"
        property string source: "enc"
        layout: chart.looks(chart.labelLooks, "dangers", "layout")
    }

    // Contour labels in the chosen unit (the contours themselves stay where the chart has them).
    LayerParameter {
        id: depcntLabelStyle
        styleId: "depcnt-label"
        type: "symbol"
        property string source: "enc"
        layout: chart.looks(chart.labelLooks, "depcnt-label", "layout")
    }

    // Clearances under bridges, cables and pipes, saying whose ("Bridge clearance 75 ft").
    LayerParameter {
        id: overheadLabelStyle
        styleId: "overhead-label"
        type: "symbol"
        property string source: "enc"
        layout: chart.looks(chart.labelLooks, "overhead-label", "layout")
    }

    // ---- What each chart has over its map: touch, what's drawn at map positions, and the
    // map buttons (docs/10 §10.12). Panels and dialogs stay the window's, one for the app. ----

    // ---- Touch on the map. Only while the map is the page (the chart, or the chart
    // manager, which is used from the map): another page drawn over it (Settings) doesn't
    // stop touches reaching these, and a DragHandler takes a drag over from the page's own
    // scrolling, so Settings couldn't be scrolled, its drags panning the hidden map. And
    // not where the chart manager's list is over the map: handlers only take touches inside
    // their item, so this one stops where the list starts. ----
    Item {
        id: mapTouch
        // Over the map exactly (declared right after it: above it, under what's drawn on it).
        x: 0
        y: 0
        readonly property rect listArea: window.chartsItem.listRect
        readonly property bool listAtRight: listArea.width > 0 && listArea.x > 0
        readonly property bool listAtBottom: listArea.width > 0 && listArea.x <= 0
        enabled: (chart.shown || chart.onChartsPage) && !chart.backdrop
        width: listAtRight ? listArea.x : map.width
        height: listAtBottom ? listArea.y : map.height
        // Nor under the tapped spot's panel: its list's drags panned the map and the wheel
        // zoomed it while the list scrolled. Handlers only take what their
        // item contains(), and a mask decides that (like a shape's hit test in Compose).
        containmentMask: QtObject {
            function contains(point: point): bool {
                if (point.x < 0 || point.y < 0 || point.x > mapTouch.width || point.y > mapTouch.height)
                    return false
                // The same for the ship card, which takes the panel's place.
                for (const card of [window.explainPanelItem, window.watchListItem]) {
                    if (card.visible && card.contains(mapTouch.mapToItem(card, point))) return false
                }
                return true
            }
        }

        // Pans by the finger's step since the last one, in the map's own coordinates (so a
        // turned picture, the F10R, needs nothing more). Qt's `translation` counts from where
        // the finger first came down: lifting one finger of a pinch handed the other to
        // this handler, and the map leapt by everything that finger had moved during the
        // pinch; a few pinches and it was in northern Canada.
        DragHandler {
            id: mapDrag
            target: null
            // Takes a finger from items only, never from another handler: a waypoint's or a
            // "+"'s drag (a DragHandler too, but each its own QML type, so "a different type" to
            // Qt) and this took the finger from each other at every move, the map moved, and
            // each time a "+" let go it added a waypoint.
            grabPermissions: PointerHandler.CanTakeOverFromItems | PointerHandler.ApprovesTakeOverByAnything
            property point last
            // Looking around: the course is drawn as read again.
            onActiveChanged: {
                chart.routeLog("map pan active=" + active)
                if (active) { chart.following = false; chart.mobFit = false; chart.movedFrom = null; chart.coverChecked = true; last = centroid.position }
            }
            onCentroidChanged: {
                if (!active) return
                const p = centroid.position
                map.pan(Qt.point(p.x - last.x, p.y - last.y))
                last = p
            }
        }
        // Zoom around the fingers or the pointer; but while following the boat, around the
        // boat (the middle of the map), as plotters do. Zooming around another point slid
        // the map off the boat, then the next position pulled it back, and course up's line,
        // drawn from the middle, showed in the wrong place meanwhile.
        PinchHandler {
            id: pinch
            target: null
            onScaleChanged: (delta) => map.scale(delta, chart.zoomCentre(pinch.centroid.position))
            // A pinch over a route drag ends it: no dragged waypoint or "+" left drawn where the
            // finger was (a stuck one would join two waypoints to nowhere).
            onActiveChanged: {
                chart.routeLog("pinch active=" + active)
                if (!active) chart.lastPinchEnd = Date.now()
                if (active) { chart.mobFit = false; routeLayer.dragKind = ""; routeLayer.dragIndex = -1 }
            }
        }
        WheelHandler {
            id: wheel
            // Any device: Qt's Wayland plugin gives a mouse wheel's events to a "touchpad" (finger)
            // device, and with the default devices this handler declined them (Pi desktop).
            acceptedDevices: PointerDevice.AllDevices
            acceptedPointerTypes: PointerDevice.AllPointerTypes
            onWheel: (event) => {
                chart.mobFit = false
                map.scale(Math.pow(2.0, event.angleDelta.y / 120), chart.zoomCentre(wheel.point.position))
            }
        }
        // Tap a symbol to have it explained (FR-CHT-009). A drag isn't a tap: TapHandler lets
        // go once the finger moves past the drag threshold.
        TapHandler {
            enabled: chart.active && !window.bench && chart.showInfoCard
            // With the wind's list open, a tap on the map only closes it.
            onTapped: (eventPoint) => {
                if (window.windStyleOpen) {
                    window.windStyleOpen = false
                    return
                }
                window.explainAt(eventPoint.position)
            }
        }
    }

    // A dashed line from the tapped spot to the station it's the tide of, for how far that is
    // (NOAA gives no reach, so no area is drawn).
    Item {
        id: tideLine
        anchors.fill: parent
        visible: chart.active && !!window.tideStation && !window.bench
        clip: true
        readonly property point from: window.tapAt ? chart.latLonToScreen(window.tapAt[0], window.tapAt[1]) : Qt.point(0, 0)
        readonly property point to: window.tideStation ? chart.latLonToScreen(window.tideStation.lat, window.tideStation.lon) : Qt.point(0, 0)
        Shape {
            anchors.fill: parent
            ShapePath {
                strokeColor: Theme.mkeep("#0b6fa4")
                strokeWidth: 2
                strokeStyle: ShapePath.DashLine
                dashPattern: [4, 3]
                fillColor: "transparent"
                PathPolyline { path: [tideLine.from, tideLine.to] }
            }
        }
        Rectangle {
            x: tideLine.to.x - width / 2
            y: tideLine.to.y - height / 2
            width: 22; height: 22; radius: 11
            color: Theme.mkeep("#0b6fa4")
            border.color: Theme.mkeep("#ffffff")
            border.width: 2
            Text { anchors.centerIn: parent; text: "T"; font.pixelSize: 13; font.bold: true; color: Theme.mkeep("#ffffff") }
        }
    }

    // Somebody overboard (FR-NAV-010): a dashed line from the boat to the mark, and a life ring
    // there, on every chart. The mark stays put: how they drift isn't guessed at.
    Item {
        id: mobLine
        anchors.fill: parent
        readonly property bool placed: !!window.mob && typeof window.mob.lat === "number"
        visible: chart.overlaysShown && placed && !window.bench
        clip: true
        // From the boat as it's drawn, the short way round.
        readonly property real boatLon: chart.core.hasPosition ? M.lonNear(chart.core.longitude, map.coordinate[1]) : map.coordinate[1]
        readonly property point to: placed ? chart.latLonToScreen(window.mob.lat, M.lonNear(window.mob.lon, boatLon)) : Qt.point(0, 0)
        Repeater {
            model: [{ "ink": Theme.mkeep("#ffffff"), "wide": 6, "dashed": false }, { "ink": Theme.mkeep("#d3261b"), "wide": 3.5, "dashed": true }]
            Shape {
                required property var modelData
                anchors.fill: parent
                visible: chart.core.hasPosition
                ShapePath {
                    strokeColor: modelData.ink
                    strokeWidth: modelData.wide
                    strokeStyle: modelData.dashed ? ShapePath.DashLine : ShapePath.SolidLine
                    dashPattern: [3, 2]
                    capStyle: ShapePath.FlatCap
                    fillColor: "transparent"
                    PathPolyline { path: [chart.boatScreenPoint, mobLine.to] }
                }
            }
        }
        Rectangle {
            x: mobLine.to.x - width / 2
            y: mobLine.to.y - height / 2
            width: 34; height: 34; radius: 17
            color: Theme.mkeep("#ffffff")
            border.color: Theme.mkeep("#d3261b")
            border.width: 2
            LifeRing { anchors.centerIn: parent; size: 26; onChart: true }
        }
    }

    // A ring on the explained spot; it moves with the map.
    Item {
        id: tapRing
        anchors.fill: parent
        visible: chart.active && window.tapAt !== null
        clip: true
        readonly property point at: window.tapAt ? chart.latLonToScreen(window.tapAt[0], window.tapAt[1]) : Qt.point(0, 0)
        Rectangle {
            x: parent.at.x - width / 2
            y: parent.at.y - height / 2
            width: 2 * chart.fingerPixels + 6; height: width; radius: width / 2
            color: "transparent"
            border.width: 5
            border.color: Theme.m("#ffffff")
            Rectangle {
                anchors.fill: parent
                anchors.margins: 1.5
                radius: width / 2
                color: "transparent"
                border.width: 2.5
                border.color: Theme.mkeep("#1e2a33")
            }
        }
    }

    Item {
        id: routeLayer
        anchors.fill: parent
        // Edited on the chart in use; drawn on the others.
        enabled: chart.active && chart.showRoute
        visible: window.wps.length > 0 && (chart.overlaysShown || chart.onChartsPage) && !window.bench && chart.showRoute
        clip: true
        // Zoomed out (FR-NAV-013): only shown, a thinner line with small dots, nothing to tap or
        // drag. The route points' 64 px handles would cover the map there, and a small slip of
        // a drag would move a point by kilometres.
        readonly property bool far: map.zoomLevel < 8
        // Screen points of the waypoints; recomputed as the map moves (the bindings read
        // the map's coordinate and zoom through latLonToScreen).
        readonly property var pts: {
            const z = map.zoomLevel, c = map.coordinate, b = chart.mapBearing
            return window.wps.map(p => chart.latLonToScreen(p[0], p[1]))
        }
        // While a waypoint or a "+" is dragged: the index and where it is now.
        property int dragIndex: -1
        property point dragAt: Qt.point(0, 0)
        property string dragKind: ""   // "move", "insert" (before dragIndex), "add"
        // How many route drag handlers hold a finger. At none, nothing is being dragged, whatever
        // state a handle left behind when it was destroyed or taken over.
        property int holders: 0
        readonly property var shownPts: {
            if (dragKind === "move" && dragIndex >= 0) {
                const p = pts.slice(); p[dragIndex] = dragAt; return p
            }
            if (dragKind === "insert" && dragIndex >= 0) {
                const p = pts.slice(); p.splice(dragIndex, 0, dragAt); return p
            }
            if (dragKind === "add") return pts.concat([dragAt])
            return pts
        }

        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeColor: Theme.mkeep("#ffffff")
                strokeWidth: routeLayer.far ? 5 : 9
                fillColor: "transparent"
                capStyle: ShapePath.RoundCap
                joinStyle: ShapePath.RoundJoin
                PathPolyline { path: routeLayer.shownPts }
            }
            ShapePath {
                strokeColor: window.routeColour
                strokeWidth: routeLayer.far ? 2.5 : 5
                fillColor: "transparent"
                capStyle: ShapePath.RoundCap
                joinStyle: ShapePath.RoundJoin
                PathPolyline { path: routeLayer.shownPts }
            }
        }

        // The drag of every handle on the route: a waypoint, a "+" between two, the end's "+". Each
        // is one of these, one QML type, and that matters: Qt lets a handler of a different type take
        // a finger from one that approves it, and the waypoints' and "+" handles' drags (two types,
        // each approving the other so that a pinch can take the finger) passed one finger back and
        // forth in a cluster, each hand-off placing a point or moving one, 14 in a second, and
        // sometimes leaving a half-done drag drawn (from the F10R's log).
        // One type: they don't take a finger from each other; the pinch still can.
        // A hand-off also lets go before it cancels, so a release is acted on a beat later, when
        // it is known not to have been cancelled.
        component RouteDrag: DragHandler {
            id: rd
            target: null
            // Takes the finger from the map; a pinch takes it back (chart.routeGrab).
            grabPermissions: chart.routeGrab
            // "move", "insert" or "add"; the waypoint moved or the slot inserted before; where the
            // handle is now.
            property string kind
            property int index: -1
            property point origin
            // Where the finger was when this drag took it, and where the handle was: the handle
            // follows the finger's moves from there (Qt's translation counts from where it first
            // came down).
            property point from
            property point startAt
            // Shared with the commit that waits a beat, which may outlive this handler.
            property var token: ({ cancelled: false })
            onCanceled: {
                token.cancelled = true
                chart.routeLog(kind + " " + index + " canceled")
            }
            onActiveChanged: {
                chart.routeLog(kind + " " + index + " active=" + active + " cancelled=" + token.cancelled)
                if (active) {
                    routeLayer.holders++
                    // Started during a pinch, or just after one: not a drag of this.
                    const pinching = pinch.active || Date.now() - chart.lastPinchEnd < chart.pinchSettleMs
                    token = { cancelled: pinching }
                    if (pinching) return
                    from = chart.onRouteLayer(rd)
                    startAt = origin
                    routeLayer.dragKind = kind
                    routeLayer.dragIndex = index
                    routeLayer.dragAt = origin
                    return
                }
                routeLayer.holders = Math.max(0, routeLayer.holders - 1)
                const ours = routeLayer.dragKind === kind && routeLayer.dragIndex === index
                if (ours && !token.cancelled && !pinch.active) {
                    const t = token, k = kind, i = index, at = routeLayer.dragAt
                    Qt.callLater(() => { if (!t.cancelled) chart.routeCommit(k, i, at) })
                }
                // Cleared if it was this drag's, or if no handler holds a finger any more.
                if (ours || routeLayer.holders === 0) {
                    routeLayer.dragKind = ""
                    routeLayer.dragIndex = -1
                }
            }
            onCentroidChanged: {
                if (!active || token.cancelled) return
                const f = chart.onRouteLayer(rd)
                routeLayer.dragAt = Qt.point(startAt.x + f.x - from.x, startAt.y + f.y - from.y)
            }
            // A waypoint or "+" can be destroyed with a finger on it (the route changes under it): its
            // drag never ends then, and its half-done state must not stay drawn.
            Component.onDestruction: {
                if (!active) return
                routeLayer.holders = Math.max(0, routeLayer.holders - 1)
                if (routeLayer.holders === 0) {
                    routeLayer.dragKind = ""
                    routeLayer.dragIndex = -1
                }
            }
        }

        // A "+" handle: tap to add a waypoint where it is; press and drag to place it.
        component PlusHandle: Rectangle {
            id: plus
            required property point at
            // What it does: "insert" before waypoint `slot`, or "add" at the end.
            required property string kind
            required property int slot
            // This one is being dragged: it follows the finger and stays while the others hide
            // (hiding it would remove it mid-drag, so the drag never ended).
            readonly property bool dragging: plusDrag.active
            visible: routeLayer.dragKind === "" || dragging
            readonly property point shownAt: dragging ? routeLayer.dragAt : at
            x: shownAt.x - width / 2
            y: shownAt.y - height / 2
            // A finger-sized target around a small mark: the add-waypoint sign
            // (lighter than the waypoints on the line). 64 px: on the F10R the touch
            // lands up to ~30 px above where the finger is aimed, and 44 missed every other
            // drag, which then panned the map.
            width: 64; height: 64; radius: 32
            color: "transparent"
            AddMark { anchors.centerIn: parent; size: 22 }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: chart.routeCommit(plus.kind, plus.kind === "add" ? window.wps.length : plus.slot, plus.at)
            }
            RouteDrag {
                id: plusDrag
                kind: plus.kind
                index: plus.kind === "add" ? window.wps.length : plus.slot
                origin: plus.at
            }
        }

        // A "+" in the middle of each leg: a waypoint between.
        Repeater {
            model: window.routeEditable && !routeLayer.far ? window.wps.length - 1 : 0
            PlusHandle {
                required property int index
                readonly property point a: routeLayer.pts[index] || Qt.point(0, 0)
                readonly property point b: routeLayer.pts[index + 1] || Qt.point(0, 0)
                at: Qt.point((a.x + b.x) / 2, (a.y + b.y) / 2)
                kind: "insert"
                // `index` is the leg; the new waypoint goes before waypoint index + 1.
                slot: index + 1
            }
        }
        // The end waypoint, selected: a short line on from it with a "+" at its tip (the
        // first waypoint, selected: the same backwards, adding before it).
        Item {
            id: stub
            readonly property int n: window.wps.length
            readonly property bool atEnd: window.routeEditable && !routeLayer.far && window.selectedWp === n - 1
            readonly property bool atStart: window.routeEditable && !routeLayer.far && n > 1 && window.selectedWp === 0
            visible: (atEnd || atStart) && (routeLayer.dragKind === "" || stubPlus.dragging)
            anchors.fill: parent
            readonly property point from: routeLayer.pts[atStart ? 0 : n - 1] || Qt.point(0, 0)
            readonly property point prev: n > 1 ? (routeLayer.pts[atStart ? 1 : n - 2] || from) : Qt.point(from.x, from.y + 1)
            // On along the last leg's direction (straight up for a lone waypoint), 70 px.
            readonly property point tip: {
                const dx = from.x - prev.x, dy = from.y - prev.y
                const len = Math.max(1e-6, Math.hypot(dx, dy))
                return Qt.point(from.x + dx / len * 70, from.y + dy / len * 70)
            }
            Shape {
                anchors.fill: parent
                // Only the "+" while it's dragged; the route preview shows the new leg.
                visible: routeLayer.dragKind === ""
                ShapePath {
                    strokeColor: window.routeColour
                    strokeWidth: 3
                    strokeStyle: ShapePath.DashLine
                    dashPattern: [2, 2]
                    fillColor: "transparent"
                    PathPolyline { path: [stub.from, stub.tip] }
                }
            }
            PlusHandle {
                id: stubPlus
                at: stub.tip
                kind: stub.atStart ? "insert" : "add"
                slot: 0
            }
        }

        // The hazards to verify (FR-NAV-015): a yellow triangle where the route
        // passes each, until it's acknowledged. The one picked in the suggested route's list is
        // larger, in a ring. Tap: its card, with what it is and Ack. Zoomed out (routeLayer.far) it
        // shrinks to the route points' size and goes over them, so a hazard at a point still shows;
        // the picked one stays larger, as the list is used with the whole route in view.
        Repeater {
            model: window.routeHazards
            Item {
                id: hz
                required property var modelData
                readonly property bool picked: window.selectedHazard === modelData.id
                z: routeLayer.far ? 1 : 0
                readonly property point at: {
                    const z = map.zoomLevel, c = map.coordinate, b = chart.mapBearing
                    return chart.latLonToScreen(modelData.at[0], modelData.at[1])
                }
                x: at.x - width / 2
                y: at.y - height / 2
                width: 48; height: 48
                Rectangle {
                    visible: hz.picked
                    anchors.centerIn: parent
                    width: 46; height: 46; radius: 23
                    color: Theme.mkeep("#40f5c518")
                    border.color: Theme.mkeep("#141a21")
                    border.width: 2
                    SequentialAnimation on scale {
                        running: hz.picked
                        loops: Animation.Infinite
                        NumberAnimation { from: 0.8; to: 1.1; duration: 700; easing.type: Easing.InOutQuad }
                        NumberAnimation { from: 1.1; to: 0.8; duration: 700; easing.type: Easing.InOutQuad }
                    }
                }
                HazardMark {
                    anchors.centerIn: parent
                    anchors.verticalCenterOffset: -size * 0.08
                    size: routeLayer.far ? (hz.picked ? 20 : 11) : hz.picked ? 32 : 24
                    halo: true
                }
                TapHandler {
                    enabled: !routeLayer.far
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: window.openHazard(hz.modelData)
                }
            }
        }

        // The waypoints, numbered from 1; the next one (following) larger and amber; the
        // selected one ringed. Tap: select it and explain its spot. Drag (editing): move it.
        Repeater {
            model: window.wps.length
            Item {
                id: wp
                required property int index
                readonly property bool isNext: window.routeFollowing && window.route.next === index
                readonly property bool selected: window.selectedWp === index
                readonly property point at: routeLayer.dragKind === "move" && routeLayer.dragIndex === index
                                            ? routeLayer.dragAt : (routeLayer.pts[index] || Qt.point(-100, -100))
                x: at.x - width / 2
                y: at.y - height / 2
                width: 64; height: 64
                Rectangle {
                    anchors.centerIn: parent
                    width: routeLayer.far ? 9 : wp.isNext ? 34 : 28; height: width; radius: width / 2
                    color: wp.isNext ? chart.nextColour : window.routeColour
                    border.color: wp.selected && !routeLayer.far ? Theme.mkeep("#1b1f24") : Theme.mkeep("#ffffff")
                    border.width: routeLayer.far ? 1.5 : wp.selected ? 3.5 : 2.5
                    Text {
                        visible: !routeLayer.far
                        anchors.centerIn: parent
                        text: wp.index + 1
                        font.pixelSize: 14
                        font.bold: true
                        color: wp.isNext ? Theme.mkeep("#1b1f24") : Theme.mkeep("#ffffff")
                    }
                }
                TapHandler {
                    enabled: !routeLayer.far
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: {
                        window.selectedWp = wp.index
                        const p = window.wps[wp.index]
                        // With the timeline open, the time the boat gets there too.
                        const arrival = (chart.core.routePlan.arrivals || [])[wp.index]
                        if (window.timeBarOpen && arrival !== null && arrival !== undefined)
                            window.setTimeOffset(arrival - Date.now() / 1000)
                        window.explainAtLatLon(p[0], p[1])
                    }
                }
                RouteDrag {
                    id: wpDrag
                    // Kept on through a drag the zoom takes below routeLayer.far (a scroll
                    // mid-drag): turned off, its release would never be handled.
                    enabled: window.routeEditable && (!routeLayer.far || active)
                    kind: "move"
                    index: wp.index
                    origin: routeLayer.pts[wp.index] || Qt.point(0, 0)
                }
            }
        }
    }

    // ---- Own-ship while following, drawn on the screen: the arrow, the dashed course line to
    // the edge, and the 6-minute dot. Following, the boat is always in the middle of the map, so this needs no map at all: drawn by
    // MapLibre, every position changed its data and it re-drew every map tile the long course
    // line crossed, 5-7 frames a second, each re-placing every label: 0.4 s of work a second
    // on the Pi in a busy harbour, the mouse lagging. Here a position
    // costs one frame (the camera's step) or none. It also can't be out of step with the map
    // as it turns (course up). Same look as the map's own-ship layers above. ----
    Item {
        id: shipOverlay
        // Declared after the route, so drawn over it; before the panels and buttons, so under
        // them.
        visible: chart.shipOnScreen && chart.overlaysShown
        anchors.fill: parent
        clip: true
        readonly property real cx: chart.boatScreenPoint.x
        readonly property real cy: chart.boatScreenPoint.y
        // Course up: the shown (smoothed) course, which the map is turned to; north up: the
        // course as read. Relative to the map's bearing, so it's the angle on the screen. Never
        // NaN (no course yet): NaN never equals itself, so QML would see it as changed at every
        // state update and redraw the window ten times a second.
        readonly property real course: chart.angleOrZero((chart.courseUp && !isNaN(chart.shownCourse)
                                        ? chart.shownCourse : chart.core.cogDeg) - chart.mapBearing)
        readonly property real arrow: chart.angleOrZero((chart.core.orientationSource !== "heading" && chart.courseUp
                                       && !isNaN(chart.shownCourse)
                                       ? chart.shownCourse : chart.core.orientationDeg) - chart.mapBearing)

        // The course line, turned about the boat: solid red, 3 px, like the map's.
        Item {
            id: courseLine
            visible: !isNaN(chart.core.cogDeg)
            x: shipOverlay.cx - 1.5
            y: shipOverlay.cy - height
            width: 3
            // From the boat to the farthest corner (the boat may sit low: boatOnScreen).
            height: Math.hypot(Math.max(shipOverlay.cx, shipOverlay.width - shipOverlay.cx),
                               Math.max(shipOverlay.cy, shipOverlay.height - shipOverlay.cy)) + 10
            transformOrigin: Item.Bottom
            rotation: shipOverlay.course
            // Smoothed edges: turned to the course, a plain Rectangle's edges are stair steps
            // (MapLibre smooths the map's own line, and Android's).
            Rectangle {
                anchors.fill: parent
                antialiasing: true
                color: Theme.mkeep("#e0201b")
            }
            Rectangle {
                visible: chart.markPixels > 16
                x: -4
                y: courseLine.height - chart.markPixels - 5.5
                width: 11; height: 11; radius: 5.5
                color: Theme.mkeep("#e0201b")
            }
        }
        // The boat: the arrow, grey when the position is stale, faded when the direction is
        // only the last known course, or pointing north before there's any.
        Image {
            x: shipOverlay.cx - 16
            y: shipOverlay.cy - 16
            width: 32; height: 32
            rotation: shipOverlay.arrow
            opacity: chart.core.orientationSource === "" || chart.core.orientationUncertain ? 0.55 : 1
            source: window.fileUrl(chart.core.positionStale ? window.boatIconStale : window.boatIcon)
        }
    }

    // The corridor: from the boat along the course line, turned exactly as that line is (from
    // the core's corners every 2 s, it would turn in steps), its length and
    // width from the core. Grey while nothing in it needs attention, red when something does.
    Item {
        id: corridor
        anchors.fill: parent
        visible: window.aheadShown && !isNaN(chart.core.cogDeg) && !chart.backdrop
        clip: true
        readonly property real mpp: chart.metresPerPixel(chart.core.latitude)
        readonly property real lengthPx: (window.ahead.length_m || 0) / mpp
        readonly property real widthPx: 2 * (window.ahead.half_width_m || 0) / mpp
        // Where the boat is on the screen: the middle while following (where shipOverlay
        // draws it), else wherever the map has it.
        readonly property point boat: chart.boatScreenPoint
        Item {
            x: corridor.boat.x - width / 2
            y: corridor.boat.y - height
            width: corridor.widthPx
            height: corridor.lengthPx
            transformOrigin: Item.Bottom
            // As the course line: shipOverlay.course while following (smoothed in course up),
            // the course as read otherwise.
            rotation: chart.shipOnScreen ? shipOverlay.course : chart.angleOrZero(chart.core.cogDeg - chart.mapBearing)
            Shape {
                anchors.fill: parent
                ShapePath {
                    strokeColor: window.aheadAlert ? Theme.mkeep("#ccd92d20") : Theme.m("#998a9aa8")
                    strokeWidth: 1.5
                    strokeStyle: ShapePath.DashLine
                    dashPattern: [4, 4]
                    fillColor: window.aheadAlert ? Theme.mkeep("#26d92d20") : Theme.m("#148a9aa8")
                    PathPolyline {
                        path: [Qt.point(0, corridor.lengthPx), Qt.point(0, 0),
                               Qt.point(corridor.widthPx, 0), Qt.point(corridor.widthPx, corridor.lengthPx),
                               Qt.point(0, corridor.lengthPx)]
                    }
                }
            }
        }
    }

    // Each danger in it: a red ring, bolder while not acknowledged. Rings stay after the
    // warning is acknowledged.
    Item {
        anchors.fill: parent
        visible: window.aheadShown && !chart.backdrop
        clip: true
        Repeater {
            model: window.ahead.hazards || []
            Rectangle {
                required property var modelData
                required property int index
                readonly property point at: chart.latLonToScreen(modelData.lat, modelData.lon)
                readonly property bool loud: !modelData.acked
                width: loud ? 38 : 30
                height: width
                radius: width / 2
                x: at.x - width / 2
                y: at.y - height / 2
                color: "transparent"
                border.width: loud ? 4 : 2
                border.color: Theme.mkeep("#d92d20")
                // The nearest: how long until the boat gets there.
                Rectangle {
                    visible: parent.index === 0
                    // Above the ring: the next hazards are along the course, beside it.
                    anchors { bottom: parent.top; bottomMargin: 3; horizontalCenter: parent.horizontalCenter }
                    width: countdownText.implicitWidth + 12
                    height: countdownText.implicitHeight + 4
                    radius: 4
                    color: Theme.mkeep("#d92d20")
                    Text {
                        id: countdownText
                        anchors.centerIn: parent
                        text: window.countdown(parent.parent.modelData.seconds || 0)
                        font.pixelSize: 15
                        font.bold: true
                        color: Theme.mkeep("white")
                    }
                }
            }
        }
    }

    // ---- North (FR-CHT-016): where true north is, on the edge of the map, so on a turned map
    // (course up) north is found by scanning the edge. A dark triangle pointing to north with a
    // light, upright N; colours through the palette. From the middle of the
    // map, along north on the screen, to just inside the edge. ----
    Item {
        id: northMarker
        visible: chart.overlaysShown && !window.bench
        readonly property real size: 38
        readonly property real b: chart.mapBearing * Math.PI / 180
        // North on the screen (y down): turned from up by minus the map's bearing.
        readonly property real dx: -Math.sin(b)
        readonly property real dy: -Math.cos(b)
        // To the edge of the map less what's over it, so it's never hidden:
        // the right-hand column of buttons (zoom, orientation: 56 px and 12 px margins) and the
        // bottom (the position box, the orientation buttons). From the middle, the nearest side
        // of that rectangle in north's direction.
        readonly property real reach: {
            const left = size, top = size + window.northShift
            const right = map.width - 80 - size / 2, bottom = map.height - 100 - size / 2
            const cx = map.width / 2, cy = map.height / 2
            const tx = dx > 1e-6 ? (right - cx) / dx : dx < -1e-6 ? (left - cx) / dx : 1e9
            const ty = dy > 1e-6 ? (bottom - cy) / dy : dy < -1e-6 ? (top - cy) / dy : 1e9
            return Math.max(0, Math.min(tx, ty))
        }
        x: 0 + map.width / 2 + dx * reach - size / 2
        y: 0 + map.height / 2 + dy * reach - size / 2
        width: size
        height: size
        Shape {
            anchors.fill: parent
            // Pointing to north: up, turned with the map.
            rotation: -chart.mapBearing
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                // A light edge in every palette: dark on the night chart it would vanish.
                strokeColor: Theme.mkeep("#ffffff")
                strokeWidth: 1.5
                fillColor: Theme.mkeep("#1e2a33")
                joinStyle: ShapePath.RoundJoin
                // Narrow and tall: an equilateral triangle turned 60 degrees looks like one
                // pointing down, so which way it points would be anyone's guess.
                PathPolyline {
                    path: [Qt.point(19, 0), Qt.point(30, 38), Qt.point(8, 38), Qt.point(19, 0)]
                }
            }
        }
        Text {
            anchors { horizontalCenter: parent.horizontalCenter
                      // In the triangle's wide part, which moves as it turns.
                      horizontalCenterOffset: -northMarker.dx * 9; verticalCenter: parent.verticalCenter
                      verticalCenterOffset: -northMarker.dy * 9 }
            text: "N"
            font.pixelSize: 13
            font.bold: true
            color: Theme.mkeep("#ffffff")
        }
    }

    // ---- Map tools on the right edge (docs/09 §9.3): zoom −/+ for gloves and spray, where
    // pinching is unreliable (principle 4). The camera is set directly, not animated, so the
    // map's coordinate and zoom stay true (the chart manager draws from them). ----
    // Not on a chart too short for them beside the follow buttons below (a small dashboard tile,
    // say): pinching and the wheel still zoom.
    Column {
        visible: !window.bench && chart.overlaysShown && chart.height >= 340 && chart.showZoomButtons
        anchors { right: chart.right; verticalCenter: chart.verticalCenter; margins: 12 }
        spacing: 12
        Repeater {
            model: [{ "label": "+", "dz": 1 }, { "label": "−", "dz": -1 }]
            MapButton {
                id: zoomButton
                required property var modelData
                accessibleName: modelData.dz > 0 ? "Zoom in" : "Zoom out"
                onTapped: {
                    chart.mobFit = false
                    map.zoomLevel = Math.max(chart.minZoom, Math.min(18, Math.round(map.zoomLevel + modelData.dz)))
                }
                // Drawn, not typed: a font's "+" and "−" sit low in their line (Windows), and a
                // button's mark must be centred in its circle on every platform.
                Rectangle {
                    anchors.centerIn: parent
                    width: 22; height: 3; radius: 1.5
                    color: zoomButton.ink
                }
                Rectangle {
                    visible: zoomButton.modelData.dz > 0
                    anchors.centerIn: parent
                    width: 3; height: 22; radius: 1.5
                    color: zoomButton.ink
                }
            }
        }
    }

    // The ghost boat (docs/10 §10.7): where the boat is expected at the time shown, only ever
    // drawn faded and labelled with that time. Own-ship stays where the GPS says.
    Item {
        id: boatGhost
        // With a ship's card open, where the boat's own course and speed take it, as the card's
        // close pass reckons it, so the two ghosts are as far apart as the card says; otherwise
        // the plan's, along the route.
        readonly property var g: window.selectedShips.length > 0 ? chart.core.courseGhost : chart.core.ghost
        anchors.fill: parent
        // Ahead, where it's expected; back, along the track being recorded.
        visible: window.timeOffset !== 0 && !!g && g.lat !== undefined && chart.overlaysShown
        clip: true
        readonly property point at: visible ? chart.latLonToScreen(g.lat, g.lon) : Qt.point(-100, -100)
        Image {
            x: parent.at.x - 16
            y: parent.at.y - 16
            width: 32; height: 32
            opacity: 0.55
            source: window.fileUrl(window.boatIcon)
            rotation: (boatGhost.g.deg || 0) - chart.mapBearing
        }
        Text {
            x: parent.at.x + 20
            y: parent.at.y - height / 2
            text: boatGhost.g.phase === "waiting" ? "Waiting to leave"
                  : boatGhost.g.phase === "arrived" ? "Arrived" : ""
            font.pixelSize: 13
            font.italic: true
            color: Theme.m("#1b1f24")
            style: Text.Outline
            styleColor: Theme.m("#ffffff")
        }
    }

    // While the time isn't now: a soft tint and hazy edges on the chart, like a flashback in a
    // film, so it can't be taken for the present. Nothing moves, so no frames.
    Item {
        anchors.fill: parent
        visible: window.timeShifted && chart.overlaysShown
        readonly property color haze: Theme.mkeep("#b3c9a227")
        readonly property color clear: Theme.mkeep("#00c9a227")
        Rectangle { anchors.fill: parent; color: Theme.mkeep("#14c9a227") }
        component HazeEdge: Rectangle {
            required property bool down
            required property color from
            required property color to
            gradient: Gradient {
                orientation: down ? Gradient.Vertical : Gradient.Horizontal
                GradientStop { position: 0; color: from }
                GradientStop { position: 1; color: to }
            }
        }
        HazeEdge { down: true; from: parent.haze; to: parent.clear; anchors { left: parent.left; right: parent.right; top: parent.top } height: 56 }
        HazeEdge { down: true; from: parent.clear; to: parent.haze; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 56 }
        HazeEdge { down: false; from: parent.haze; to: parent.clear; anchors { left: parent.left; top: parent.top; bottom: parent.bottom } width: 56 }
        HazeEdge { down: false; from: parent.clear; to: parent.haze; anchors { right: parent.right; top: parent.top; bottom: parent.bottom } width: 56 }
    }

    // What the purple numbers are (FR-ENV-004). Two lines, what they are and the tide's figures
    // (on a narrow chart one long sentence would wrap a word a line, seven lines
    // high, over the chart's notice). Between the buttons on the right and their mirror on the left,
    // above the notice; where the figures don't fit, the station is left out. Only while purple
    // depths are in view (the core's depths_shown), on the Chart page and in a dashboard's chart
    // tile alike; not on a backdrop, nor in a tile too low for it to leave any chart.
    Rectangle {
        id: tideChipBox
        visible: chart.labelTideOn && chart.chartTide.depths_shown === true && !chart.backdrop && !window.bench
                 && chart.height >= 160
        z: 2
        anchors { bottom: chart.bottom; bottomMargin: 24; horizontalCenter: chart.horizontalCenter }
        readonly property real room: Math.max(140, chart.width - 160)
        width: Math.min(Math.max(tideWhat.implicitWidth, tideFigures.implicitWidth) + 24, room)
        height: tideLines.implicitHeight + 12
        radius: 10
        color: Theme.c("#ffffff")
        border.color: Theme.c("#8a6bc4")
        readonly property var t: chart.chartTide
        readonly property string tideHeight: t.height_m === undefined ? ""
            : (t.height_m >= 0 ? "+" : "") + window.tideHeightText(t.height_m)
        readonly property string fullFigures: t.height_m === undefined ? ""
            : tideHeight + " · " + t.station + " · " + window.timeOfDay(t.at)
        readonly property string shortFigures: t.height_m === undefined ? ""
            : tideHeight + " at " + window.timeOfDay(t.at)
        TextMetrics { id: fullMetrics; font: tideFigures.font; text: tideChipBox.fullFigures }
        Column {
            id: tideLines
            anchors.centerIn: parent
            width: parent.width - 24
            spacing: 1
            Text {
                id: tideWhat
                width: parent.width
                wrapMode: Text.WordWrap
                horizontalAlignment: Text.AlignHCenter
                text: "Purple depths include the tide"
                font.pixelSize: 13
                font.italic: true
                color: Theme.c("#4a1d96")
            }
            Text {
                id: tideFigures
                width: parent.width
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignHCenter
                text: fullMetrics.advanceWidth <= tideChipBox.room - 24 ? tideChipBox.fullFigures : tideChipBox.shortFigures
                font.pixelSize: 14
                font.bold: true
                color: Theme.c("#4a1d96")
            }
        }
    }

    // Crew overboard (FR-NAV-010), top left and apart from the others: one press, marked at once.
    MapButton {
        accessibleName: "Crew overboard"
        visible: chart.mobButtonShown
        anchors { left: chart.left; top: chart.top; margins: 12 }
        selected: !!window.mob
        onTapped: window.pressMob()
        LifeRing { anchors.centerIn: parent; size: 32 }
    }

    MapButton {
        id: layersButton
        accessibleName: "Layers"
        visible: chart.active && !window.bench && chart.showLayersButton
        anchors { right: chart.right; top: chart.top; margins: 12 }
        selected: window.layersOpen
        onTapped: window.layersOpen = !window.layersOpen
        // Two sheets, one on the other.
        Repeater {
            model: [24, 16]
            Shape {
                required property var modelData
                x: 14; y: modelData; width: 28; height: 16
                // Smooth edges: Shape's usual drawing has none (blocky on the Pi's screen).
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: layersButton.ink
                    strokeWidth: 2.5
                    joinStyle: ShapePath.RoundJoin
                    fillColor: layersButton.color
                    PathPolyline { path: [Qt.point(14, 0), Qt.point(28, 8), Qt.point(14, 16), Qt.point(0, 8), Qt.point(14, 0)] }
                }
            }
        }
    }

    // Under it (or in its place), the timeline's clock: the Chart page's always; a chart tile's
    // when set up with it, and never on a chart too small for the overlays.
    MapButton {
        id: timeButton
        accessibleName: "Timeline"
        visible: chart.active && !window.bench && chart.timelineAvailable
        anchors { right: chart.right; top: layersButton.visible ? layersButton.bottom : chart.top; margins: 12 }
        selected: chart.timelineOpen
        onTapped: {
            if (chart.timelineOpen) window.closeTimeBar()
            else window.openTimeBar()
        }
        Rectangle {
            anchors.centerIn: parent
            width: 28; height: 28; radius: 14
            color: "transparent"
            border.width: 2.5
            border.color: timeButton.ink
        }
        // The hands, at ten past... of an hour nobody needs to read.
        Rectangle { x: 26.75; y: 18; width: 2.5; height: 11; radius: 1; color: timeButton.ink }
        Rectangle { x: 27; y: 27; width: 10; height: 2.5; radius: 1; color: timeButton.ink }
    }

    // ---- Following and which way is up, bottom right over the chart,
    // the size of the zoom buttons. Following: Course up and North up, the one in use
    // highlighted. Not following: a sight, which goes back to the boat in the orientation
    // used last. No position (none yet, or lost): none of them. ----
    Column {
        id: followButtons
        visible: chart.gpsOk && !window.bench && chart.overlaysShown
        anchors { right: chart.right; bottom: chart.bottom; margins: 12; bottomMargin: 24 }
        spacing: 12

        // Course up: the boat's arrow pointing up, its course line dashed ahead of the bow.
        MapButton {
            id: courseUpButton
            accessibleName: "Course up"
            visible: chart.following && chart.showFollowButtons
            selected: chart.courseUp
            onTapped: chart.setOrientation("course_up")
            Column {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 8
                spacing: 2
                Repeater {
                    model: 3
                    Rectangle { width: 2; height: 3; color: courseUpButton.ink }
                }
            }
            Image {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 22
                width: 24; height: 24
                source: window.fileUrl(courseUpButton.selected ? chart.arrowInkSelected : chart.arrowInk)
            }
        }
        // North up: an "N" with a small triangle above it, for "up".
        MapButton {
            id: northUpButton
            accessibleName: "North up"
            visible: chart.following && chart.showFollowButtons
            selected: !chart.courseUp
            onTapped: chart.setOrientation("north_up")
            Shape {
                x: (parent.width - 12) / 2
                y: 9
                width: 12
                height: 10.4
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: "transparent"
                    fillColor: northUpButton.ink
                    // Equilateral: 12 wide, 10.4 high.
                    PathPolyline { path: [Qt.point(6, 0), Qt.point(12, 10.4), Qt.point(0, 10.4), Qt.point(6, 0)] }
                }
            }
            Text {
                anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 19 }
                text: "N"
                font.pixelSize: 22
                font.bold: true
                color: northUpButton.ink
            }
        }
        // Not following: a sight (ring, four ticks, a dot).
        MapButton {
            id: sightButton
            accessibleName: "Follow the boat"
            visible: !chart.following
            onTapped: chart.followAgain()
            Rectangle {
                anchors.centerIn: parent
                width: 26; height: 26; radius: 13
                color: "transparent"
                border.width: 2.5
                border.color: sightButton.ink
            }
            Rectangle {
                anchors.centerIn: parent
                width: 6; height: 6; radius: 3
                color: sightButton.ink
            }
            Repeater {
                // [x, y, width, height]: across the ring at the top, bottom, left and right.
                model: [[26.75, 11, 2.5, 8], [26.75, 37, 2.5, 8], [11, 26.75, 8, 2.5], [37, 26.75, 8, 2.5]]
                Rectangle {
                    required property var modelData
                    x: modelData[0]; y: modelData[1]; width: modelData[2]; height: modelData[3]
                    color: sightButton.ink
                }
            }
        }
    }

    // How much the chart in the middle is enlarged (FR-CHT-011): bottom right, beside the buttons,
    // above the tide's message where that reaches it. Not in a tile too small for it to leave any
    // chart.
    Rectangle {
        id: enlargedLabel
        visible: chart.enlargedWanted && !!chart.enlarged.times && chart.overlaysShown && chart.width >= 240 && chart.height >= 160
        z: 2
        anchors {
            right: followButtons.visible && followButtons.width > 0 ? followButtons.left : chart.right
            bottom: chart.bottom
            margins: 12
            bottomMargin: tideChipBox.visible && x < tideChipBox.x + tideChipBox.width + 8 ? 24 + tideChipBox.height + 8 : 24
        }
        width: enlargedText.implicitWidth + 16
        height: enlargedText.implicitHeight + 8
        radius: 8
        color: Theme.c("#e6ffffff")
        Text {
            id: enlargedText
            anchors.centerIn: parent
            text: "Chart enlarged " + chart.enlarged.times + "×"
            font.pixelSize: 13
            color: Theme.c("#333333")
        }
    }

    // ---- With the timeline ahead, a dashed line from each selected ship to its ghost, so it's
    // clear whose ghost is whose; red when it alarms now or will. ----
    Item {
        anchors.fill: parent
        visible: chart.overlaysShown && window.timeOffset > 0 && chart.shipsLayerOn
        clip: true
        Repeater {
            // By MMSI, so a line isn't rebuilt at each report.
            model: window.selectedShips
            Shape {
                id: ghostLink
                required property var modelData
                readonly property var ship: chart.core.shipList.find(s => s.mmsi === modelData) || null
                visible: !!ship && !!ship.ghost
                anchors.fill: parent
                readonly property point from: visible ? chart.latLonToScreen(ship.position.lat, ship.position.lon) : Qt.point(0, 0)
                readonly property point to: visible ? chart.latLonToScreen(ship.ghost.lat, ship.ghost.lon) : Qt.point(0, 0)
                readonly property bool danger: !!ship && (!!ship.alarm || (ship.alarm_in_s !== undefined && ship.alarm_in_s !== null))
                ShapePath {
                    strokeColor: Theme.m("#ffffff")
                    strokeWidth: 5
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap
                    PathPolyline { path: [ghostLink.from, ghostLink.to] }
                }
                ShapePath {
                    strokeColor: ghostLink.danger ? Theme.mkeep("#b42318") : Theme.mkeep("#1e2a33")
                    strokeWidth: 2.5
                    strokeStyle: ShapePath.DashLine
                    dashPattern: [3, 2]
                    fillColor: "transparent"
                    PathPolyline { path: [ghostLink.from, ghostLink.to] }
                }
            }
        }
    }

    // ---- Corner brackets round each watched ship, as ECDIS marks a selected target; they move
    // with the map and the ship. ----
    Item {
        anchors.fill: parent
        visible: chart.overlaysShown
        clip: true
        Repeater {
            // By MMSI, so a bracket isn't rebuilt at each report.
            model: window.watchedShips
            Canvas {
            required property var modelData
            readonly property var ship: window.watchedViews.find(s => s.mmsi === modelData) || null
            readonly property point at: ship ? chart.latLonToScreen(ship.position.lat, ship.position.lon)
                                             : Qt.point(-100, -100)
            visible: !!ship
            // The open row's ship: larger and bolder, and a pulse as it opens.
            readonly property bool lit: window.openWatch === modelData
            width: lit ? 68 : 56; height: width
            x: at.x - width / 2
            y: at.y - height / 2
            readonly property color edge: Theme.m("#ffffff")
            readonly property color ink: Theme.mkeep("#1e2a33")
            onEdgeChanged: requestPaint()
            onWidthChanged: requestPaint()
            onLitChanged: if (lit) pulse.restart()
            SequentialAnimation on scale {
                id: pulse
                running: false
                loops: 2
                NumberAnimation { from: 1; to: 1.35; duration: 220; easing.type: Easing.OutQuad }
                NumberAnimation { from: 1.35; to: 1; duration: 260; easing.type: Easing.InQuad }
            }
            onPaint: {
                const g = getContext("2d")
                g.reset()
                const m = 4, l = lit ? 17 : 13, w = width - 2 * m
                // Each corner: an L, from along one side through the corner to along the other.
                const corners = [[m, m, 1, 1], [m + w, m, -1, 1], [m, m + w, 1, -1], [m + w, m + w, -1, -1]]
                for (const [color, lw] of [[edge, lit ? 8 : 6], [ink, lit ? 4.5 : 3]]) {
                    g.strokeStyle = color
                    g.lineWidth = lw
                    g.lineCap = "square"
                    for (const [x, y, dx, dy] of corners) {
                        g.beginPath()
                        g.moveTo(x + dx * l, y)
                        g.lineTo(x, y)
                        g.lineTo(x, y + dy * l)
                        g.stroke()
                    }
                }
            }
            }
        }
    }

    // The strip (as Android's HelmStrip): a pill at the top middle, only as
    // wide as its figures; when they don't fit, all of them are drawn smaller, so none
    // is dropped. A tap opens its card (Main.qml stripCard), with Stop while following, and a pencil
    // over the room kept at the right end. Choosing what it shows, its places: tap one.
    Rectangle {
        id: speedChip
        // In a chart tile: with its Speed part, and while following with its route bar part too, so a
        // tile's chart shows what the Chart page does.
        visible: chart.active && window.speedShown && (chart.showSpeed || (window.routeFollowing && chart.showRouteBar))
        z: 3
        anchors { top: chart.top; horizontalCenter: chart.horizontalCenter; topMargin: 12
                  horizontalCenterOffset: chart === window.shownChart ? window.stripNudge : 0 }
        // Clear of the buttons in the top corners, as far from both sides, as it's in the middle.
        readonly property real most: chart.width - (chart.mobButtonShown || layersButton.visible || timeButton.visible ? 152 : 24)
        readonly property real fit: Math.min(1, (most - 8) / Math.max(1, speedRow.implicitWidth))
        width: speedRow.implicitWidth * fit + 8
        height: 56
        radius: 28
        color: Theme.c("#ffffff")
        border.color: Theme.c("#33000000")
        Row {
            id: speedRow
            anchors.centerIn: parent
            scale: speedChip.fit
            Repeater {
                model: window.stripChoosing ? window.stripPlaces : window.stripCells
                // Each figure big with its unit small on its baseline; a route point's number or
                // the end's flag before it; a line between them.
                Row {
                    required property var modelData
                    required property int index
                    Rectangle {
                        visible: index > 0
                        width: 1
                        height: 28
                        anchors.verticalCenter: parent.verticalCenter
                        color: Theme.c("#d5dbe0")
                    }
                    Item {
                        width: cellRow.implicitWidth
                        height: 48
                        anchors.verticalCenter: parent.verticalCenter
                        // The place being chosen.
                        Rectangle {
                            visible: window.stripChoosing && index === window.stripPlace
                            anchors.fill: parent
                            radius: 24
                            color: "transparent"
                            border.width: 3
                            border.color: Theme.keep("#ea580c")
                        }
                        Row {
                            id: cellRow
                            leftPadding: 14
                            rightPadding: 14
                            spacing: 6
                            anchors.verticalCenter: parent.verticalCenter
                            Text {
                                visible: !!modelData.empty
                                anchors.verticalCenter: parent.verticalCenter
                                text: "+"
                                font.pixelSize: 26
                                color: Theme.c("#5b6670")
                            }
                            StripPoint { visible: !!modelData.point; number: modelData.point || 0; anchors.verticalCenter: parent.verticalCenter }
                            StripFlag { visible: !!modelData.flag; anchors.verticalCenter: parent.verticalCenter }
                            Text {
                                visible: !!modelData.label
                                anchors.baseline: cellNumber.baseline
                                text: modelData.label || ""
                                font.pixelSize: 15
                                color: Theme.c("#5b6670")
                            }
                            Text {
                                id: cellNumber
                                visible: !modelData.empty
                                anchors.verticalCenter: parent.verticalCenter
                                text: modelData.text || ""
                                font.pixelSize: 26
                                font.bold: true
                                color: Theme.c("#1b1f24")
                            }
                            Text {
                                visible: text !== ""
                                anchors.baseline: cellNumber.baseline
                                text: modelData.unit || ""
                                font.pixelSize: 15
                                color: Theme.c("#5b6670")
                            }
                        }
                        TapHandler {
                            enabled: window.stripChoosing
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: window.stripPlace = index
                        }
                    }
                }
            }
            // Room for the pencil (drawn by Main.qml, over the card's tap-beside area).
            Rectangle {
                visible: window.stripCardOpen && !window.stripChoosing
                width: 1
                height: 28
                anchors.verticalCenter: parent.verticalCenter
                color: Theme.c("#d5dbe0")
            }
            Item { visible: window.stripCardOpen && !window.stripChoosing; width: 52; height: 40 }
        }
        TapHandler {
            enabled: !window.stripChoosing
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: window.stripCardOpen = !window.stripCardOpen
        }
    }
}
