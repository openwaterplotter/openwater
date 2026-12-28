// The Dashboard page (docs/10, §10.12; FR-DAT-011): the user's dashboards, each a grid of cells
// about 1 cm across holding tiles (a number, the chart). Swipe or use the arrows to switch
// between them; a tap shows the controls, with the padlock that unlocks editing: add a tile (tap
// an empty cell), move it (drag), resize it (its corner), remove it (its ✕), set it up (tap it);
// add, rename and remove dashboards. The tiles of each kind are made in DashTiles.qml; adding
// one, setting it up and the style are sheets of their own (AddTileSheet, TileSetupSheet, BarsSheet,
// ChartTileSheet, DashStyleSheet), each reading and changing the page's state through `page`.
//
// Saved by the core (setting "dashboards.list", Boat scope): each dashboard keeps its tiles as
// arranged (one arrangement), in this screen's cells; one bigger than the screen is moved over,
// its view chosen in Move view (DashLayout.fullGrid, clampOffset). With nothing saved, a Default dashboard is
// made for the screen: a chart and a column of what the boat sends.
//
// A ListModel keeps each tile's delegate alive while the tile moves or the grid changes size;
// a plain array model would make every tile again, and a chart tile's map with it.
import QtQuick
import QtQuick.Window
import QtQuick.Shapes
import QtQuick.Effects
import "DashLayout.js" as L
import "Times.js" as Times
import "EngineArt.js" as E

Item {
    id: page
    required property var window
    readonly property var core: window.core
    // On the screen now (the page is the rail's Dashboard).
    readonly property bool shown: visible

    // ---- The dashboards' rules: the core's (DashLayout.js `rule`, chartcore dash.rs), the
    // Android app's too ----
    function rule(op, args) { return L.rule(core, op, args) }
    // A kind of tile: {min: [w, h], size: [w, h], title}.
    function kindOf(type) { return rule("kind", { "type": type }) }
    // Whether a w x h tile fits at x, y without covering another (but the one `ignore`d).
    function fits(tiles, cols, rows, x, y, w, h, ignore) {
        return rule("free", { "tiles": tiles, "cols": cols, "rows": rows, "x": x, "y": y, "w": w, "h": h,
                              "ignore": ignore || "" }) === true
    }
    // A usual value's short name ("SOG"), "" for the rest.
    function usualShort(path) { return rule("usual_short", { "path": path }) || "" }
    // The Default dashboard for a cols x rows grid, from what the boat sends.
    function makeDefault(cols, rows) {
        return rule("make_default", { "cols": cols, "rows": rows, "paths": boatPathsKept,
                                      "names": boatNamesKept, "shorts": boatShortsKept })
    }

    // ---- The dashboards ----
    // (A list from C++ is a sequence, not always a JavaScript Array: copied into one.)
    readonly property var saved: {
        const v = core.settings["dashboards.list"]
        return v && typeof v.length === "number" ? JSON.parse(JSON.stringify(v)) : []
    }
    // The boat's numbers, most useful first, for the Default's column.
    readonly property var boatPaths: core.boatValues.filter(v => v.kind !== "text").map(v => v.path)
    property var boatPathsKept: []
    // Their names, kept with each tile, for when a value isn't being sent.
    property var boatNamesKept: ({})
    property var boatShortsKept: ({})
    onBoatPathsChanged: {
        if (JSON.stringify(boatPaths) === JSON.stringify(boatPathsKept)) return
        const names = {}, shorts = {}
        for (const v of core.boatValues) {
            names[v.path] = v.name
            if (v.short) shorts[v.path] = v.short
        }
        boatNamesKept = names
        boatShortsKept = shorts
        boatPathsKept = boatPaths
    }
    // Every dashboard, hidden ones too (Storage → Dashboards lists these).
    // Until one is saved: the Default, made for this screen from what the boat sends, and
    // Anchoring.
    readonly property var allDashes: saved.length > 0 ? saved
        : [makeDefault(screenGrid.cols, screenGrid.rows), rule("anchoring")]
    // The ones that swipe: hidden ones are left out ("hide/unhide" in Storage);
    // were they all hidden, all of them, so the page always has one.
    readonly property var dashes: {
        const shown = allDashes.filter(d => !d.hidden)
        return shown.length > 0 ? shown : allDashes
    }
    // The one shown: the last one shown on this screen, else the first.
    // Changed only through the setting (setShown), which shows a new value at once, so a change
    // from elsewhere (Storage, an import) is followed too.
    readonly property string currentId: core.settings["dashboards.shown"] || ""
    function setShown(id) { core.setSetting("dashboards.shown", id) }
    readonly property int index: Math.max(0, dashes.findIndex(d => d.id === currentId))
    readonly property var dash: dashes[index]

    // ---- The dashboard's style, for all its tiles: colours light or dark
    // (dusk's in the day too), full or short labels ("SOG"), and the layout: standard, or far (for
    // reading across a cockpit or on a mast: larger names, the numbers pushed down). ----
    readonly property var style: (dash && dash.style) || ({})
    readonly property string tilePalette: style.colors === "dark" && Theme.palette === "day" ? "dusk" : Theme.palette
    readonly property bool shortLabels: style.labels === "short"
    readonly property string tileLayout: style.layout === "far" ? "far" : "standard"
    // A tile's name size, from its height: tiles of a height alike, taller
    // ones larger (SOG on a tall tile reads as on an instrument); larger with Style's Large layout.
    // Too long for the tile, a name ends in "…", never shrinks.
    function labelFor(h) {
        return tileLayout === "far" ? Math.max(16, Math.min(56, h * 0.18)) : Math.max(13, Math.min(40, h * 0.14))
    }
    // Where a tile's name and number sit across it: "left", "center" (as it was) or "right".
    readonly property string labelAlign: alignOf(style.labelAlign)
    readonly property string valueAlign: alignOf(style.valueAlign)
    function alignOf(a) { return ["left", "right"].indexOf(a) >= 0 ? a : "center" }
    // The tiles' numbers (Style -> Tiles): the space between them and at the page's edges, their
    // border's thickness and their corners' rounding, in pixels. While a slider is dragged, its
    // value ({key, value}), saved when it's let go.
    property var styleDragged: null
    function styleNumber(key, otherwise, low, high) {
        if (styleDragged && styleDragged.key === key) return styleDragged.value
        const v = style[key]
        return typeof v === "number" ? Math.max(low, Math.min(high, v)) : otherwise
    }
    readonly property var tileNumbers: [
        { "key": "gap", "title": "Space between tiles", "otherwise": 6, "low": 0, "high": 36 },
        { "key": "border", "title": "Border", "otherwise": 1, "low": 0, "high": 6 },
        { "key": "radius", "title": "Rounded corners", "otherwise": 10, "low": 0, "high": 30 }
    ]
    readonly property real tileGap: styleNumber("gap", 6, 0, 36)
    readonly property real tileBorder: styleNumber("border", 1, 0, 6)
    readonly property real tileRadius: styleNumber("radius", 10, 0, 30)
    // ---- Editing handles (✕ and resize), in the board's pixels: the board is shrunk while
    // editing, so they're grown by as much to stay 36 px on the screen. Each takes taps over its
    // tile's whole corner, 10 px past it inward, and never more than half the tile.
    readonly property real handleSize: 36 / Math.max(0.25, editScale)
    // Flush with the tile's drawn edge, which is half the gap in.
    readonly property real handleInset: tileGap / 2
    // How far a resize corner's touch area reaches past the tile: across the gap and a little.
    readonly property real handleReach: tileGap / 2 + 16 / Math.max(0.25, editScale)
    function handleCorner(w, h) {
        return Math.min(handleInset + handleSize + 10 / Math.max(0.25, editScale), w / 2, h / 2)
    }
    readonly property color backgroundColor: Theme.at(backgroundAsTiles ? "#ffffff" : "#e6eaee", tilePalette, false)
    property string styleTab: "colors"
    // The page behind the tiles: apart from them (as it was), or the tiles' own colour, so they
    // seem to sit on one panel (style "background": "apart" or "tiles").
    readonly property bool backgroundAsTiles: style.background === "tiles"
    // Or the picture chosen on Style → Picture (a third Background choice),
    // on the Different color where it doesn't cover.
    readonly property bool backgroundPicture: style.background === "picture" && !!style.picture
    function setStyle(key, value) {
        const change = {}
        change[key] = value
        setStyles(change)
    }
    function setStyles(change) {
        const d = JSON.parse(JSON.stringify(dash))
        d.style = Object.assign({}, d.style || {}, change)
        delete d.made
        saveDash(d)
    }

    function show(i) {
        const n = dashes.length
        setShown(dashes[((i % n) + n) % n].id)
    }

    // ---- The grid: cells of about 1 cm (docs/10 §10.3), stretched to fill the page ----
    // Qt's (logical) pixels a millimetre: Qt reports it already in the pixels items use, so a
    // scaled laptop screen needs nothing more (dividing by the scale would make cells half size
    // there). A monitor that reports nonsense gets 96 dpi.
    readonly property real pxPerMm: {
        const d = Screen.pixelDensity
        return d > 2 && d < 20 ? d : 96 / 25.4
    }
    // Set in from the page's edges by as much as a tile is from its cell's, so the space at the
    // edges is the same as between tiles, the right edge too.
    readonly property real pad: tileGap / 2
    // This screen's grid: what editing works on, and what a new dashboard is laid out at.
    readonly property var screenGrid: L.grid(Math.max(1, width - 2 * pad), Math.max(1, height - 2 * pad), pxPerMm)
    // The grid the dashboard is on: this screen's cells, as many as the screen has or as far as a
    // tile reaches, so a dashboard bigger than the screen is all there, past its edges (not
    // scaled down to fit: too small to read). Locked and editing
    // alike. Which part shows is `offset`, chosen on a picture of the whole (the Fit panel).
    // Or, one smaller than the screen with Style → Tiles → Size "Fill the screen",
    // its tiles stretched to the screen's edges while locked; editing shows it as made.
    readonly property bool stretched: !editing && style.size === "fill" && L.stretches(screenGrid, layout)
    readonly property var grid: stretched ? L.stretchedGrid(screenGrid, layout) : L.fullGrid(screenGrid, layout)
    readonly property bool oversized: grid.cols > screenGrid.cols || grid.rows > screenGrid.rows
    // This screen's offsets, by dashboard: {"<id>": [x, y]} (setting dashboards.offsets).
    readonly property var offsets: core.settings["dashboards.offsets"] || ({})
    // Editing shows the whole dashboard (editScale), so from its top left corner.
    readonly property var offset: editing ? [0, 0] : L.clampOffset(dash ? offsets[dash.id] : null, grid, screenGrid)
    function setOffset(x, y) {
        if (!dash) return
        const o = Object.assign({}, offsets)
        const c = L.clampOffset([x, y], grid, screenGrid)
        if (c[0] === 0 && c[1] === 0) delete o[dash.id]
        else o[dash.id] = c
        core.setSetting("dashboards.offsets", o)
    }

    // The dashboard's one arrangement, as it was laid out.
    readonly property var layout: rule("layout_of", { "dash": dash })
    readonly property var tiles: layout ? (layout.tiles || []).map(L.copyTile) : []
    onTilesChanged: syncTiles()
    // (A chart tile gone with a finger on it doesn't say the finger left.)
    onDashChanged: {
        chartTouched = false
        syncTiles()
        if ((dash ? dash.id : "") !== chartsNowDash) {
            chartsNowDash = dash ? dash.id : ""
            chartsNow = ({})
        }
        // Another dashboard: back to now, as a change of page is (its timeline tile, if it has
        // one, starts there; one without would be left gray with no way back).
        if (dash && dash.id !== timeDashId) {
            timeDashId = dash.id
            if (window.timeShifted) window.setTimeOffset(0)
        }
    }
    property string timeDashId: ""
    // The timeline (a timeline tile) shows another time: what the boat sends now
    // (instruments, the GPS, the anchor watch) is grayed as if not coming, never shown as if it
    // were then; tides, charts and forecasts follow the time (docs/10 §10.7).
    readonly property bool notNow: window.timeShifted
    // What the tiles show of the boat's values: none at another time on the timeline, as if the
    // connection had dropped (grayed values mustn't move).
    // The setup dialogs still list what the boat sends.
    readonly property var boatValues: notNow ? [] : core.boatValues
    Component.onCompleted: syncTiles()

    ListModel { id: tileModel }
    // The model follows `tiles`, by dashboard and tile id: a tile that's still there keeps its
    // delegate (a chart keeps its map), only its place changes.
    // Worked out here from `dash`, not read from `tiles`: on a change of dashboard this runs
    // before `tiles` has followed, and the old dashboard's tiles were made again under the new
    // one's name (a chart tile then comes back at its starting zoom).
    function syncTiles() {
        const lay = rule("layout_of", { "dash": dash })
        const now = lay ? (lay.tiles || []).map(L.copyTile) : []
        const want = now.map(t => Object.assign({ "key": dash.id + "/" + t.id }, t))
        for (let i = tileModel.count - 1; i >= 0; i--) {
            if (!want.some(t => t.key === tileModel.get(i).key)) tileModel.remove(i)
        }
        for (const t of want) {
            const row = { "key": t.key, "tid": t.id, "type": t.type, "cx": t.x, "cy": t.y, "cw": t.w, "ch": t.h,
                          "path": t.path || "", "tname": t.name || "", "tshort": t.short || "", "tlabel": t.label || "", "tshape": t.shape || "", "tsource": t.source || "", "talso": t.also || "", "tpaths": JSON.stringify(t.paths || []), "tlabels": JSON.stringify(t.labels || {}), "tredline": t.redline || 0,
                          "twarn": JSON.stringify(t.warn || null), "layers": JSON.stringify(t.layers || null),
                          "tscale": JSON.stringify(t.scale || null), "tbands": JSON.stringify(t.bands || []), "tevery": [1, 10, 30, 60].indexOf(t.every) >= 0 ? t.every : 10,
                          "tpoints": [60, 120, 360, 720].indexOf(t.points) >= 0 ? t.points : 0,
                          "tnumber": ["above", "over", "none"].indexOf(t.number) >= 0 ? t.number : "above", "tsize": t.size > 0 ? t.size : 0, "tbox": t.box !== false,
                          "taverage": L.AVERAGES.indexOf(t.average) >= 0 ? t.average : 0,
                          "tkind": t.kind || "", "tminmax": t.minmax === true ? "both" : ["low", "high", "both"].indexOf(t.minmax) >= 0 ? t.minmax : "",
                          "troute": t.route !== false, "troutebar": t.route_bar !== false, "tspeed": t.speed !== false,
                          "ttimeline": t.timeline_button !== false,
                          "tzoom": t.zoom_buttons !== false, "tfollow": t.follow_buttons !== false,
                          "tinfocard": t.info_card !== false, "twindbutton": t.wind_button !== false, "tmob": t.mob_button !== false, "twind": t.wind === true,
                          "tzone": t.zone ?? "boat", "ttext": t.text || "", "tpicture": t.picture || "",
                          "tframe": JSON.stringify(t.frame || null),
                          // In sync with the main chart's layers: no Layers button.
                          "tlayersbutton": !!t.layers && t.layers_button !== false, "tchart": t.chart === true }
            let found = -1
            for (let i = 0; i < tileModel.count; i++) if (tileModel.get(i).key === t.key) { found = i; break }
            if (found < 0) {
                tileModel.append(row)
            } else {
                const m = tileModel.get(found)
                for (const k in row) if (m[k] !== row[k]) tileModel.setProperty(found, k, row[k])
            }
        }
    }

    // ---- Changing a dashboard (edit mode): each change is saved at once, so closing the app while
    // unlocked keeps it (docs/10 §10.6). ----
    function saveDash(d) {
        const out = allDashes.map(x => x.id === d.id ? d : x)
        if (!out.some(x => x.id === d.id)) out.push(d)
        core.setSetting("dashboards.list", out.map(x => {
            const c = JSON.parse(JSON.stringify(x))
            delete c.made
            return c
        }))
    }
    // This dashboard with `newTiles` as its arrangement.
    function saveTiles(newTiles) {
        saveDash(rule("with_tiles", { "dash": dash, "cols": grid.cols, "rows": grid.rows, "tiles": newTiles }))
    }
    function changeTile(id, change) {
        saveTiles(tiles.map(t => t.id === id ? Object.assign({}, t, change) : t))
    }
    function removeTile(id) {
        saveTiles(tiles.filter(t => t.id !== id))
    }
    // Where a new tile goes and how big (the core's new_tile): at the tapped cell (x, y), or from
    // Add (x < 0) on the screen first, at its look's usual size or smaller. Null if nowhere.
    function newTilePlace(type, x, y, shape) {
        return rule("new_tile", { "tiles": tiles, "cols": grid.cols, "rows": grid.rows,
                                  "screen_cols": screenGrid.cols, "screen_rows": screenGrid.rows,
                                  "type": type, "shape": shape || "", "x": x, "y": y })
    }
    function addTile(type, x, y, extra) {
        const at = newTilePlace(type, x, y, extra ? extra.shape : "")
        if (!at) return ""
        const id = rule("new_tile_id", { "tiles": tiles })
        saveTiles(tiles.concat([Object.assign({ "id": id, "type": type, "x": at.x, "y": at.y, "w": at.w, "h": at.h }, extra)]))
        return id
    }
    // Whether a tile of this type fits at the tapped cell (the Add dialog disables it if not).
    function fitsAt(type, x, y) { return newTilePlace(type, x, y, "") !== null }
    function newDashboard(withTiles) {
        const id = rule("new_dash_id", { "dashes": saved.length ? saved : [] })
        let n = allDashes.length + 1
        while (allDashes.some(d => d.name === "Dashboard " + n)) n++
        const d = withTiles ? makeDefault(screenGrid.cols, screenGrid.rows)
                            : { "layouts": [{ "cols": screenGrid.cols, "rows": screenGrid.rows, "tiles": [] }] }
        d.id = id
        d.name = "Dashboard " + n
        delete d.made
        // The Default, until now only made for the screen, is kept as it is.
        if (saved.length === 0) saveDashList(allDashes.concat([d]))
        else saveDashList(saved.concat([d]))
        setShown(id)
    }
    function saveDashList(list) {
        core.setSetting("dashboards.list", list.map(x => {
            const c = JSON.parse(JSON.stringify(x))
            delete c.made
            return c
        }))
    }
    // ---- For Storage → Dashboards: the list in swipe order, changed by id.
    // `allDashes`, the Default among them while it's only made for the screen: saving any of
    // these keeps it, as adding a dashboard does. ----
    function moveDash(id, by) { saveDashList(rule("moved", { "dashes": allDashes, "id": id, "by": by })) }
    function renameDash(id, name) {
        const n = name.trim().slice(0, 40)
        if (n !== "") saveDashList(allDashes.map(d => d.id === id ? Object.assign({}, d, { "name": n }) : d))
    }
    function deleteDash(id) {
        const rest = allDashes.filter(d => d.id !== id)
        saveDashList(rest)
        if (currentId === id) {
            const next = rest.find(d => !d.hidden) || rest[0]
            setShown(next ? next.id : "")
        }
        if (rest.length === 0) editing = false
    }
    // Hidden: kept, but left out of the swipe. The last one shown can't be hidden (Storage
    // offers it only while another is shown).
    function hideDash(id, hidden) {
        saveDashList(allDashes.map(d => {
            if (d.id !== id) return d
            const c = Object.assign({}, d)
            if (hidden) c.hidden = true
            else delete c.hidden
            return c
        }))
        if (hidden && currentId === id) {
            const next = allDashes.find(d => !d.hidden && d.id !== id)
            if (next) setShown(next.id)
        }
    }
    // Dashboards from a file, after these; how many were added.
    function importDashes(list) {
        const r = rule("with_imported", { "dashes": allDashes, "incoming": list })
        if (r.added > 0) saveDashList(r.list)
        return r
    }
    function showDash(id) {
        setShown(id)
        window.page = "dashboard"
    }
    // ---- The chart tiles (two a dashboard at most): the one in use, and where
    // it is in the window, for what the window draws over it as over the Chart page's (Main.qml's
    // chartArea: the tap panel, the route bar, cards and chips). ----
    // Every chart tile made (several for a moment while a dashboard loads or changes).
    property var chartBoxes: []
    // The current dashboard's, placed on the board, in the order they were made.
    readonly property var dashChartBoxes: chartBoxes.filter(b => !!b.tile && b.tile.key === (dash ? dash.id : "") + "/" + b.tile.tid)
    // The chart tile last touched; the first one until one is.
    property string activeChartTid: ""
    readonly property var chartBox: {
        const here = dashChartBoxes
        return here.find(b => b.tile.tid === activeChartTid) || (here.length > 0 ? here[0] : null)
    }
    function chartBoxOf(tid) { return dashChartBoxes.find(b => b.tile.tid === tid) || null }
    readonly property int chartCount: tiles.filter(t => t.type === "chart").length
    readonly property var chartView: chartBox ? chartBox.chart : null
    readonly property rect chartRect: chartRectOf(chartBox)
    function chartRectOf(b) {
        const v = b ? b.chart : null
        if (!v || !b.tile) return Qt.rect(0, 0, 0, 0)
        // What moves it: the tile's place and size, the board's slide and scale, the page's place.
        // (The map's own height too: its timeline opening pushes it up.)
        const moves = [b.tile.x, b.tile.y, b.tile.width, b.tile.height, board.x, board.y, page.boardScale, page.editShift,
                       page.x, page.y, page.width, page.height, v.height]
        const a = v.mapToItem(window.contentItem, 0, 0)
        const z = v.mapToItem(window.contentItem, v.width, v.height)
        return Qt.rect(a.x, a.y, z.x - a.x, z.y - a.y)
    }
    // What's been changed on a chart tile itself since its dashboard opened (its wind; with its
    // own layers, its Layers), by tile id: {"t3": {"wind": true, "ais": false}}. Not saved (as
    // Android's chartsNow: the dashboard looks the way the user made it whenever it first
    // appears): gone when another dashboard or page shows, or editing starts; a tile's setup is
    // what's kept.
    property var chartsNow: ({})
    property string chartsNowDash: ""
    function setChartLayer(key, value) {
        if (!chartBox || !chartBox.tile) return
        const tid = chartBox.tile.tid
        const all = Object.assign({}, chartsNow)
        all[tid] = Object.assign({}, all[tid] || {})
        all[tid][key] = value
        chartsNow = all
    }
    // The layers a chart tile's map shows: its own (as changed since it opened) or, with none, the
    // Chart page's (ChartView falls back to them); its wind always its own (docs/10 §10.12).
    function chartLayersOf(tid, ownJson, windSaved) {
        const own = JSON.parse(ownJson || "null")
        const now = chartsNow[tid] || {}
        const l = { "wind": now.wind ?? windSaved, "wind_drawn": true }
        if (own) for (const k of ["ais", "tides", "currents"]) l[k] = now[k] ?? (own[k] ?? (k === "ais"))
        return l
    }

    // ---- Locked: the controls overlay (docs/10 §10.12), shown by a tap, fading after a few
    // seconds without one. Unlocked: editing. Leaving the page locks it. ----
    property bool editing: false
    property bool controlsShown: false
    onShownChanged: if (!shown) { editing = false; controlsShown = false; resetting = false; closeDialogs(); chartsNow = ({}) }
    onEditingChanged: { controlsShown = false; resetting = false; closeDialogs(); if (editing) chartsNow = ({}) }
    // Resetting lows and highs: the tiles showing them marked, a tap on one asks.
    property bool resetting: false
    property var resetAsk: null
    readonly property var rangeTiles: tiles.filter(t => (t.type === "number" || t.type === "percent") && !!t.minmax)
    onRangeTilesChanged: if (rangeTiles.length === 0) resetting = false
    // Test hook (--page dashboard/<tile>[/<path>]): unlocked, a tile's setup open, a bar's too.
    property var testParts: []
    function testOpen(parts) { testParts = parts; testTimer.start() }
    // Tried until the dashboard's tiles are there (the settings come a moment after the start).
    Timer {
        id: testTimer
        interval: 500
        repeat: true
        onTriggered: {
            const parts = page.testParts
            if (parts[0] === "style") {
                // "dashboard/style[/tab]": Style open (on that tab), the dashboard unlocked.
                stop()
                page.editing = true
                page.styleTab = parts[1] || "colors"
                page.styleOpen = true
                return
            }
            if (parts[0] === "add") {
                // "dashboard/add": the Add dialog, at the top left cell.
                stop()
                page.editing = true
                page.addAt = { "x": 0, "y": 0 }
                return
            }
            if (!page.tiles.some(t => t.id === parts[0])) return
            stop()
            page.editing = true
            page.openTile(parts[0])
            if (parts.length > 1 && page.tileDraft && page.tileDraft.type === "bars") page.editBar(parts.slice(1).join("/"))
        }
    }
    // Where a drag's finger is, in the page's own coordinates: through the turned picture
    // (ScreenTurn, the F10R). A DragHandler's `translation` is in the window's, unturned, so
    // tiles went a quarter turn off the finger there, as the chart's drags
    // once did. Steps from these, not `translation`.
    function fingerAt(h) { return page.mapFromItem(null, h.centroid.scenePosition) }

    function poke() {
        if (editing) return
        controlsShown = true
        controlsTimer.restart()
    }
    Timer { id: controlsTimer; interval: page.lockHint ? 12000 : 4000; onTriggered: page.controlsShown = false }
    // Getting started's Edit dashboard: the controls come up with the padlock
    // glowing and a word to tap it, so the user learns where editing is.
    property bool lockHint: false
    function showLock() {
        lockHint = true
        poke()
    }
    onControlsShownChanged: {
        if (!controlsShown) lockHint = false
        window.dashControlsUp = controlsShown
    }

    function closeDialogs() {
        choosingValue = false
        tileDraft = null
        addAt = null
        configuring = ""
        renameOpen = false
        removeAsked = false
        newAsked = false
        styleOpen = false
        viewPicking = false
        resetAsk = null
    }
    // A tile's name in the Move view picture: its label, its value's name, or its kind.
    function tileTitle(t) {
        return t.label || t.name || addTitles[t.type] || (t.type === "welcome" ? "Getting started" : "")
    }

    Rectangle {
        anchors.fill: parent
        color: page.backgroundColor
    }
    // The dashboard's picture behind its tiles (Style → Picture), framed as the
    // Style dialog's small screen shows it (PictureFrame): by default the screen filled.
    PictureFrame {
        visible: page.backgroundPicture
        anchors.fill: parent
        source: page.pictureUrl(page.style.picture)
        zoom: page.backgroundFrame[0]
        px: page.backgroundFrame[1]
        py: page.backgroundFrame[2]
    }
    readonly property var backgroundFrame: frameOf(style.picture_frame, 1)
    // A picture kept by the core (pictures.rs), by its name, as a file URL; "" for none.
    function pictureUrl(name) {
        // Only a name the app keeps pictures under ("3f9a0c1d2e4b5a69.jpg"): a shared dashboard
        // file could name any file otherwise.
        if (!name || !core.picturesDir || !/^[0-9a-f]{16}\.[a-z]{3,4}$/.test(name)) return ""
        return "file:///" + (core.picturesDir + "/" + name).replace(/\\/g, "/").replace(/^\//, "")
    }
    // A saved framing, [zoom, px, py] (PictureFrame), checked; else `zoom` (0: all of it) centered.
    function frameOf(f, zoom) {
        const ok = Array.isArray(f) && f.length === 3 && f.every(v => typeof v === "number" && isFinite(v))
        return ok ? [Math.max(0, Math.min(5, f[0])), Math.max(0, Math.min(1, f[1])), Math.max(0, Math.min(1, f[2]))]
                  : [zoom || 0, 0.5, 0.5]
    }
    // What a picture being chosen is for: "tile" (an Image tile's setup) or "background".
    property string pictureFor: ""
    PicturePicker {
        id: picturePicker
        app: page.window
        onChosen: (name) => {
            // A new background picture is the background at once (a fresh one framed anew).
            if (page.pictureFor === "background") page.setStyles({ "picture": name, "background": "picture", "picture_frame": null })
            else if (page.tileDraft && page.tileDraft.type === "image") {
                page.setDraft("picture", name)
                page.setDraft("frame", null)
            }
            page.pictureFor = ""
        }
    }

    // ---- Swiping between dashboards (on tiles and empty cells; a chart and the timeline take their
    // own drags) ----
    property real swipe: 0
    // A finger (or the mouse) is down on a chart tile or the timeline: its drags are its own.
    property bool chartTouched: false
    // Not on a card the window draws over the dashboard (the tap card: its tide's and current's
    // curves, its list): the swipe's area
    // leaves them out, so a drag there is never a swipe's, and the curve gets it.
    function onCard(x, y) {
        for (const card of [window.explainPanelItem, window.watchListItem]) {
            if (card && card.visible && card.contains(card.mapFromItem(page, x, y))) return true
        }
        return false
    }
    Item {
        id: swipeArea
        anchors.fill: parent
        containmentMask: QtObject {
            function contains(point: point): bool {
                return point.x >= 0 && point.y >= 0 && point.x <= swipeArea.width && point.y <= swipeArea.height
                    && !page.onCard(point.x, point.y)
            }
        }
        DragHandler {
            id: swiper
            target: null
            property point start
            // Not while a finger is on a chart: its drags are the chart's, and a sideways one would
            // switch dashboards.
            // Nor while a route point is dragged on a chart tile, and it never takes a finger from
            // a chart's own handlers.
            enabled: !page.editing && !page.dialogOpen && page.dashes.length > 1 && !page.chartTouched
                     && !page.chartBoxes.some(b => b.chart && b.chart.routeDragging)
            grabPermissions: PointerHandler.CanTakeOverFromItems | PointerHandler.ApprovesTakeOverByAnything
            xAxis.enabled: true
            yAxis.enabled: false
            // Taken over (a route point's drag got the finger): no switch.
            property bool cancelled: false
            onCanceled: {
                cancelled = true
                page.swipe = 0
            }
            onActiveChanged: {
                if (active) { cancelled = false; start = page.fingerAt(swiper); return }
                // How far it went.
                const dx = page.swipe
                if (!cancelled && Math.abs(dx) > Math.min(160, page.width * 0.2)) slideTo(dx < 0 ? 1 : -1)
                else page.swipe = 0
            }
            onCentroidChanged: if (active) page.swipe = page.fingerAt(swiper).x - start.x
        }
    }
    // Slide out, show the next one, slide it in from the other side.
    property int slideDir: 0
    function slideTo(dir) {
        slideDir = dir
        slideOut.to = -dir * width
        slideOut.start()
    }
    NumberAnimation {
        id: slideOut
        target: page; property: "swipe"; duration: 140; easing.type: Easing.InQuad
        onFinished: {
            page.show(page.index + page.slideDir)
            page.swipe = page.slideDir * page.width
            slideIn.start()
        }
    }
    NumberAnimation { id: slideIn; target: page; property: "swipe"; to: 0; duration: 180; easing.type: Easing.OutQuad }

    // ---- The board: the grid and its tiles. Smaller while editing, to make room for the edit
    // bar above it (the layout itself doesn't change). ----
    readonly property real editBarHeight: 64
    // How much the board is shrunk while editing: to make room for the edit bar, and (as on
    // Android) so the whole of a dashboard bigger than the screen fits, every
    // tile and handle in reach, with a dashed line where the screen's edge falls; Move view
    // (locked) chooses the part shown.
    readonly property real editScale: Math.min(1, (height - editBarHeight - 8) / Math.max(1, grid.rows * grid.cellH + 2 * pad),
                                               width / Math.max(1, grid.cols * grid.cellW + 2 * pad))
    property real boardScale: editing ? editScale : 1
    Behavior on boardScale { NumberAnimation { duration: 150 } }
    // How far into editing the board is, 0 to 1, as its scale animates: it moves under the edit
    // bar, centered across, as it shrinks.
    readonly property real editShift: editScale < 1 ? Math.max(0, Math.min(1, (1 - boardScale) / (1 - editScale))) : (editing ? 1 : 0)
    // A dashboard bigger than the screen is the whole of it, slid so the part chosen shows
    // (not scaled down; `offset`, the cell at the screen's top left). The
    // page clips it then, or it would be drawn over the rail.
    clip: offset[0] > 0 || offset[1] > 0
    Item {
        id: board
        width: page.grid.cols * page.grid.cellW
        height: page.grid.rows * page.grid.cellH
        x: page.pad + page.swipe - page.offset[0] * page.grid.cellW
        y: page.pad - page.offset[1] * page.grid.cellH
        // Smaller while editing, under the edit bar and centered across.
        transform: [
            Scale { xScale: page.boardScale; yScale: page.boardScale },
            Translate {
                x: page.editShift * ((page.width - page.grid.cols * page.grid.cellW * page.editScale) / 2 - page.pad)
                y: page.editShift * (page.editBarHeight + 4 + page.pad * page.editScale - page.pad)
            }
        ]

        // A tap on an empty spot: the controls (locked), or Add a tile there (unlocked).
        TapHandler {
            onTapped: (eventPoint) => {
                const p = eventPoint.position
                const x = Math.floor(p.x / page.grid.cellW), y = Math.floor(p.y / page.grid.cellH)
                // A tap on a chart is the chart's, locked or not; on the
                // Follow route and crew overboard tiles, their button's.
                if (!page.editing && page.tiles.some(t => ["chart", "follow", "mob"].includes(t.type) && x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h))
                    return
                // Only an empty cell: a tap on a tile is the tile's (set it up).
                if (!page.editing) {
                    if (page.resetting) page.resetting = false
                    else page.poke()
                    return
                }
                if (page.fits(page.tiles, page.grid.cols, page.grid.rows, x, y, 1, 1)) page.addAt = { "x": x, "y": y }
            }
        }

        // The cells, drawn while editing.
        Canvas {
            id: cells
            anchors.fill: parent
            visible: page.editing
            onPaint: {
                const c = getContext("2d")
                c.reset()
                c.strokeStyle = Theme.c("#b8c1c9")
                c.lineWidth = 1
                c.setLineDash([3, 4])
                c.beginPath()
                for (let i = 1; i < page.grid.cols; i++) {
                    const x = Math.round(i * page.grid.cellW) + 0.5
                    c.moveTo(x, 0); c.lineTo(x, height)
                }
                for (let j = 1; j < page.grid.rows; j++) {
                    const y = Math.round(j * page.grid.cellH) + 0.5
                    c.moveTo(0, y); c.lineTo(width, y)
                }
                c.stroke()
            }
            Connections {
                target: page
                function onGridChanged() { cells.requestPaint() }
                function onEditingChanged() { cells.requestPaint() }
            }
            Connections {
                target: Theme
                function onPaletteChanged() { cells.requestPaint() }
            }
        }

        Text {
            visible: page.tiles.length === 0 && !page.editing
            anchors.centerIn: parent
            width: parent.width - 64
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: "This dashboard is empty. Tap, then the padlock, to add tiles."
            font.pixelSize: 18
            color: Theme.c("#5b6670")
        }

        // Three layers over the board, each a Repeater on the same tiles: the tiles; then, while
        // editing, each tile's shading, tap and drag; then on top of everything its ✕ and resize
        // corner, which sit across the tile's corners and so over its neighbours. The first two
        // are cut off at the board's edge: a tile across it shows cut.
        // The tiles take no input while a dialog is open (on the F10R: a finger
        // scrolling a tile's setup panned the chart tile behind it). A map takes a touch directly,
        // ahead of the dialog's list, which scrolls only when nothing under it took the touch.
        Item {
          anchors.fill: parent
          clip: true
          enabled: !page.dialogOpen
          Repeater {
            model: tileModel
            delegate: TileBox {
                id: tileItem
                // Scaled down to fit a smaller window, a tile can be smaller
                // than its kind's least size: what doesn't fit stays inside it. The tile itself
                // only: the ✕ and resize corner (the layer above) sit across its corners. (The
                // chart clips itself.)
                clip: type !== "chart"
                // Who worked out what it shows, marked in its corner; nothing for a value from the
                // instruments (FR-DAT-015).
                readonly property string mark: L.markOf(L.markedValues(type, tshape, tsource, path, talso, page.boatValues))
                readonly property real markRoom: mark === "" ? 0 : sourceMark.width + 6
                Loader {
                    anchors.fill: parent
                    sourceComponent: tileKinds.component(tileItem.type, tileItem.tshape)
                    // The delegate can't see `tileItem`'s required properties: `tile` is set on the loaded
                    // item for it.
                    onLoaded: item.tile = tileItem
                }
                SourceIcon {
                    id: sourceMark
                    visible: tileItem.mark !== ""
                    origin: tileItem.mark
                    color: Theme.at("#5b6670", page.tilePalette, false)
                    width: Math.max(13, Math.min(18, Math.min(tileItem.width, tileItem.height) * 0.09))
                    height: width
                    anchors { right: parent.right; bottom: parent.bottom; margins: 8 + page.tileBorder }
                }
            }
          }
        }
        // Resetting: each tile showing a lowest and highest marked, a tap on one asks to reset it.
        Item {
          anchors.fill: parent
          clip: true
          visible: page.resetting && !page.editing
          Repeater {
            model: tileModel
            delegate: TileBox {
                id: resetBox
                visible: tminmax && (type === "number" || type === "percent")
                Rectangle {
                    anchors.fill: parent
                    radius: page.tileRadius
                    color: Theme.keep("#26ea580c")
                    border.color: Theme.keep("#ea580c")
                    border.width: 4
                }
                Rectangle {
                    anchors.centerIn: parent
                    width: resetTapText.implicitWidth + 28
                    height: 40
                    radius: 20
                    color: Theme.keep("#ea580c")
                    Text {
                        id: resetTapText
                        anchors.centerIn: parent
                        text: "Tap to reset"
                        font.pixelSize: 17
                        font.bold: true
                        color: Theme.keep("#ffffff")
                    }
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: {
                        const t = page.tiles.find(x => x.id === resetBox.tid)
                        if (!t) return
                        const v = core.boatValues.find(x => x.path === t.path)
                        page.resetAsk = { "path": t.path, "name": t.label || (v ? v.name : page.nameOf(t.path)) }
                    }
                }
            }
          }
        }
        // Editing a tile: drag to move it, a tap to set it up. Over
        // the tile, so the chart under it takes nothing meanwhile. Off while a dialog is open
        // (on the F10R: a finger scrolling a tile's setup moved the tile behind
        // it; the move takes a finger from items, the dialog's list among them).
        Item {
          anchors.fill: parent
          clip: true
          enabled: !page.dialogOpen
          Repeater {
            model: tileModel
            delegate: TileBox {
                id: editBox
                visible: page.editing
                // Not its corners, where the ✕ and the resize corner are (a press there reaches
                // both this and the corner's drag, and the outline jumps between a move and a
                // resize). Handlers take only what their item contains().
                // The corners left out are the handles' whole touch areas: on a touch screen a
                // finger's small slide at the ✕'s edge would be this tile's drag.
                containmentMask: QtObject {
                    function contains(point: point): bool {
                        if (point.x < 0 || point.y < 0 || point.x > editBox.width || point.y > editBox.height)
                            return false
                        const c = page.handleCorner(editBox.width, editBox.height)
                        if (point.x < c && point.y < c) return false
                        if (point.x > editBox.width - c && point.y > editBox.height - c) return false
                        return true
                    }
                }
                Rectangle {
                    anchors.fill: parent
                    radius: page.tileRadius
                    color: Theme.keep("#331e2a33")
                    border.color: Theme.keep("#1e2a33")
                    border.width: 2
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: page.openTile(editBox.tid)
                }
                DragHandler {
                    id: moveDrag
                    target: null
                    // Takes the drag from the tile's tap (which holds the press), and gives way to
                    // a resize corner that overlaps it (a neighbour's). Taking over only from items
                    // left the tap holding it: tiles couldn't be moved.
                    grabPermissions: PointerHandler.CanTakeOverFromItems | PointerHandler.CanTakeOverFromHandlersOfDifferentType
                                     | PointerHandler.ApprovesTakeOverByAnything
                    property point from
                    property point start
                    onActiveChanged: {
                        if (active) {
                            from = Qt.point(editBox.cx, editBox.cy)
                            start = page.fingerAt(moveDrag)
                            return
                        }
                        page.dropWanted(editBox.tid, "move")
                    }
                    onCentroidChanged: {
                        if (!active) return
                        // The finger's movement in the page's pixels: the board is shrunk
                        // while editing, so divided by its scale.
                        const p = page.fingerAt(moveDrag)
                        page.want(editBox.tid, "move",
                                  Math.max(0, Math.min(page.grid.cols - editBox.cw, from.x + Math.round((p.x - start.x) / page.boardScale / page.grid.cellW))),
                                  Math.max(0, Math.min(page.grid.rows - editBox.ch, from.y + Math.round((p.y - start.y) / page.boardScale / page.grid.cellH))),
                                  editBox.cw, editBox.ch)
                    }
                }
            }
          }
        }
        // Editing a dashboard bigger than the screen: a dashed line where the screen's edge
        // falls, over the tiles (and under their handles).
        Canvas {
            id: screenEdge
            anchors.fill: parent
            visible: page.editing && page.oversized
            onPaint: {
                const c = getContext("2d")
                c.reset()
                c.setLineDash([4, 3])
                c.strokeStyle = Theme.keep("#ea580c")
                c.lineWidth = 3 / Math.max(0.25, page.editScale)
                c.strokeRect(0, 0, page.screenGrid.cols * page.grid.cellW, page.screenGrid.rows * page.grid.cellH)
            }
            Connections {
                target: page
                function onGridChanged() { screenEdge.requestPaint() }
                function onScreenGridChanged() { screenEdge.requestPaint() }
                function onEditScaleChanged() { screenEdge.requestPaint() }
                function onEditingChanged() { screenEdge.requestPaint() }
            }
            Connections {
                target: Theme
                function onPaletteChanged() { screenEdge.requestPaint() }
            }
        }
        Repeater {
            model: tileModel
            delegate: TileBox {
                id: handleBox
                // Not while a dialog is open, as the tiles' moves.
                enabled: !page.dialogOpen
                // Not for a tile past the edge (not shown).
                visible: page.editing && cx < page.grid.cols && cy < page.grid.rows
                // The handles sit just inside the tile's corners: across them, a tile's resize
                // corner and its neighbor's ✕ would pile up where tiles meet.
                readonly property real inset: page.handleInset
                readonly property real corner: page.handleCorner(width, height)
                // Remove, in the top-left corner: the whole corner takes the tap, not only the
                // circle drawn.
                Item {
                    width: handleBox.corner; height: handleBox.corner
                    Rectangle {
                        x: handleBox.inset
                        y: handleBox.inset
                        width: page.handleSize; height: width; radius: width / 2
                        color: Theme.keep("#b91c1c")
                        border.color: Theme.keep("#ffffff")
                        border.width: 2
                        Text { anchors.centerIn: parent; text: "✕"; font.pixelSize: parent.width * 0.47; font.bold: true; color: Theme.keep("#ffffff") }
                    }
                    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.removeTile(handleBox.tid) }
                }
                // Resize, in the bottom-right corner, its whole corner too, and past it across the
                // gap: a finger aimed at the corner often lands just outside the tile, on its
                // neighbor, which would move instead. Drawn above the tiles, so it gets those
                // presses first.
                Item {
                    x: parent.width - handleBox.corner
                    y: parent.height - handleBox.corner
                    width: handleBox.corner + page.handleReach; height: width
                  Rectangle {
                    x: handleBox.corner - width - handleBox.inset
                    y: handleBox.corner - height - handleBox.inset
                    width: page.handleSize; height: width; radius: 8
                    color: Theme.keep("#1e2a33")
                    border.color: Theme.keep("#ffffff")
                    border.width: 2
                    Canvas {
                        anchors.fill: parent
                        readonly property color ink: Theme.keep("#ffffff")
                        onInkChanged: requestPaint()
                        onWidthChanged: requestPaint()
                        onPaint: {
                            const c = getContext("2d")
                            const k = width / 36
                            c.reset()
                            c.strokeStyle = ink
                            c.lineWidth = 2.5 * k
                            c.lineCap = "round"
                            c.beginPath()
                            c.moveTo(10 * k, 26 * k); c.lineTo(26 * k, 10 * k)
                            c.moveTo(18 * k, 26 * k); c.lineTo(26 * k, 18 * k)
                            c.stroke()
                        }
                    }
                  }
                    DragHandler {
                        id: resizeDrag
                        target: null
                        grabPermissions: PointerHandler.CanTakeOverFromAnything
                        property point from
                        property point start
                        onActiveChanged: {
                            if (active) {
                                from = Qt.point(handleBox.cw, handleBox.ch)
                                start = page.fingerAt(resizeDrag)
                                return
                            }
                            page.dropWanted(handleBox.tid, "resize")
                        }
                        onCentroidChanged: {
                            if (!active) return
                            const k = page.kindOf(handleBox.type)
                            const p = page.fingerAt(resizeDrag)
                            page.want(handleBox.tid, "resize", handleBox.cx, handleBox.cy,
                                      Math.max(k.min[0], Math.min(page.grid.cols - handleBox.cx, from.x + Math.round((p.x - start.x) / page.boardScale / page.grid.cellW))),
                                      Math.max(k.min[1], Math.min(page.grid.rows - handleBox.cy, from.y + Math.round((p.y - start.y) / page.boardScale / page.grid.cellH))))
                        }
                    }
                }
            }
        }
        // Where a drag would put a tile: green if it fits there, red if not (it goes back).
        Rectangle {
            visible: !!page.wanted
            readonly property real gap: page.tileGap / 2
            x: page.wanted ? page.wanted.x * page.grid.cellW + gap : 0
            y: page.wanted ? page.wanted.y * page.grid.cellH + gap : 0
            width: page.wanted ? page.wanted.w * page.grid.cellW - 2 * gap : 0
            height: page.wanted ? page.wanted.h * page.grid.cellH - 2 * gap : 0
            radius: page.tileRadius
            color: page.wantedFree ? Theme.keep("#3316a34a") : Theme.keep("#33dc2626")
            border.color: page.wantedFree ? Theme.keep("#16a34a") : Theme.keep("#dc2626")
            border.width: 3
        }
    }

    // A drag in edit mode: where it would put the tile ({id, kind: "move" or "resize", x, y, w,
    // h}), and whether that's free.
    property var wanted: null
    readonly property bool wantedFree: !!wanted
        && fits(tiles, grid.cols, grid.rows, wanted.x, wanted.y, wanted.w, wanted.h, wanted.id)
    function want(id, kind, x, y, w, h) {
        if (!wanted || wanted.id !== id || wanted.kind !== kind || wanted.x !== x || wanted.y !== y
                || wanted.w !== w || wanted.h !== h)
            wanted = { "id": id, "kind": kind, "x": x, "y": y, "w": w, "h": h }
    }
    // The drag ended: the tile goes there if it's free, else stays (docs/10 §10.6: a move that
    // would overlap is refused, not pushed around). Only the drag that set it: a move that gave
    // way to a resize corner leaves the resize alone.
    function dropWanted(id, kind) {
        const w = wanted
        if (!w || w.id !== id) return
        wanted = null
        if (w.kind !== kind) return
        const t = tiles.find(x => x.id === id)
        if (!t || !fits(tiles, grid.cols, grid.rows, w.x, w.y, w.w, w.h, id)) return
        if (t.x !== w.x || t.y !== w.y || t.w !== w.w || t.h !== w.h)
            changeTile(id, { "x": w.x, "y": w.y, "w": w.w, "h": w.h })
    }

    // A tile's place on the board, from the model's cells: each layer's delegate.
    component TileBox: Item {
        required property string key
        required property string tid
        required property string type
        required property int cx
        required property int cy
        required property int cw
        required property int ch
        required property string path
        required property string layers
        required property string tname
        required property string tshort
        required property string tlabel
        required property string tshape
        required property string tsource
        required property string talso
        required property string tpaths
        required property string tlabels
        required property real tredline
        required property string twarn
        // A number shown as a needle: its scale's ends and colored bands (SI units, as values
        // come), and whether the lowest and highest are shown.
        required property string tscale
        required property string tbands
        required property string tminmax
        // Seconds the value is averaged over; 0: not.
        required property int taverage
        // A graph: seconds between its points, and its value's kind (for its units before it's sent).
        required property int tevery
        required property int tpoints
        required property string tnumber
        // A text tile's size in pixels (0: as large as fits).
        required property int tsize
        // A text tile drawn without its box (border and background), on the dashboard itself.
        required property bool tbox
        required property string tkind
        // A chart tile: the planned route drawn, and the route's details along its top.
        required property bool troute
        required property bool troutebar
        required property bool tspeed
        required property bool ttimeline
        // Its zoom buttons, and its follow buttons.
        required property bool tzoom
        required property bool tfollow
        required property bool tinfocard
        required property bool twindbutton
        required property bool tmob
        required property bool twind
        // The sun and moon tiles' time zone (zoneOffsetAt): the boat's unless set.
        required property string tzone
        required property string ttext
        required property string tpicture
        // A Picture tile's framing, [zoom, px, py] (PictureFrame), or null: all of it.
        required property string tframe
        required property bool tlayersbutton
        // The anchor tile: the chart behind its circle.
        required property bool tchart
        readonly property real gap: page.tileGap / 2
        // On whole pixels: cells are stretched to fill the page, and a map at a fraction of a
        // pixel showed a line of itself past its tile's rounded edge.
        x: Math.round(cx * page.grid.cellW + gap)
        y: Math.round(cy * page.grid.cellH + gap)
        width: Math.round((cx + cw) * page.grid.cellW - gap) - x
        height: Math.round((cy + ch) * page.grid.cellH - gap) - y
    }

    DashTiles { id: tileKinds; page: page }
    // The values graphed are sampled by the core each second while the app
    // runs (graphs.rs): for each, a ring per spacing (1, 10, 30 or 60 s) of `graphPoints`
    // samples, 12 minutes at a second up to 12 hours at a minute.
    readonly property int graphPoints: 720
    // How far back the timeline may go on this dashboard: as far as its graphs' lines go back
    // (none without a graph).
    readonly property real historyBack: {
        core.graphTick
        let most = 0
        for (const t of tiles)
            if (t.type === "number" && t.shape === "graph") {
                const e = [1, 10, 30, 60].indexOf(t.every) >= 0 ? t.every : 10
                most = Math.max(most, (core.graphPoints(t.path, e).length - 1) * e)
            }
        return most
    }
    // ---- The time, the sun and the moon: calculated, so they follow the
    // timeline (docs/10 §10.7). The sun and moon are the core's sky (sky.rs) where the boat is;
    // "today" is the day the Clock's time falls in, here. ----
    readonly property var sky: core.sky || ({})
    readonly property bool hasSky: sky.at !== undefined
    // ---- Time zones for the sun and moon tiles (the boat's by default) and
    // the clock: "" this device's, "boat" where the boat is (the core's sky.zone), "utc", or a
    // zone's name. ----
    // Its offset from UTC at `unix`, seconds; NaN for this device's own (or the boat's without a
    // position), which JavaScript's Date handles itself.
    function zoneOffsetAt(zone, unix) {
        if (zone === "" || zone === undefined) return NaN
        if (zone === "utc") return 0
        const name = zone === "boat" ? (hasSky ? sky.zone : "") : zone
        if (!name) return NaN
        const r = core.zoneOffset(name, unix * 1000)
        return r.valid ? r.offset_s : NaN
    }
    // "Today" in a zone around `at`: [start, end) in unix seconds.
    function dayIn(zone, at) {
        const off = zoneOffsetAt(zone, at)
        if (isNaN(off)) {
            const d = new Date(at * 1000)
            return [new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() / 1000,
                    new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1).getTime() / 1000]
        }
        return Times.zoneDay(at, t => zoneOffsetAt(zone, t))
    }
    // A sky event of today in that zone (NaN if none).
    function skyTimeIn(kind, zone) {
        if (!hasSky) return NaN
        const day = dayIn(zone, sky.at)
        return L.eventIn(sky.events, kind, day[0], day[1])
    }
    // A time of day in that zone, "07:21"; "--" for none.
    function timeIn(zone, unix) {
        if (isNaN(unix)) return "--"
        const off = zoneOffsetAt(zone, unix)
        if (isNaN(off)) return window.timeOfDay(unix)
        const d = new Date((unix + off) * 1000)
        return window.hmText(d.getUTCHours(), d.getUTCMinutes())
    }
    // A day in that zone, "Thu 26".
    function dayNameIn(zone, unix) {
        const off = zoneOffsetAt(zone, unix)
        if (isNaN(off)) return Qt.formatDate(new Date(unix * 1000), "ddd d")
        const d = new Date((unix + off) * 1000)
        return ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][d.getUTCDay()] + " " + d.getUTCDate()
    }
    // "UTC−8", "UTC+5:30", "UTC" for an offset in seconds.
    function utcText(offset) { return Times.utcText(Math.round(offset / 60)) }
    // Which time a tile shows, in a few words: "Boat time UTC−8", "Paris time UTC+1", "Times in
    // UTC"; "" for this device's (as everything else in the app).
    function zoneLine(zone, unix) {
        if (zone === "" || zone === undefined) return ""
        if (zone === "utc") return "Times in UTC"
        const off = zoneOffsetAt(zone, unix)
        if (isNaN(off)) return zone === "boat" ? "This device's time (no GPS)" : ""
        return (zone === "boat" ? "Boat" : zoneCity(zone)) + " time " + utcText(off)
    }
    // A zone's place in words: "Europe/Paris" is "Paris", "America/Port_of_Spain" "Port of Spain".
    function zoneCity(zone) { return Times.zoneCity(zone) }
    // The clock's time zone being chosen from every zone (its setup's "Choose a zone").
    property bool zonePicking: false
    property var zoneList: []
    property string zoneSearch: ""
    readonly property var zoneRows: {
        const q = zoneSearch.trim().toLowerCase().replace(/ /g, "_")
        return q === "" ? zoneList : zoneList.filter(z => z.toLowerCase().indexOf(q) >= 0)
    }
    // The draft's field the zone chosen goes in: the clock's look ("shape"), the sun's and moon's
    // "zone".
    property string zonePickKey: "shape"
    function openZonePicker(key) {
        zonePickKey = key || "shape"
        if (zoneList.length === 0) zoneList = core.zoneNames()
        zoneSearch = ""
        zonePicking = true
    }
    ZonePicker { page: page }
    // The sun's path across today's sky, and day and night along a bar: the
    // sky's heights for the day in the tile's time zone (sky.rs, DashLayout.sunPathIn).
    function sunDay(zone) {
        if (!hasSky) return { "day": [NaN, NaN], "samples": [] }
        const day = dayIn(zone, sky.at)
        return { "day": day, "samples": L.sunPathIn(sky.sun_path, sky.sun_path_from, sky.sun_path_step_s, day[0], day[1]) }
    }

    // ---- A value in the user's units: {text, unit} (docs/10 §10.4: a tile never hard-codes
    // knots or feet). Values come in SI units; the core writes them. ----
    function valueText(v) {
        if (!v || v.value === null || v.value === undefined) return { "text": "--", "unit": "" }
        if (v.kind === "text" || typeof v.value !== "number") return { "text": String(v.value), "unit": "" }
        return window.shownValue(v.kind, v.path || "", v.value)
    }
    // A distance as the dashboard writes it, to a tenth: "3.2 nm".
    function distanceText(m) {
        const d = window.shownValue("distance", "", m)
        return d.text + " " + d.unit
    }
    // A kind's unit as a line, shown = SI × factor + offset (with its symbol): for a needle's
    // scale typed in the user's units and kept in SI.
    function unitConv(kind) { return window.unitLine(kind) }
    function shownOf(kind, si) { const u = unitConv(kind); return si * u.factor + u.offset }
    function siOf(kind, shown) { const u = unitConv(kind); return (shown - u.offset) / u.factor }
    // A needle's scale before it's set up (SI): what suits the kind, with the usual bands for a
    // battery's voltage and an engine's red line; widened for a value already beyond it.
    // (The core's gauge_start.)
    function gaugeStart(path, kind, now) {
        return rule("gauge_start", { "path": path, "kind": kind, "now": typeof now === "number" ? now : null })
    }
    // "Min 3.2 · Max 7.8 ft": a value's lowest and highest since a reset, in its units; `which`
    // "low", "high" or "both".
    function rangeLine(v, which) {
        if (!v || typeof v.low !== "number" || typeof v.high !== "number" || !which) return []
        const a = valueText(Object.assign({}, v, { "value": v.low }))
        const b = valueText(Object.assign({}, v, { "value": v.high }))
        const unit = b.side ? "" : b.unit
        const u = unit ? " " + unit : ""
        if (which === "low") return ["Min " + a.text + u, "Min " + a.text]
        if (which === "high") return ["Max " + b.text + u, "Max " + b.text]
        // Shorter forms for a narrow tile ("2.8 - 3.8").
        // "to" before a negative number: "-1.3 – -1.0" reads badly.
        const dash = b.text.charAt(0) === "-" ? " to " : " – "
        return ["Min " + a.text + " · Max " + b.text + u, a.text + dash + b.text + u, a.text + dash + b.text]
    }
    // Bars for values: each one's label, level and limit (`limitOf(path)`: {side, level}).
    function barsOf(paths, labels, limitOf, values) {
        return paths.map(p => {
            const v = values.find(x => x.path === p)
            const r = limitOf(p)
            const s = valueText(v)
            return { "label": labels[p] ? labels[p] : shortLabels && v && v.short ? v.short : L.barLabel(v ? v.name : nameOf(p)),
                     "fraction": v && typeof v.value === "number" ? Math.max(0, Math.min(1, v.value)) : -1,
                     "text": s.text === "--" ? "--" : s.text + s.unit,
                     "side": r.side || "", "level": typeof r.level === "number" ? r.level : 25,
                     "stale": (!!v && v.stale) }
        })
    }
    // The setup's "Show as" pictures drawn with the value chosen, not a made-up one: its name,
    // its value now (a needle's mid-scale before it's sent), the scale, bands and limit as set up
    // so far. Null: the pictures' own samples.
    readonly property var draftSample: {
        if (!tileDraft) return null
        if (tileDraft.type === "bars") {
            if (!(tileDraft.paths || []).length) return null
            return { "name": tileDraft.label || "Levels",
                     "bars": barsOf(tileDraft.paths, tileDraft.labels || {}, p => (tileDraft.limits || {})[p] || {}, core.boatValues) }
        }
        if (!draftRangeable) return null
        const v = core.boatValues.find(x => x.path === tileDraft.path)
        const name = tileDraft.label || (shortLabels && v && v.short ? v.short : v ? v.name : tileDraft.name)
        if (tileDraft.type === "percent") {
            const f = v && typeof v.value === "number" ? Math.max(0, Math.min(1, v.value)) : 0.6
            return { "name": name, "fraction": f, "text": String(Math.round(f * 100)), "unit": "%",
                     "side": tileDraft.side || "", "level": typeof tileDraft.level === "number" ? tileDraft.level : 25 }
        }
        const g = draftScale
        if (!g) return null
        const si = v && typeof v.value === "number" ? v.value : siOf(g.kind, g.lo + 0.6 * (g.hi - g.lo))
        const s = valueText({ "kind": g.kind, "path": tileDraft.path, "value": si })
        return { "name": name, "text": s.text, "unit": s.unit, "value": shownOf(g.kind, si),
                 "lo": Math.min(g.lo, g.hi), "hi": Math.max(g.lo, g.hi), "bands": g.bands }
    }
    // A value's name when the boat isn't sending it (yet): the usual ones.
    function nameOf(path) { return rule("name_from_path", { "path": path }) || "" }
    // Whether the boat is half a kilometre or more from where a tile last asked (its tide or
    // current is asked again).
    function movedFrom(lat, lon) {
        if (isNaN(lat) || !core.hasPosition) return false
        return core.metresBetween(lat, lon, core.latitude, core.longitude) > 500
    }

    // ---- Locked: the controls (docs/10 §10.12): ◀ the name and dots ▶, and the padlock ----
    Rectangle {
        id: controls
        // Over everything on the dashboard, the window's cards and wind box on a chart tile too,
        // which the page (under them) can't do: drawn in the window, at the
        // page's bottom middle, by x and y: anchors only reach the item's
        // new `parent`.
        parent: page.window.contentItem
        z: 30
        visible: opacity > 0
        opacity: page.controlsShown && !page.editing && page.visible ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 200 } }
        x: page.x + (page.width - width) / 2
        y: page.y + page.height - height - 16
        width: controlsRow.implicitWidth + 16
        height: 72
        radius: 36
        // Solid, with a dark edge and a shadow, so it stands out over tiles and charts alike
        //.
        color: Theme.c("#ffffff")
        border.color: Theme.c("#1e2a33")
        border.width: 2
        // The shadow: soft layers under the bar (a child with a negative z draws under its parent).
        Repeater {
            model: [{ "d": 2, "y": 3, "c": "#30000000" }, { "d": 6, "y": 5, "c": "#18000000" }]
            Rectangle {
                required property var modelData
                z: -1
                x: -modelData.d
                y: modelData.y - modelData.d
                width: controls.width + 2 * modelData.d
                height: controls.height + 2 * modelData.d
                radius: height / 2
                color: Theme.keep(modelData.c)
            }
        }
        // A tap on the bar's own background keeps it up.
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.poke() }
        Row {
            id: controlsRow
            anchors.centerIn: parent
            spacing: 8
            MapButton {
                anchors.verticalCenter: parent.verticalCenter
                accessibleName: "Previous dashboard"
                opacity: page.dashes.length > 1 ? 1 : 0.35
                onTapped: { page.poke(); if (page.dashes.length > 1) page.slideTo(-1) }
                Text { anchors.centerIn: parent; text: "◀"; font.pixelSize: 20; color: parent.ink }
            }
            Column {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(140, nameLabel.implicitWidth + 16)
                spacing: 6
                Text {
                    id: nameLabel
                    anchors.horizontalCenter: parent.horizontalCenter
                    textFormat: Text.PlainText
                    text: page.dash ? page.dash.name : ""
                    font.pixelSize: 18
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Row {
                    anchors.horizontalCenter: parent.horizontalCenter
                    spacing: 6
                    Repeater {
                        model: page.dashes.length
                        Rectangle {
                            required property int index
                            width: 8; height: 8; radius: 4
                            color: index === page.index ? Theme.c("#1e2a33") : Theme.c("#b8c1c9")
                        }
                    }
                }
            }
            MapButton {
                anchors.verticalCenter: parent.verticalCenter
                accessibleName: "Next dashboard"
                opacity: page.dashes.length > 1 ? 1 : 0.35
                onTapped: { page.poke(); if (page.dashes.length > 1) page.slideTo(1) }
                Text { anchors.centerIn: parent; text: "▶"; font.pixelSize: 20; color: parent.ink }
            }
            Rectangle { width: 1; height: 40; color: Theme.c("#d5dbe0"); anchors.verticalCenter: parent.verticalCenter }
            // Reset lows and highs: with a tile showing them, this marks
            // those tiles, and a tap on one resets it (a tap on the tile itself is for the
            // controls, and a drag for swiping to the next dashboard).
            MapButton {
                visible: page.rangeTiles.length > 0
                accessibleName: "Reset lows and highs"
                anchors.verticalCenter: parent.verticalCenter
                onTapped: { page.controlsShown = false; page.resetting = true }
                ResetIcon { anchors.centerIn: parent; ink: parent.ink }
            }
            // Move view, for a dashboard bigger than the screen: the whole, and the part shown.
            MapButton {
                visible: page.oversized
                accessibleName: "Move the view"
                anchors.verticalCenter: parent.verticalCenter
                onTapped: { page.poke(); page.viewPicking = true }
                Rectangle {
                    anchors.centerIn: parent
                    width: 26; height: 20; radius: 3
                    color: "transparent"
                    border.color: parent.ink
                    border.width: 2
                    Rectangle { x: 9; y: 3; width: 12; height: 9; radius: 2; color: Theme.keep("#ea580c") }
                }
            }
            // The padlock: unlock to edit.
            MapButton {
                id: lockButton
                accessibleName: "Edit the dashboard"
                anchors.verticalCenter: parent.verticalCenter
                onTapped: page.editing = true
                Padlock { anchors.centerIn: parent; open: false; ink: lockButton.ink }
                // The glow while hinted: an orange ring that swells and fades, over and over.
                Rectangle {
                    id: lockGlow
                    visible: page.lockHint
                    anchors.centerIn: parent
                    width: parent.width + 12
                    height: width
                    radius: width / 2
                    color: "transparent"
                    border.color: Theme.keep("#ea580c")
                    border.width: 4
                    SequentialAnimation on scale {
                        running: page.lockHint
                        loops: Animation.Infinite
                        NumberAnimation { from: 0.9; to: 1.25; duration: 700; easing.type: Easing.OutQuad }
                        NumberAnimation { from: 1.25; to: 0.9; duration: 700; easing.type: Easing.InQuad }
                    }
                    SequentialAnimation on opacity {
                        running: page.lockHint
                        loops: Animation.Infinite
                        NumberAnimation { from: 1; to: 0.35; duration: 700 }
                        NumberAnimation { from: 0.35; to: 1; duration: 700 }
                    }
                }
            }
        }
        // What to do, over the padlock, pointing at it.
        Rectangle {
            id: lockTip
            visible: page.lockHint
            anchors { bottom: parent.top; bottomMargin: 14; right: parent.right; rightMargin: -8 }
            width: lockTipText.implicitWidth + 32
            height: 48
            radius: 10
            color: Theme.keep("#ea580c")
            Text {
                id: lockTipText
                anchors.centerIn: parent
                text: "Tap the lock to edit this dashboard"
                font.pixelSize: 17
                font.bold: true
                color: Theme.keep("#ffffff")
            }
            // The point, under the padlock's middle.
            Rectangle {
                width: 16; height: 16
                rotation: 45
                color: parent.color
                // The tip's right edge is 8 past the bar's; the padlock is the row's last, 8 in.
                x: lockTip.width - 16 - lockButton.width / 2 - width / 2
                y: parent.height - height / 2 - 1
                z: -1
            }
        }
    }

    // ---- Unlocked: the edit bar, above the shrunk board ----
    Rectangle {
        id: editBar
        visible: page.editing
        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: page.editBarHeight
        color: Theme.c("#ffffff")
        border.color: Theme.c("#d5dbe0")
        Row {
            anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
            spacing: 10
            // The name: tap to rename.
            Rectangle {
                height: 48
                width: Math.min(260, editName.implicitWidth + 52)
                radius: 8
                color: "transparent"
                border.color: Theme.c("#8c96a0")
                Text {
                    id: editName
                    anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                    width: parent.width - 48
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                    text: page.dash ? page.dash.name : ""
                    font.pixelSize: 17
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                // A pencil.
                Canvas {
                    anchors { right: parent.right; rightMargin: 10; verticalCenter: parent.verticalCenter }
                    width: 22; height: 22
                    onPaint: {
                        const c = getContext("2d")
                        c.reset()
                        c.strokeStyle = Theme.c("#5b6670")
                        c.lineWidth = 2
                        c.lineJoin = "round"
                        c.beginPath()
                        c.moveTo(4, 18); c.lineTo(5, 13); c.lineTo(15, 3); c.lineTo(19, 7); c.lineTo(9, 17); c.closePath()
                        c.stroke()
                    }
                }
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.openRename() }
            }
            // (No Add: a tap on an empty space adds a tile there.)
            BarButton { text: "Style"; onClicked: page.styleOpen = true }
            BarButton { text: "New dashboard"; onClicked: page.newAsked = true }
            // Hide, as in Storage: deleting is in Storage → Dashboards, so nothing is lost by a
            // tap here. Not the last one shown.
            BarButton { visible: page.dashes.length > 1; text: "Hide dashboard"; onClicked: page.removeAsked = true }
        }
        // Done: lock again.
        Rectangle {
            id: doneButton
            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
            width: doneRow.implicitWidth + 32
            height: 48
            radius: 8
            color: Theme.c("#1e2a33")
            Row {
                id: doneRow
                anchors.centerIn: parent
                spacing: 8
                Padlock { anchors.verticalCenter: parent.verticalCenter; open: true; ink: Theme.c("#ffffff") }
                Text { anchors.verticalCenter: parent.verticalCenter; text: "Done"; font.pixelSize: 17; color: Theme.c("#ffffff") }
            }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.editing = false }
        }
    }
    Text {
        visible: page.editing && page.tiles.length === 0
        anchors { horizontalCenter: parent.horizontalCenter; top: editBar.bottom; topMargin: 24 }
        text: "Tap an empty space to add a tile."
        font.pixelSize: 17
        color: Theme.c("#5b6670")
    }

    // ---- Dialogs ----
    // Add a tile at a cell ({x, y}), or null.
    property var addAt: null
    // The tile being set up (its id), or "".
    property string configuring: ""
    readonly property var configTile: tiles.find(t => t.id === configuring) || null
    property bool renameOpen: false
    property bool removeAsked: false
    property bool newAsked: false
    property bool styleOpen: false
    // The Move view panel is open (a dashboard bigger than the screen).
    property bool viewPicking: false
    // The number tile's value being chosen: for a new tile (addAt) or a tile being set up.
    property bool choosingValue: false
    // The tile being set up ({type: "number"|"percent", mode: "add"|"edit", path, label, shape,
    // side, level...}), or null; the value list shows only percentages for a percentage.
    property var tileDraft: null
    readonly property string valueFor: tileDraft ? tileDraft.type : "number"
    readonly property bool draftPercent: tileDraft !== null && tileDraft.type === "percent"
    readonly property bool draftWind: tileDraft !== null && tileDraft.type === "wind"
    readonly property bool draftDirection: tileDraft !== null && tileDraft.type === "direction"
    readonly property bool draftBars: tileDraft !== null && tileDraft.type === "bars"
    readonly property bool draftPosition: tileDraft !== null && tileDraft.type === "position"
    readonly property bool draftTide: tileDraft !== null && tileDraft.type === "tide"
    readonly property bool draftEngine: tileDraft !== null && tileDraft.type === "engine"
    readonly property bool draftBattery: tileDraft !== null && tileDraft.type === "battery"
    readonly property bool draftAnchor: tileDraft !== null && tileDraft.type === "anchor"
    readonly property bool draftClock: tileDraft !== null && tileDraft.type === "clock"
    readonly property bool draftSun: tileDraft !== null && tileDraft.type === "sun"
    readonly property bool draftMoon: tileDraft !== null && tileDraft.type === "moon"
    // The tiles whose times are in a time zone of their own choosing (the boat's at first).
    readonly property var zonedTiles: ["sun", "moon", "sunpath", "daylight"]
    readonly property bool draftZoned: tileDraft !== null && zonedTiles.indexOf(tileDraft.type) >= 0
    // The sun path and day-and-night tiles: asked only for a label and the time zone.
    readonly property bool draftSunMore: tileDraft !== null && (tileDraft.type === "sunpath" || tileDraft.type === "daylight")
    // The tiles asked only for a label and a look, as a position's (time, sun, moon): their
    // names, and the look they start with.
    readonly property var simpleTiles: ({ "position": ["Position", "dm"], "tide": ["Tide", "number"], "clock": ["Time", ""],
                                          "sun": ["Sun", ""], "moon": ["Moon", ""],
                                          "sunpath": ["Sun path", ""], "daylight": ["Day and night", ""],
                                          "plotter": ["This plotter", "rings"],
                                          "tidetimes": ["Tide times", ""], "current": ["Current", ""],
                                          "tidedepth": ["Depth with tide", ""], "eta": ["Arrival", "final"] })
    // A tile with nothing to choose from the value list (the boat's wind, position, tide, anchor;
    // an engine or a battery bank, chosen in its own dialog).
    readonly property bool draftPlotter: tileDraft !== null && tileDraft.type === "plotter"
    readonly property bool draftText: tileDraft !== null && tileDraft.type === "text"
    readonly property bool draftImage: tileDraft !== null && tileDraft.type === "image"
    // The shape of the tile being set up (its framing is shown in one of the same shape): its
    // own, or a new one's usual size.
    readonly property real draftAspect: {
        if (!tileDraft) return 1
        const t = tileDraft.mode === "edit" ? tiles.find(x => x.id === tileDraft.id) : null
        const size = t ? [t.w, t.h] : kindOf(tileDraft.type).size
        return Math.max(0.2, Math.min(5, size[0] * grid.cellW / Math.max(1, size[1] * grid.cellH)))
    }
    // The tide times, current and tide-adjusted depth tiles: a label only, like the plotter's.
    readonly property bool draftTideMore: tileDraft !== null && ["tidetimes", "current", "tidedepth", "eta", "timer"].indexOf(tileDraft.type) >= 0
    readonly property bool draftEta: tileDraft !== null && tileDraft.type === "eta"
    readonly property bool draftTimer: tileDraft !== null && tileDraft.type === "timer"
    // A number tile's value's kind (the boat's, else what the tile was set up with).
    readonly property string draftKind: {
        if (!tileDraft) return ""
        const v = core.boatValues.find(x => x.path === tileDraft.path)
        return v ? v.kind : tileDraft.kind || "number"
    }
    // A number can be a needle; a number or percentage can show its lowest and highest
    //: not a direction (no lowest round a circle) or words.
    readonly property bool draftRangeable: tileDraft !== null && (tileDraft.type === "number" || tileDraft.type === "percent")
                                           && tileDraft.path !== "" && draftKind !== "text" && draftKind !== "bearing"
    // A value a tile can average: not a percentage's level, which doesn't swing.
    readonly property bool draftAverages: draftWind || (draftDirection && tileDraft.path !== "")
                                          || (tileDraft !== null && tileDraft.type === "number" && tileDraft.path !== ""
                                              && draftKind !== "text" && tileDraft.shape !== "graph")
    readonly property bool draftGaugeable: draftRangeable && tileDraft.type === "number"
    readonly property bool draftNeedle: draftGaugeable && (tileDraft.shape === "half" || tileDraft.shape === "dial")
    // The needle's scale being set up, in the user's units: the draft's, else the kind's start.
    readonly property var draftScale: {
        if (!draftGaugeable) return null
        const kind = draftKind
        const v = core.boatValues.find(x => x.path === tileDraft.path)
        const start = gaugeStart(tileDraft.path, kind, v && typeof v.value === "number" ? v.value : NaN)
        const r = (x) => Math.round(shownOf(kind, x) * 100) / 100
        return { "kind": kind, "lo": tileDraft.lo ?? r(start.lo), "hi": tileDraft.hi ?? r(start.hi),
                 "bands": tileDraft.bands ?? start.bands.map(b => ({ "c": b.c, "lo": r(b.lo), "hi": r(b.hi) })),
                 "unit": valueText({ "kind": kind, "path": tileDraft.path, "value": start.hi }).unit }
    }
    function bandColour(c) {
        return Theme.keep(c === "red" ? "#dc2626" : c === "yellow" ? "#eab308" : "#16a34a")
    }
    function setBand(i, key, value) {
        const bands = draftScale.bands.slice()
        bands[i] = Object.assign({}, bands[i], { [key]: value })
        setDraft("bands", bands)
    }
    function removeBand(i) {
        const bands = draftScale.bands.slice()
        bands.splice(i, 1)
        setDraft("bands", bands)
    }
    // A new band from the last one's end to the scale's.
    function addBand() {
        const g = draftScale
        const from = g.bands.length ? g.bands[g.bands.length - 1].hi : g.lo
        setDraft("bands", g.bands.concat([{ "c": "green", "lo": from, "hi": g.hi }]))
    }
    readonly property bool draftFixed: draftWind || draftPosition || draftTide || draftEngine || draftBattery || draftAnchor || draftClock || draftSun || draftSunMore || draftMoon || draftPlotter || draftText || draftImage || draftTideMore
    // The anchor alarm's distance, shown and set in feet or metres as heights are.
    readonly property var anchorU: window.heightU
    readonly property bool anchorFeet: anchorU.symbol === "ft"
    // The engines and battery banks the boat sends (a boat may have several of each).
    readonly property var boatPathList: core.boatValues.map(v => v.path)
    readonly property var engineIds: E.idsUnder(boatPathList, "propulsion.")
    readonly property var bankIds: E.idsUnder(boatPathList, "electrical.batteries.")
    // An engine's or bank's name: what the boat calls it, else the usual one.
    function unitName(kind, id) {
        if (kind === "engine") {
            const v = core.boatValues.find(x => x.path === "propulsion." + id + ".label")
            return v && v.value ? String(v.value) : E.engineName(id)
        }
        const v = core.boatValues.find(x => x.path === "electrical.batteries." + id + ".name")
        return v && v.value ? String(v.value) + " battery" : E.bankName(id)
    }
    // The engines (or banks) to choose from: what the boat sends, and the one chosen if it doesn't.
    function unitChoices(kind) {
        const ids = (kind === "engine" ? engineIds : bankIds).slice()
        const now = tileDraft && tileDraft.source ? tileDraft.source : ""
        if (now !== "" && ids.indexOf(now) < 0) ids.push(now)
        return ids.map(id => ({ "id": id, "text": unitName(kind, id) }))
    }
    // An engine's parts to choose from: what it sends, and those chosen.
    function partChoices() {
        if (!draftEngine) return []
        const base = "propulsion." + tileDraft.source + "."
        return E.PARTS.filter(p => (tileDraft.paths || []).indexOf(p.id) >= 0
                                   || core.boatValues.some(v => v.path === base + p.id))
    }
    // What a direction tile can mark beside its own: the other directions the boat sends.
    readonly property var alsoChoices: {
        if (!draftDirection) return []
        const out = [{ "id": "", "text": "Nothing" }]
        for (const v of core.boatValues)
            if (v.kind === "bearing" && v.path !== tileDraft.path) out.push({ "id": v.path, "text": v.short || v.name })
        const a = tileDraft.also || ""
        if (a !== "" && !out.some(o => o.id === a)) out.push({ "id": a, "text": usualShort(a) || nameOf(a) })
        return out
    }
    readonly property bool dialogOpen: addAt !== null || configuring !== "" || renameOpen || removeAsked || newAsked || choosingValue
                                       || styleOpen || tileDraft !== null || anchorTyping || raiseAsked || anchorAdjusting !== null
                                       || zonePicking || viewPicking || resetAsk !== null

    // Two charts a dashboard at most (docs/10 §10.8).
    readonly property bool hasChart: chartCount >= 2
    readonly property bool hasTimeline: tiles.some(t => t.type === "timeline")

    // The values a number tile can show: what the boat sends, then the usual ones it doesn't yet.
    // The list is a model changed only when what's in it, or its order, changes: rebuilt at each
    // new value it jumped back to the top. Each row reads its value itself.
    property string valueSearch: ""
    readonly property bool signalkNames: core.settings["dashboards.signalk_names"] === true
    property string valueSort: "useful"
    // The groups values are listed under, in order.
    readonly property var valueGroups: rule("groups") || []
    readonly property var valueRows: {
        const percent = valueFor === "percent" || valueFor === "bars"
        const direction = valueFor === "direction"
        const out = core.boatValues.filter(v => percent ? v.kind === "percent" : direction ? v.kind === "bearing" : true)
                                   .map(v => ({ "path": v.path, "name": v.name, "short": v.short || "" }))
        if (!percent)
            for (const p of direction ? ["navigation.headingTrue", "navigation.courseOverGroundTrue"] : L.FALLBACK_VALUES)
                if (!out.some(o => o.path === p)) out.push({ "path": p, "name": nameOf(p), "short": usualShort(p) })
        const grouped = valueSort === "group"
        // The heading it's under; none in the other orders.
        out.forEach((o, i) => { o.group = grouped ? rule("group_of", { "path": o.path }) : ""; o.order = i })
        const q = valueSearch.trim().toLowerCase()
        const found = q === "" ? out : out.filter(o => (o.name + " " + o.short + " " + o.path).toLowerCase().indexOf(q) >= 0)
        if (valueSort === "az") found.sort((a, b) => a.name.localeCompare(b.name))
        else if (grouped)
            found.sort((a, b) => valueGroups.indexOf(a.group) - valueGroups.indexOf(b.group) || a.order - b.order)
        return found
    }
    onValueRowsChanged: {
        const same = valueModel.count === valueRows.length
            && valueRows.every((r, i) => valueModel.get(i).path === r.path && valueModel.get(i).group === r.group)
        if (same) {
            valueRows.forEach((r, i) => {
                if (valueModel.get(i).name !== r.name) valueModel.setProperty(i, "name", r.name)
            })
            return
        }
        valueModel.clear()
        for (const r of valueRows) valueModel.append({ "path": r.path, "name": r.name, "abbr": r.short, "group": r.group })
    }
    readonly property ListModel valueModel: ListModel {}

    // ---- Adding a tile: first a category, each a large button with pictures
    // of its tiles; a category of several, then its tiles, each a picture. Few words. ----
    readonly property var addCategories: [
        { "id": "number", "title": "Single number", "types": ["number"] },
        { "id": "percent", "title": "Single percentage", "types": ["percent"] },
        { "id": "bars", "title": "Multiple percentages", "types": ["bars"] },
        { "id": "tools", "title": "Tools", "types": ["anchor", "mob", "chart", "timeline", "timer"] },
        // Follow route beside Arrival time.
        { "id": "clock", "title": "Clock", "types": ["clock", "sun", "sunpath", "daylight", "moon", "eta", "follow", "timer"] },
        { "id": "direction", "title": "Direction", "types": ["direction", "position"] },
        { "id": "systems", "title": "Systems", "types": ["engine", "battery", "plotter"] },
        // Your own words and pictures.
        { "id": "yours", "title": "Text and pictures", "types": ["text", "image"] },
        { "id": "environment", "title": "Environment", "types": ["tide", "tidetimes", "tidedepth", "current", "wind"] }
    ]
    // The looks pictured on the value categories' cards.
    readonly property var addLooks: ({
        "number": [{ "type": "gauge", "shape": "" }, { "type": "gauge", "shape": "half" }, { "type": "gauge", "shape": "dial" },
                   { "type": "gauge", "shape": "graph" }],
        "percent": [{ "type": "percent", "shape": "none" }, { "type": "percent", "shape": "bar" }, { "type": "percent", "shape": "ring" }],
        "bars": [{ "type": "bars", "shape": "vertical" }, { "type": "bars", "shape": "horizontal" }]
    })
    // The category open in the Add dialog, or "" for the categories.
    property string addCategory: ""
    onAddAtChanged: addCategory = ""
    readonly property var addTitles: ({ "number": "Number", "percent": "Percentage", "bars": "Percentages", "anchor": "Anchor alarm",
                                        "timeline": "Timeline", "chart": "Chart", "clock": "Clock", "sun": "Sunrise and sunset",
                                        "sunpath": "Sun path", "daylight": "Day and night",
                                        "moon": "Moon", "direction": "Direction", "position": "Position", "engine": "Engine",
                                        "battery": "Battery", "tide": "Tide", "wind": "Wind", "plotter": "This plotter", "text": "Text", "image": "Picture",
                                        "tidetimes": "Tide times", "current": "Current", "tidedepth": "Depth with tide",
                                        "eta": "Arrival time", "timer": "Timer", "follow": "Follow route", "mob": "Crew overboard" })
    // Why a kind of tile can't be added at the spot tapped, in a few words; "" when it can.
    function addWhy(type) {
        if (addAt === null) return ""
        if (type === "chart" && hasChart) return "Two per dashboard"
        if (type === "timeline" && hasTimeline) return "One per dashboard"
        if (!fitsAt(type, addAt.x, addAt.y)) {
            const k = kindOf(type)
            return addAt.x < 0 ? "No room" : "Needs " + k.min[0] + " × " + k.min[1] + " spaces"
        }
        return ""
    }
    function addKind(type) {
        if (addWhy(type) !== "") return
        if (type === "chart") {
            // Set up as it's dropped: its route, details, speed, layers.
            const id = addTile("chart", addAt.x, addAt.y, { "wind": false })
            addAt = null
            if (id) configuring = id
        } else if (type === "timeline" || type === "follow" || type === "mob") {
            addTile(type, addAt.x, addAt.y, {})
            addAt = null
        } else {
            startDraft(type)
        }
    }
    readonly property var addOpen: addCategories.find(c => c.id === addCategory) || null
    AddTileSheet { page: page }

    // Leaving the value list without choosing: a new tile with nothing chosen yet goes back to the
    // Add dialog (its category's page, as it was); otherwise back to the tile's setup.
    function leaveValueList() {
        choosingValue = false
        if (tileDraft && tileDraft.path === "") tileDraft = null
    }
    // How many values the boat sends that a tile can show, for the Add dialog's cards (a card's
    // picture shows one; this says there are more): any for a number, percentages for a
    // percentage or bars. The usual ones count before the boat sends them.
    function valueCount(type) {
        const percent = type === "percent" || type === "bars"
        const paths = core.boatValues.filter(v => !percent || v.kind === "percent").map(v => v.path)
        if (!percent) for (const p of L.FALLBACK_VALUES) if (paths.indexOf(p) < 0) paths.push(p)
        return paths.length
    }
    ValueChooser { page: page }

    // The background the style sheet shows chosen: "picture" with no picture chosen is "apart".
    readonly property bool styleHasPicture: !!style.picture
    readonly property string styleBackground: style.background === "picture" && !styleHasPicture ? "apart"
                                              : (style.background || "apart")
    DashStyleSheet { page: page }





    // ---- A percentage tile (docs/10 §10.12): a level bar for any value that is a percentage. What
    // it needs (a label, a limit to highlight) is asked when it's set up, not kept in the boat's
    // settings (a boat may have no source for the value), and remembered by value, so the next
    // tile for the same value starts with those answers (setting dashboards.remembered). ----
    readonly property var remembered: {
        try { return JSON.parse(core.settings["dashboards.remembered"] || "{}") || ({}) } catch (e) { return ({}) }
    }
    // Several at once: {key: answers}.
    function rememberAll(byKey) {
        const all = Object.assign({}, remembered)
        for (const k in byKey) all[k] = Object.assign({}, all[k] || {}, byKey[k])
        core.setSetting("dashboards.remembered", JSON.stringify(all))
    }
    function remember(path, answers) {
        const all = Object.assign({}, remembered)
        // Merged: a value shown as a number and as a percentage keeps both's answers.
        all[path] = Object.assign({}, all[path] || {}, answers)
        core.setSetting("dashboards.remembered", JSON.stringify(all))
    }
    function setDraft(key, value) {
        // No setup open: nothing to change (a stray keystroke never starts one).
        if (!tileDraft) return
        const d = Object.assign({}, tileDraft)
        d[key] = value
        tileDraft = d
    }
    // A new tile: the value is chosen first, then the questions.
    function startDraft(type) {
        const base = { "type": type, "mode": "add", "x": addAt.x, "y": addAt.y, "path": "", "name": "",
                       "short": "", "label": "", "shape": "bar", "side": "", "level": 25 }
        if (type === "wind") {
            // No value to choose: the wind is the boat's wind. Its look and which wind are asked.
            const r = remembered.wind || {}
            tileDraft = Object.assign(base, { "path": "wind", "name": "Wind", "label": r.label || "",
                                              "shape": r.shape || "dial", "source": r.source || "apparent",
                                              // A masthead sensor swings with every wave.
                                              "average": r.average ?? 5 })
            return
        }
        if (type === "engine" || type === "battery") {
            // Which one: the last chosen, else the first the boat sends. Its answers come with it.
            const ids = type === "engine" ? engineIds : bankIds
            const last = (remembered[type] || {}).last
            const id = ids.indexOf(last) >= 0 ? last : ids.length ? ids[0] : type === "engine" ? "main" : "house"
            tileDraft = base
            chooseUnit(type, id)
            return
        }
        if (type === "anchor") {
            // The boat's anchor: its label and the alarm distance (the boat's, shared by every
            // anchor tile and screen) are asked.
            const r = remembered.anchor || {}
            tileDraft = Object.assign(base, anchorDraft(r.label || "", r.chart === true))
            return
        }
        if (type === "text") {
            // The message is typed in its setup.
            tileDraft = Object.assign(base, { "path": "text", "name": "", "label": "", "text": "", "shape": "center" })
            return
        }
        if (type === "timer") {
            tileDraft = Object.assign(base, { "path": "timer", "name": "Timer", "label": "",
                                              "seconds": (core.timer || {}).length_s || 300 })
            return
        }
        if (type === "image") {
            // The picture is chosen in its setup.
            tileDraft = Object.assign(base, { "path": "image", "name": "", "label": "", "picture": "", "frame": null })
            return
        }
        if (simpleTiles[type]) {
            // Nothing to choose: the boat's own. The look is asked.
            const r = remembered[type] || {}
            const k = simpleTiles[type]
            tileDraft = Object.assign(base, { "path": type, "name": k[0], "label": r.label || "", "shape": r.shape ?? k[1] })
            if (zonedTiles.indexOf(type) >= 0) tileDraft = Object.assign({}, tileDraft, { "zone": r.zone ?? "boat" })
            return
        }
        if (type === "bars") {
            // The values are chosen one at a time, each with its limit.
            const r = remembered.bars || {}
            tileDraft = Object.assign(base, { "paths": [], "limits": {}, "labels": {}, "shape": r.shape || "vertical",
                                              "label": r.label || "" })
            choosingValue = true
            return
        }
        tileDraft = base
        choosingValue = true
    }
    // The anchor tile's setup: its label, and the alarm distance in the unit shown (whole feet or
    // metres).
    function anchorDraft(label, chart) {
        const m = core.settings["anchor.radius"] ?? 30
        return { "path": "anchor", "name": "Anchor alarm", "label": label, "chart": chart,
                 "distance": Math.round(m * anchorU.factor / (anchorFeet ? 5 : 1)) * (anchorFeet ? 5 : 1) }
    }
    // An engine or bank chosen in the setup dialog: what was set up for it last time, else a start.
    function chooseUnit(kind, id) {
        const r = remembered[kind + ":" + id] || {}
        const d = Object.assign({}, tileDraft)
        d.source = id
        d.path = (kind === "engine" ? "propulsion." : "electrical.batteries.") + id
        d.name = unitName(kind, id)
        d.label = r.label || ""
        if (kind === "engine") {
            d.paths = r.parts || E.DEFAULT_PARTS.slice()
            d.redline = r.redline || E.defaultRedline(id)
        } else {
            d.shape = r.shape || "ring"
            d.lowCharge = lowChargeOf(id)
        }
        tileDraft = d
    }
    function togglePart(id) {
        const parts = (tileDraft.paths || []).slice()
        const i = parts.indexOf(id)
        if (i >= 0) parts.splice(i, 1)
        // In the list's order, whatever order they were tapped in.
        else E.PARTS.forEach((p, n) => { if (p.id === id) parts.push(id) })
        parts.sort((a, b) => E.PARTS.findIndex(p => p.id === a) - E.PARTS.findIndex(p => p.id === b))
        setDraft("paths", parts)
    }
    // The limit a bar starts with: the one remembered for its value, else a likely one (a tank low
    // at 25 %, a holding tank high at 80 %), else none.
    // A bank's low charge level, in percent: the limit remembered for its charge (a Percentage
    // tile for it sets the same), else half.
    function lowChargeOf(id) {
        const l = limitFor("electrical.batteries." + id + ".capacity.stateOfCharge")
        return l.side === "below" ? l.level : 50
    }
    function limitFor(path) {
        const r = remembered[path]
        if (r && r.side !== undefined) return { "side": r.side, "level": typeof r.level === "number" ? r.level : 25 }
        const s = rule("suggest_limit", { "path": path })
        return s ? { "side": s.side, "level": s.level } : { "side": "", "level": 25 }
    }
    // A value added to the bars being set up, with the limit and label remembered for it.
    function barPicked(row) {
        const d = Object.assign({}, tileDraft)
        d.paths = (d.paths || []).slice()
        d.limits = Object.assign({}, d.limits || {})
        d.labels = Object.assign({}, d.labels || {})
        if (d.paths.indexOf(row.path) < 0) {
            if (d.paths.length >= L.MAX_BARS) return
            d.paths.push(row.path)
            d.limits[row.path] = limitFor(row.path)
            const r = remembered[row.path]
            if (r && r.barLabel) d.labels[row.path] = r.barLabel
        }
        d.path = "bars"
        tileDraft = d
    }
    function removeBar(path) {
        const d = Object.assign({}, tileDraft)
        d.paths = (d.paths || []).filter(p => p !== path)
        tileDraft = d
    }
    // One of the bars' values being set up in its own dialog: {path, label, side, level}, or null.
    property var barEdit: null
    function editBar(path) {
        const l = tileDraft.limits[path] || { "side": "", "level": 25 }
        barEdit = { "path": path, "label": (tileDraft.labels || {})[path] || "", "side": l.side || "", "level": l.level }
    }
    function setBarEdit(key, value) {
        const e = Object.assign({}, barEdit)
        e[key] = value
        barEdit = e
    }
    function saveBarEdit() {
        const e = barEdit
        const d = Object.assign({}, tileDraft)
        d.limits = Object.assign({}, d.limits || {})
        d.labels = Object.assign({}, d.labels || {})
        d.limits[e.path] = { "side": e.side, "level": e.level }
        const label = String(e.label || "").trim()
        if (label !== "") d.labels[e.path] = label
        else delete d.labels[e.path]
        tileDraft = d
        barEdit = null
    }
    // A value's full name: what the boat calls it, else the usual name.
    function fullNameOf(path) {
        const v = core.boatValues.find(x => x.path === path)
        return v ? v.name : nameOf(path)
    }
    // A value's name in the bars' list: its label in this tile, else its full name.
    function barName(path) {
        const own = tileDraft && tileDraft.labels ? tileDraft.labels[path] : ""
        return own ? own : fullNameOf(path)
    }
    // A value chosen for the tile being set up: what was remembered for it, else a start.
    function valuePicked(row) {
        if (tileDraft && tileDraft.type === "bars") { barPicked(row); return }
        const d = tileDraft
        if (!d || d.path === row.path) return
        const r = remembered[row.path]
        const s = d.type === "percent" ? rule("suggest_limit", { "path": row.path }) : null
        const dir = d.type === "direction"
        tileDraft = { "type": d.type, "mode": d.mode, "id": d.id, "x": d.x, "y": d.y, "path": row.path,
                      "name": row.name, "short": row.short || "",
                      "label": r && r.label ? r.label : "",
                      "shape": dir ? (r && r.dirShape ? r.dirShape : rule("direction_shape", { "path": row.path })) : r && r.shape ? r.shape : "bar",
                      "also": dir ? (r && r.also !== undefined ? r.also : rule("direction_also", { "path": row.path })) : "",
                      "average": d.type !== "percent" && r && r.average ? r.average : 0,
                      "side": r && r.side !== undefined ? r.side : (s ? s.side : ""),
                      "level": r && typeof r.level === "number" ? r.level : (s ? s.level : 25) }
    }
    // A tile tapped in edit mode: set it up. A number's and a percentage's questions are asked in
    // the same dialog; the chart's are its layers.
    function openTile(id) {
        const t = tiles.find(x => x.id === id)
        // (A tile across the screen's edge isn't shrunk by a tap: all of it shows while editing,
        // to move or resize as the user wants.)
        if (t && (t.type === "engine" || t.type === "battery")) {
            const kind = t.type
            const id = t.source || (kind === "engine" ? "main" : "house")
            tileDraft = { "type": kind, "mode": "edit", "id": id, "source": id,
                          "path": (kind === "engine" ? "propulsion." : "electrical.batteries.") + id,
                          "name": unitName(kind, id), "label": t.label || "", "shape": t.shape || "ring",
                          "paths": (t.paths || E.DEFAULT_PARTS).slice(), "redline": t.redline || E.defaultRedline(id),
                          "lowCharge": lowChargeOf(id) }
            tileDraft.id = t.id
        } else if (t && t.type === "timer") {
            tileDraft = { "type": "timer", "mode": "edit", "id": id, "path": "timer", "name": "Timer",
                          "label": t.label || "", "seconds": (core.timer || {}).length_s || t.seconds || 300 }
        } else if (t && t.type === "image") {
            tileDraft = { "type": "image", "mode": "edit", "id": id, "path": "image", "name": "",
                          "label": t.label || "", "picture": t.picture || "", "frame": t.frame || null }
        } else if (t && t.type === "text") {
            tileDraft = { "type": "text", "mode": "edit", "id": id, "path": "text", "name": "",
                          "label": t.label || "", "text": t.text || "", "shape": t.shape || "center", "size": t.size || 0, "box": t.box !== false }
        } else if (t && (t.type === "timeline" || t.type === "welcome" || t.type === "follow" || t.type === "mob")) {
            // Nothing to set up.
        } else if (t && t.type === "anchor") {
            tileDraft = Object.assign({ "type": "anchor", "mode": "edit", "id": id }, anchorDraft(t.label || "", t.chart === true))
        } else if (t && simpleTiles[t.type]) {
            const k = simpleTiles[t.type]
            tileDraft = { "type": t.type, "mode": "edit", "id": id, "path": t.type, "name": k[0],
                          "label": t.label || "", "shape": t.shape ?? k[1], "zone": t.zone ?? "boat" }
        } else if (t && t.type === "bars") {
            const limits = {}
            for (const p of t.paths || []) limits[p] = limitFor(p)
            tileDraft = { "type": "bars", "mode": "edit", "id": id, "path": "bars", "paths": (t.paths || []).slice(),
                          "limits": limits, "labels": Object.assign({}, t.labels || {}), "shape": t.shape || "vertical",
                          "label": t.label || "" }
        } else if (t && (t.type === "number" || t.type === "percent" || t.type === "wind" || t.type === "direction")) {
            tileDraft = { "type": t.type, "mode": "edit", "id": id, "path": t.type === "wind" ? "wind" : t.path || "",
                          "name": t.type === "wind" ? "Wind" : t.name || nameOf(t.path || ""), "short": t.short || "",
                          "label": t.label || "", "source": t.source || "apparent", "also": t.also || "",
                          "shape": t.shape || (t.type === "wind" ? "dial" : t.type === "direction" ? "rose" : "bar"),
                          "side": t.warn && t.warn.side ? t.warn.side : "",
                          "level": t.warn && typeof t.warn.level === "number" ? t.warn.level : 25,
                          "minmax": t.minmax === true ? "both" : ["low", "high", "both"].indexOf(t.minmax) >= 0 ? t.minmax : "",
                          "average": t.average || 0,
                          "every": t.every || 10, "points": t.points || 0, "number": t.number || "above" }
            // A needle's scale and bands, back in the user's units.
            if (t.type === "number" && t.scale) {
                const v = core.boatValues.find(x => x.path === t.path)
                const kind = v ? v.kind : t.kind || "number"
                const r = (x) => Math.round(shownOf(kind, x) * 100) / 100
                tileDraft = Object.assign({}, tileDraft, { "kind": kind, "lo": r(t.scale.lo), "hi": r(t.scale.hi),
                                                           "bands": (t.bands || []).map(b => ({ "c": b.c, "lo": r(b.lo), "hi": r(b.hi) })) })
            }
        } else {
            configuring = id
        }
    }
    function cancelDraft() {
        barEdit = null
        tileDraft = null
        addAt = null
    }
    function saveDraft() {
        // A number being typed is taken first (its box gives it up as it loses the focus).
        page.forceActiveFocus()
        const d = tileDraft
        if (!d || !d.path) return
        const label = String(d.label || "").trim()
        let extra = { "path": d.path, "name": d.name, "short": d.short, "label": label }
        if (d.type === "engine") {
            const parts = (d.paths || []).length ? d.paths : E.DEFAULT_PARTS.slice()
            const redline = Math.max(500, Math.min(10000, Math.round(d.redline || 3600)))
            rememberAll({ ["engine:" + d.source]: { "label": label, "parts": parts, "redline": redline },
                          "engine": { "last": d.source } })
            extra = { "source": d.source, "paths": parts, "redline": redline, "label": label }
        } else if (d.type === "battery") {
            const shape = d.shape || "ring"
            const lowCharge = Math.max(0, Math.min(100, Math.round(d.lowCharge ?? 50)))
            rememberAll({ ["battery:" + d.source]: { "label": label, "shape": shape }, "battery": { "last": d.source },
                          [d.path + ".capacity.stateOfCharge"]: { "side": "below", "level": lowCharge } })
            extra = { "source": d.source, "shape": shape, "label": label }
        } else if (d.type === "anchor") {
            // The distance is the boat's setting, in metres; the label is the tile's.
            core.setSetting("anchor.radius", Math.max(5, Math.min(2000, d.distance / anchorU.factor)))
            remember("anchor", { "label": label, "chart": d.chart === true })
            extra = { "label": label, "chart": d.chart === true }
        } else if (simpleTiles[d.type]) {
            const shape = d.shape ?? simpleTiles[d.type][1]
            const answers = { "label": label, "shape": shape }
            extra = { "label": label, "shape": shape }
            // The sun's and moon's time zone, theirs apart from the look.
            if (zonedTiles.indexOf(d.type) >= 0) {
                answers.zone = d.zone ?? "boat"
                extra.zone = answers.zone
            }
            remember(d.type, answers)
        } else if (d.type === "timer") {
            // The boat's one timer takes the length (stopped and full again).
            const seconds = Math.max(1, Math.round(d.seconds || 300))
            if (seconds !== (core.timer || {}).length_s) core.timerSet(seconds)
            extra = { "label": label, "seconds": seconds }
        } else if (d.type === "image") {
            extra = { "label": label, "picture": d.picture || "", "frame": d.frame || null }
        } else if (d.type === "text") {
            extra = { "label": label, "text": String(d.text || "").trim().slice(0, 500), "shape": d.shape || "center",
                      "size": d.size > 0 ? Math.max(12, Math.min(120, Math.round(d.size))) : 0, "box": d.box !== false }
        } else if (d.type === "bars") {
            if (!(d.paths || []).length) return
            const shape = d.shape || "vertical"
            // Each value's limit is remembered for it (its Percentage tile uses the same); the
            // look and label for the next bars tile. One write, so none is lost.
            const answers = { "bars": { "shape": shape, "label": label } }
            // A value's label is remembered apart from its Percentage tile's (that names a whole
            // tile; this one bar).
            const labels = {}
            for (const p of d.paths) {
                const l = d.limits[p] || { "side": "", "level": 25 }
                const own = (d.labels || {})[p] || ""
                answers[p] = { "side": l.side || "", "level": Math.max(0, Math.min(100, Math.round(l.level))), "barLabel": own }
                if (own) labels[p] = own
            }
            rememberAll(answers)
            extra = { "paths": d.paths, "labels": labels, "shape": shape, "label": label }
        } else if (d.type === "wind") {
            const shape = d.shape || "dial"
            const source = d.source || "apparent"
            const average = d.average || 0
            remember("wind", { "label": label, "shape": shape, "source": source, "average": average })
            extra = { "label": label, "shape": shape, "source": source, "average": average }
        } else if (d.type === "direction") {
            const shape = d.shape || "rose"
            const also = d.also || ""
            // Its own key for the look: a percentage's is remembered under "shape".
            const average = d.average || 0
            remember(d.path, { "label": label, "dirShape": shape, "also": also, "average": average })
            extra = Object.assign(extra, { "shape": shape, "also": also, "average": average })
        } else if (d.type === "percent") {
            const level = Math.max(0, Math.min(100, Math.round(d.level)))
            const shape = d.shape || "bar"
            remember(d.path, { "label": label, "shape": shape, "side": d.side || "", "level": level })
            extra = Object.assign(extra, { "shape": shape, "warn": d.side ? { "side": d.side, "level": level } : null,
                                           "minmax": d.minmax || "" })
        } else if (d.type === "number") {
            const average = draftAverages ? d.average || 0 : 0
            // A graph asks nothing about averaging: what was answered before stays remembered.
            remember(d.path, d.shape === "graph" ? { "label": label } : { "label": label, "average": average })
            const shape = d.shape === "half" || d.shape === "dial" || d.shape === "graph" ? d.shape : ""
            extra = Object.assign(extra, { "shape": shape, "average": average, "minmax": draftRangeable && shape !== "graph" ? d.minmax || "" : "" })
            if (shape === "graph") {
                extra.every = [1, 10, 30, 60].indexOf(d.every) >= 0 ? d.every : 10
                extra.points = [60, 120, 360, 720].indexOf(d.points) >= 0 ? d.points : 0
                extra.number = ["above", "over", "none"].indexOf(d.number) >= 0 ? d.number : "above"
                extra.kind = draftKind
            }
            const g = draftScale
            if ((shape === "half" || shape === "dial") && g) {
                const si = (x) => siOf(g.kind, Number(x))
                const lo = Math.min(g.lo, g.hi), hi = Math.max(g.lo, g.hi)
                extra.kind = g.kind
                extra.scale = { "lo": si(lo), "hi": si(hi === lo ? lo + 1 : hi) }
                extra.bands = g.bands.map(b => ({ "c": b.c, "lo": si(Math.min(b.lo, b.hi)), "hi": si(Math.max(b.lo, b.hi)) }))
            }
        } else {
            remember(d.path, { "label": label })
        }
        if (d.mode === "add") addTile(d.type, d.x, d.y, extra)
        else changeTile(d.id, extra)
        cancelDraft()
    }

    TileSetupSheet { page: page }

    BarsSheet { page: page }

    BarEditSheet { page: page }


    // A circular arrow: reset.
    component ResetIcon: Shape {
        required property color ink
        width: 26; height: 26
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: ink
            strokeWidth: 2.6
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathAngleArc { centerX: 13; centerY: 13; radiusX: 9; radiusY: 9; startAngle: -60; sweepAngle: -270 }
        }
        ShapePath {
            strokeColor: "transparent"
            fillColor: ink
            startX: 17.5; startY: 1
            PathLine { x: 23; y: 7.5 }
            PathLine { x: 14.5; y: 9.5 }
            PathLine { x: 17.5; y: 1 }
        }
    }

    ChartTileSheet { page: page }

    // ---- The anchor tile's buttons: the anchor's position typed in, as the
    // position tile writes it or any usual way (DashLayout.parseCoord), starting from the boat's;
    // raising it asks first, as it stops the alarm. ----
    property bool anchorTyping: false
    property string anchorTypeError: ""
    function openAnchorTyping() {
        const has = core.hasPosition
        anchorLatInput.text = has ? L.positionText(core.latitude, true, "dm") : ""
        anchorLonInput.text = has ? L.positionText(core.longitude, false, "dm") : ""
        anchorTypeError = ""
        anchorTyping = true
        anchorLatInput.forceActiveFocus()
        anchorLatInput.selectAll()
    }
    function saveAnchorTyping() {
        const lat = L.parseCoord(anchorLatInput.text, true)
        const lon = L.parseCoord(anchorLonInput.text, false)
        if (isNaN(lat) || isNaN(lon)) {
            anchorTypeError = isNaN(lat) ? "That latitude isn't one: e.g. 47 41.107 N, or 47.6851."
                                         : "That longitude isn't one: e.g. 122 30.049 W, or -122.5008."
            return
        }
        core.anchorDrop(lat, lon)
        anchorTyping = false
    }
    // Moving the anchor, as the captain on deck sees it from the boat: a little closer, farther,
    // left or right. {lat, lon} as moved, {fromLat, fromLon} where it was, and the line of sight
    // from the boat ({boatLat, boatLon}, where it was when opened) to it; null while closed. Save
    // moves the anchor (its trail and watch carry on); Cancel or closing leaves it.
    property var anchorAdjusting: null
    // Each tap's step, metres: 5 ft, or 1 m. One step, no choice to make.
    readonly property real anchorStepM: anchorFeet ? 5 / anchorU.factor : 1
    function openAnchorAdjust() {
        const a = (core.alarm || {}).anchor
        if (!a) return
        const has = core.hasPosition
        const boat = has ? [core.latitude, core.longitude] : [a.lat, a.lon]
        // Looking at the anchor; right over it (under 3 m, no direction to look in): along the
        // compass heading, else the course, else north.
        const far = has && typeof a.distance_m === "number" && a.distance_m >= 3
        const look = far ? a.bearing_deg : core.orientationSource !== "" ? core.orientationDeg : 0
        anchorAdjusting = { "lat": a.lat, "lon": a.lon, "fromLat": a.lat, "fromLon": a.lon, "sight": look,
                            "boatLat": boat[0], "boatLon": boat[1] }
    }
    function nudgeAnchor(direction) {
        const d = Object.assign({}, anchorAdjusting)
        const p = L.movedBy(d.lat, d.lon, d.sight + direction, anchorStepM)
        d.lat = p[0]
        d.lon = p[1]
        anchorAdjusting = d
    }
    // A position seen from the boat along the sight: [to the right, ahead] in metres.
    function anchorSeen(lat, lon) {
        const d = anchorAdjusting
        return L.bowUp(L.anchorOffset(d.boatLat, d.boatLon, lat, lon), d.sight)
    }
    readonly property var anchorSeenNow: anchorAdjusting ? anchorSeen(anchorAdjusting.lat, anchorAdjusting.lon) : [0, 0]
    readonly property var anchorSeenFrom: anchorAdjusting ? anchorSeen(anchorAdjusting.fromLat, anchorAdjusting.fromLon) : [0, 0]
    function anchorLength(m) { return window.unitText("whole_height", Math.abs(m)) }
    // "10 ft farther and 5 ft left of where it was", or "Not moved".
    readonly property string anchorMovedText: {
        if (!anchorAdjusting) return ""
        const along = anchorSeenNow[1] - anchorSeenFrom[1], across = anchorSeenNow[0] - anchorSeenFrom[0]
        const parts = []
        if (Math.round(Math.abs(along) * anchorU.factor) > 0) parts.push(anchorLength(along) + (along > 0 ? " farther" : " closer"))
        if (Math.round(Math.abs(across) * anchorU.factor) > 0) parts.push(anchorLength(across) + (across > 0 ? " right" : " left"))
        return parts.length ? parts.join(" and ") + " of where it was" : "Not moved"
    }
    SheetDialog {
        visible: page.anchorAdjusting !== null
        title: "Adjust anchor coordinates"
        closeX: true
        onDismissed: page.anchorAdjusting = null
        Column {
            width: parent.width
            spacing: 12
            AnchorAdjust {
                width: parent.width
                height: Math.min(parent.width, 360)
                bearing: page.anchorAdjusting ? page.anchorAdjusting.sight : 0
                at: page.anchorSeenNow
                from: page.anchorSeenFrom
                onNudge: (direction) => page.nudgeAnchor(direction)
            }
            // How far away it is now, how it's been moved, and where it is.
            Column {
                width: parent.width
                spacing: 2
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: page.anchorAdjusting ? page.anchorLength(Math.hypot(page.anchorSeenNow[0], page.anchorSeenNow[1])) + " from the boat" : ""
                    font.pixelSize: 20
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: page.anchorMovedText
                    font.pixelSize: 15
                    color: Theme.c("#5b6670")
                }
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: page.anchorAdjusting ? L.positionText(page.anchorAdjusting.lat, true, "dm") + "   "
                                                 + L.positionText(page.anchorAdjusting.lon, false, "dm") : ""
                    font.pixelSize: 15
                    color: Theme.c("#5b6670")
                }
            }
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: "Each tap adjusts the coordinates by " + (page.anchorFeet ? "5 ft" : "1 m") + "."
                font.pixelSize: 15
                color: Theme.c("#5b6670")
            }
            Row {
                spacing: 10
                BarButton {
                    text: "Save"
                    filled: true
                    onClicked: {
                        page.core.anchorMove(page.anchorAdjusting.lat, page.anchorAdjusting.lon)
                        page.anchorAdjusting = null
                    }
                }
                BarButton { text: "Cancel"; onClicked: page.anchorAdjusting = null }
            }
        }
    }
    property bool raiseAsked: false
    SheetDialog {
        visible: page.anchorTyping
        title: "Where is the anchor?"
        closeX: true
        onDismissed: page.anchorTyping = false
        Column {
            width: parent.width
            spacing: 14
            Column {
                width: parent.width
                spacing: 6
                Text { text: "Latitude"; font.pixelSize: 15; color: Theme.c("#5b6670") }
                CoordBox {
                    width: parent.width
                    focused: anchorLatInput.activeFocus
                    TextInput {
                        id: anchorLatInput
                        anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                        verticalAlignment: TextInput.AlignVCenter
                        font.pixelSize: 17
                        color: Theme.c("#1b1f24")
                        clip: true
                        selectByMouse: true
                        maximumLength: 30
                        inputMethodHints: Qt.ImhNoPredictiveText
                        property string doneText: "Next"
                        onTextEdited: page.anchorTypeError = ""
                        onAccepted: anchorLonInput.forceActiveFocus()
                    }
                }
            }
            Column {
                width: parent.width
                spacing: 6
                Text { text: "Longitude"; font.pixelSize: 15; color: Theme.c("#5b6670") }
                CoordBox {
                    width: parent.width
                    focused: anchorLonInput.activeFocus
                    TextInput {
                        id: anchorLonInput
                        anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                        verticalAlignment: TextInput.AlignVCenter
                        font.pixelSize: 17
                        color: Theme.c("#1b1f24")
                        clip: true
                        selectByMouse: true
                        maximumLength: 30
                        inputMethodHints: Qt.ImhNoPredictiveText
                        property string doneText: "Drop"
                        onTextEdited: page.anchorTypeError = ""
                        onAccepted: page.saveAnchorTyping()
                    }
                }
            }
            Text {
                visible: page.anchorTypeError !== ""
                width: parent.width
                wrapMode: Text.WordWrap
                text: page.anchorTypeError
                font.pixelSize: 15
                color: Theme.keep("#b42318")
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: "Degrees and minutes with N or S, E or W, or decimal degrees. It starts at the boat's position."
                font.pixelSize: 14
                color: Theme.c("#5b6670")
            }
            Row {
                spacing: 10
                BarButton { text: "Drop anchor"; filled: true; onClicked: page.saveAnchorTyping() }
                BarButton { text: "Cancel"; onClicked: page.anchorTyping = false }
            }
        }
    }
    // A typed coordinate's box, orange while it's being typed in.
    component CoordBox: Rectangle {
        property bool focused: false
        height: 48
        radius: 8
        color: Theme.c("#ffffff")
        border.color: focused ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
        border.width: focused ? 2 : 1
    }
    SheetDialog {
        visible: page.raiseAsked
        title: "Raise the anchor?"
        onDismissed: page.raiseAsked = false
        Column {
            width: parent.width
            spacing: 14
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: "The anchor alarm stops watching the boat."
                font.pixelSize: 16
                color: Theme.c("#1b1f24")
            }
            Row {
                spacing: 10
                BarButton { text: "Raise anchor"; filled: true; onClicked: { page.core.anchorRaise(); page.raiseAsked = false } }
                BarButton { text: "Cancel"; onClicked: page.raiseAsked = false }
            }
        }
    }

    // Renaming: Save or Cancel; Enter saves, closing discards.
    function openRename() {
        renameInput.text = dash ? dash.name : ""
        renameOpen = true
        renameInput.forceActiveFocus()
        renameInput.selectAll()
    }
    function saveRename() {
        const name = renameInput.text.trim()
        if (name === "" || !dash) return
        const d = JSON.parse(JSON.stringify(dash))
        d.name = name.slice(0, 40)
        delete d.made
        saveDash(d)
        renameOpen = false
    }
    SheetDialog {
        visible: page.renameOpen
        title: "Dashboard name"
        onDismissed: page.renameOpen = false
        Column {
            width: parent.width
            spacing: 12
            Rectangle {
                width: parent.width
                height: 48
                radius: 8
                color: Theme.c("#ffffff")
                border.color: renameInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
                border.width: renameInput.activeFocus ? 2 : 1
                TextInput {
                    id: renameInput
                    anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                    verticalAlignment: TextInput.AlignVCenter
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                    clip: true
                    selectByMouse: true
                    maximumLength: 40
                    property string doneText: "Save"
                    onAccepted: page.saveRename()
                }
            }
            Row {
                spacing: 10
                BarButton { text: "Save"; filled: true; active: renameInput.text.trim() !== ""; onClicked: page.saveRename() }
                BarButton { text: "Cancel"; onClicked: page.renameOpen = false }
            }
        }
    }

    SheetDialog {
        visible: page.removeAsked
        title: "Hide dashboard"
        onDismissed: page.removeAsked = false
        Column {
            width: parent.width
            spacing: 16
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                textFormat: Text.PlainText
                text: "Hide \"" + (page.dash ? page.dash.name : "") + "\"? It's kept, and Unhide in Storage → Dashboards brings it back."
                font.pixelSize: 17
                color: Theme.c("#1b1f24")
            }
            Row {
                spacing: 10
                BarButton {
                    text: "Hide"
                    onClicked: {
                        page.removeAsked = false
                        page.editing = false
                        if (page.dash) page.hideDash(page.dash.id, true)
                    }
                }
                BarButton { text: "Cancel"; onClicked: page.removeAsked = false }
            }
        }
    }

    SheetDialog {
        visible: page.resetAsk !== null
        title: "Reset min and max"
        onDismissed: page.resetAsk = null
        Column {
            width: parent.width
            spacing: 16
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: "Reset the min and max of " + (page.resetAsk ? page.resetAsk.name : "") + "? They start again from now."
                font.pixelSize: 17
                color: Theme.c("#1b1f24")
            }
            Row {
                spacing: 10
                BarButton {
                    text: "Reset"
                    filled: true
                    onClicked: {
                        core.valueRangeReset(page.resetAsk.path)
                        page.resetAsk = null
                        if (page.rangeTiles.length <= 1) page.resetting = false
                    }
                }
                BarButton { text: "Cancel"; onClicked: page.resetAsk = null }
            }
        }
    }
    // While resetting: what to do, and Done.
    Rectangle {
        visible: page.resetting && !page.editing
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 16 }
        width: resetBarRow.implicitWidth + 32
        height: 64
        radius: 32
        color: Theme.c("#f2ffffff")
        border.color: Theme.c("#33000000")
        Row {
            id: resetBarRow
            anchors.centerIn: parent
            spacing: 16
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: "Tap a tile to reset its min and max"
                font.pixelSize: 17
                color: Theme.c("#1b1f24")
            }
            BarButton { anchors.verticalCenter: parent.verticalCenter; text: "Done"; filled: true; onClicked: page.resetting = false }
        }
    }

    // ---- Move view: a dashboard bigger than the screen, drawn small, with a
    // box the screen's size to drag over the part to show. Kept for this screen, locked or editing.
    SheetDialog {
        visible: page.viewPicking
        title: "Move view"
        closeX: true
        maxWidth: 720
        onDismissed: page.viewPicking = false
        Column {
            width: parent.width
            spacing: 14
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                text: "This dashboard is bigger than this screen. Drag the box over the part to show."
                font.pixelSize: 15
                color: Theme.c("#5b6670")
            }
            Item {
                id: viewMap
                // The whole dashboard as large as fits, the box over it.
                readonly property real fullW: page.grid.cols * page.grid.cellW
                readonly property real fullH: page.grid.rows * page.grid.cellH
                readonly property real s: Math.min(parent.width / fullW, Math.max(120, page.height - 300) / fullH)
                width: fullW * s
                height: fullH * s
                anchors.horizontalCenter: parent.horizontalCenter
                Rectangle {
                    anchors.fill: parent
                    radius: 4
                    color: Theme.c("#e6eaee")
                }
                Repeater {
                    model: page.viewPicking ? page.tiles : []
                    Rectangle {
                        required property var modelData
                        x: modelData.x * page.grid.cellW * viewMap.s + 1
                        y: modelData.y * page.grid.cellH * viewMap.s + 1
                        width: modelData.w * page.grid.cellW * viewMap.s - 2
                        height: modelData.h * page.grid.cellH * viewMap.s - 2
                        radius: 3
                        color: modelData.type === "chart" ? Theme.c("#cfe0ee") : Theme.c("#ffffff")
                        border.color: Theme.c("#b8c1c9")
                        Text {
                            anchors { fill: parent; margins: 3 }
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            wrapMode: Text.WordWrap
                            elide: Text.ElideRight
                            text: page.tileTitle(parent.modelData)
                            font.pixelSize: 11
                            color: Theme.c("#3d4650")
                        }
                    }
                }
                // The screen: dragged, it snaps to whole cells.
                Rectangle {
                    id: viewBox
                    property real cellsX: page.offset[0]
                    property real cellsY: page.offset[1]
                    readonly property real cw: page.grid.cellW * viewMap.s
                    readonly property real ch: page.grid.cellH * viewMap.s
                    x: cellsX * cw
                    y: cellsY * ch
                    width: page.screenGrid.cols * cw
                    height: page.screenGrid.rows * ch
                    color: Theme.keep("#22ea580c")
                    border.color: Theme.keep("#ea580c")
                    border.width: 3
                    radius: 4
                    DragHandler {
                        id: viewDrag
                        target: null
                        property point from
                        property point start
                        onActiveChanged: {
                            if (active) { from = Qt.point(viewBox.cellsX, viewBox.cellsY); start = page.fingerAt(viewDrag); return }
                            page.setOffset(viewBox.cellsX, viewBox.cellsY)
                        }
                        onCentroidChanged: {
                            if (!active) return
                            const p = page.fingerAt(viewDrag)
                            const c = L.clampOffset([from.x + Math.round((p.x - start.x) / viewBox.cw),
                                                     from.y + Math.round((p.y - start.y) / viewBox.ch)], page.grid, page.screenGrid)
                            viewBox.cellsX = c[0]
                            viewBox.cellsY = c[1]
                        }
                    }
                    // Following the saved offset again when it's set (and on opening).
                    Connections {
                        target: page
                        function onOffsetChanged() { viewBox.cellsX = page.offset[0]; viewBox.cellsY = page.offset[1] }
                        function onViewPickingChanged() { viewBox.cellsX = page.offset[0]; viewBox.cellsY = page.offset[1] }
                    }
                }
            }
            BarButton { text: "Done"; filled: true; onClicked: page.viewPicking = false }
        }
    }

    SheetDialog {
        visible: page.newAsked
        title: "New dashboard"
        onDismissed: page.newAsked = false
        Column {
            width: parent.width
            spacing: 10
            AddChoice {
                width: parent.width
                // As the Default, Getting started too.
                title: "Chart and values"
                detail: "A chart, what your boat sends, and how to make it your own."
                onChosen: { page.newAsked = false; page.newDashboard(true) }
            }
            AddChoice {
                width: parent.width
                title: "Empty"
                detail: "Add the tiles yourself."
                onChosen: { page.newAsked = false; page.newDashboard(false) }
            }
        }
    }

    // ---- Small parts ----

    // A choice in a dialog: a title and what it is; grayed with the reason when it can't be had.
    component AddChoice: Rectangle {
        id: choice
        property string title: ""
        property string detail: ""
        property bool ok: true
        property string why: ""
        signal chosen()
        height: choiceColumn.implicitHeight + 24
        radius: 10
        color: Theme.c("#f1f4f6")
        opacity: ok ? 1 : 0.6
        Column {
            id: choiceColumn
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14 }
            spacing: 4
            Text { text: choice.title; font.pixelSize: 18; font.bold: true; color: Theme.c("#1b1f24") }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                textFormat: Text.PlainText
                text: choice.ok ? choice.detail : choice.why
                font.pixelSize: 15
                color: choice.ok ? Theme.c("#5b6670") : Theme.c("#9a3412")
            }
        }
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: if (choice.ok) choice.chosen() }
    }



    // A padlock, shut or open.
    component Padlock: Canvas {
        id: padlock
        property bool open: false
        property color ink: Theme.c("#1b1f24")
        width: 26; height: 30
        onInkChanged: requestPaint()
        onOpenChanged: requestPaint()
        onPaint: {
            const c = getContext("2d")
            c.reset()
            c.strokeStyle = ink
            c.fillStyle = ink
            c.lineWidth = 2.5
            c.lineCap = "round"
            // The shackle: shut, both legs in the body; open, one leg lifted out to the right.
            c.beginPath()
            if (open) {
                c.moveTo(7, 15); c.lineTo(7, 8); c.arc(13, 8, 6, Math.PI, 0); c.lineTo(19, 11)
            } else {
                c.moveTo(7, 15); c.lineTo(7, 10); c.arc(13, 10, 6, Math.PI, 0); c.lineTo(19, 15)
            }
            c.stroke()
            c.fillRect(3, 15, 20, 13)
        }
    }
}
